//! One frame of a card as a PNG file, without a window: `--render`.

use std::path::Path;

use windows::Win32::Foundation::{GENERIC_READ, GENERIC_WRITE};
use windows::Win32::Graphics::Direct3D11::{
    D3D11_BIND_RENDER_TARGET, ID3D11Texture2D, D3D11_CPU_ACCESS_READ, D3D11_MAP_READ, D3D11_MAPPED_SUBRESOURCE, D3D11_TEXTURE2D_DESC, D3D11_USAGE_DEFAULT, D3D11_USAGE_STAGING,
};
use windows::Win32::Graphics::Dxgi::Common::{DXGI_FORMAT_B8G8R8A8_UNORM, DXGI_SAMPLE_DESC};
use windows::Win32::Graphics::Imaging::{
    CLSID_WICImagingFactory, GUID_ContainerFormatPng, GUID_WICPixelFormat32bppBGRA, GUID_WICPixelFormat32bppPBGRA, IWICImagingFactory, WICBitmapDitherTypeNone, WICBitmapEncoderNoCache,
    WICBitmapInterpolationModeFant, WICBitmapPaletteTypeCustom, WICDecodeMetadataCacheOnDemand, WICRect,
};
use windows::Win32::System::Com::{CLSCTX_INPROC_SERVER, COINIT_APARTMENTTHREADED, CoCreateInstance, CoInitializeEx};
use windows::core::{HSTRING, Result};

use super::gpu::{Gpu, given};
use super::painter::{Card, Painter};
use super::scene::Shot;

pub fn save(card: &Card, time: f32, out: &Path) -> Result<()> {
    let gpu = Gpu::new()?;
    let painter = Painter::new(&gpu, card)?;
    save_drawn(&gpu, card.window_size(), out, |target| painter.paint(&gpu, target, Shot { time, still: false, spin: 0.0 }))
}

/// Whatever `draw` puts into a texture of `size`.
pub fn save_drawn(gpu: &Gpu, size: [u32; 2], out: &Path, draw: impl FnOnce(&ID3D11Texture2D) -> Result<()>) -> Result<()> {
    let canvas = Canvas::new(gpu, size)?;
    draw(&canvas.target)?;
    write_png(&straight(canvas.pixels(gpu)?), size, out)
}

/// A texture to draw into and to read from.
pub struct Canvas {
    pub target: ID3D11Texture2D,
    staging: ID3D11Texture2D,
    pub size: [u32; 2],
}

impl Canvas {
    pub fn new(gpu: &Gpu, size: [u32; 2]) -> Result<Canvas> {
        let desc = D3D11_TEXTURE2D_DESC {
            Width: size[0],
            Height: size[1],
            MipLevels: 1,
            ArraySize: 1,
            Format: DXGI_FORMAT_B8G8R8A8_UNORM,
            SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 },
            Usage: D3D11_USAGE_DEFAULT,
            BindFlags: D3D11_BIND_RENDER_TARGET.0 as u32,
            ..Default::default()
        };
        let read_back = D3D11_TEXTURE2D_DESC { Usage: D3D11_USAGE_STAGING, BindFlags: 0, CPUAccessFlags: D3D11_CPU_ACCESS_READ.0 as u32, ..desc };
        let (mut target, mut staging) = (None, None);
        // SAFETY: only the descriptions are read.
        unsafe {
            gpu.device.CreateTexture2D(&desc, None, Some(&mut target))?;
            gpu.device.CreateTexture2D(&read_back, None, Some(&mut staging))?;
        }
        Ok(Canvas { target: given(target)?, staging: given(staging)?, size })
    }

    /// Blue, green, red and alpha, premultiplied.
    pub fn pixels(&self, gpu: &Gpu) -> Result<Vec<u8>> {
        let row = self.size[0] as usize * 4;
        let mut pixels = Vec::with_capacity(row * self.size[1] as usize);
        // SAFETY: both textures have the same size; the mapped memory is read row by row within its pitch and only until it is unmapped.
        unsafe {
            gpu.context.CopyResource(&self.staging, &self.target);
            let mut map = D3D11_MAPPED_SUBRESOURCE::default();
            gpu.context.Map(&self.staging, 0, D3D11_MAP_READ, 0, Some(&mut map))?;
            for y in 0..self.size[1] as usize {
                pixels.extend_from_slice(std::slice::from_raw_parts(map.pData.cast::<u8>().add(y * map.RowPitch as usize), row));
            }
            gpu.context.Unmap(&self.staging, 0);
        }
        Ok(pixels)
    }
}

pub enum Source<'a> {
    File(&'a Path),
    Bytes(&'static [u8]),
}

/// A picture as blue, green, red and alpha, premultiplied. With `cover` it is made as large as it needs to be to fill that size, and cut to it.
pub fn read(from: Source, cover: Option<[u32; 2]>) -> Result<(Vec<u8>, [u32; 2])> {
    // SAFETY: calls on live objects; the bytes live as long as the program, and the pixels are written within the buffer, whose length is given.
    unsafe {
        let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
        let wic: IWICImagingFactory = CoCreateInstance(&CLSID_WICImagingFactory, None, CLSCTX_INPROC_SERVER)?;
        let decoder = match from {
            Source::File(f) => wic.CreateDecoderFromFilename(&HSTRING::from(f), None, GENERIC_READ, WICDecodeMetadataCacheOnDemand)?,
            Source::Bytes(b) => {
                let stream = wic.CreateStream()?;
                stream.InitializeFromMemory(b)?;
                wic.CreateDecoderFromStream(&stream, std::ptr::null(), WICDecodeMetadataCacheOnDemand)?
            }
        };
        let frame = decoder.GetFrame(0)?;
        let (mut w, mut h) = (0, 0);
        frame.GetSize(&mut w, &mut h)?;
        let size = cover.unwrap_or([w, h]);
        let k = (size[0] as f64 / w.max(1) as f64).max(size[1] as f64 / h.max(1) as f64);
        let full = [(w as f64 * k).ceil() as u32, (h as f64 * k).ceil() as u32];
        let scaler = wic.CreateBitmapScaler()?;
        scaler.Initialize(&frame, full[0].max(size[0]), full[1].max(size[1]), WICBitmapInterpolationModeFant)?;
        let converter = wic.CreateFormatConverter()?;
        converter.Initialize(&scaler, &GUID_WICPixelFormat32bppPBGRA, WICBitmapDitherTypeNone, None, 0.0, WICBitmapPaletteTypeCustom)?;
        let part = WICRect { X: (full[0].saturating_sub(size[0]) / 2) as i32, Y: (full[1].saturating_sub(size[1]) / 2) as i32, Width: size[0] as i32, Height: size[1] as i32 };
        let mut pixels = vec![0u8; size[0] as usize * size[1] as usize * 4];
        converter.CopyPixels(&part, size[0] * 4, &mut pixels)?;
        Ok((pixels, size))
    }
}

/// PNG keeps colours that are not multiplied by the alpha.
pub fn straight(mut pixels: Vec<u8>) -> Vec<u8> {
    for p in pixels.as_chunks_mut::<4>().0 {
        let a = p[3] as u32;
        if a > 0 && a < 255 {
            for c in &mut p[..3] {
                *c = ((*c as u32 * 255 + a / 2) / a).min(255) as u8;
            }
        }
    }
    pixels
}

pub fn write_png(pixels: &[u8], size: [u32; 2], out: &Path) -> Result<()> {
    // SAFETY: the pixels are `size` large with four bytes each; COM stays initialised until the process ends.
    unsafe {
        let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
        let wic: IWICImagingFactory = CoCreateInstance(&CLSID_WICImagingFactory, None, CLSCTX_INPROC_SERVER)?;
        let stream = wic.CreateStream()?;
        stream.InitializeFromFilename(&HSTRING::from(out), GENERIC_WRITE.0)?;
        let encoder = wic.CreateEncoder(&GUID_ContainerFormatPng, std::ptr::null())?;
        encoder.Initialize(&stream, WICBitmapEncoderNoCache)?;
        let mut frame = None;
        encoder.CreateNewFrame(&mut frame, std::ptr::null_mut())?;
        let frame = given(frame)?;
        frame.Initialize(None)?;
        frame.SetSize(size[0], size[1])?;
        let mut format = GUID_WICPixelFormat32bppBGRA;
        frame.SetPixelFormat(&mut format)?;
        frame.WritePixels(size[1], size[0] * 4, pixels)?;
        frame.Commit()?;
        encoder.Commit()
    }
}
