//! The graphics devices. Made when a card is needed and let go with it.

use std::sync::atomic::{AtomicBool, Ordering};

use windows::Win32::Foundation::{E_FAIL, HMODULE};
use windows::Win32::Graphics::Direct2D::Common::{D2D1_ALPHA_MODE_PREMULTIPLIED, D2D1_PIXEL_FORMAT};
use windows::Win32::Graphics::Direct2D::{D2D1_BITMAP_OPTIONS_CANNOT_DRAW, D2D1_BITMAP_OPTIONS_NONE, D2D1_BITMAP_OPTIONS_TARGET, D2D1_BITMAP_PROPERTIES1, D2D1_DEVICE_CONTEXT_OPTIONS_NONE, D2D1_FACTORY_TYPE_SINGLE_THREADED, D2D1CreateFactory, ID2D1Bitmap1, ID2D1DeviceContext, ID2D1Factory1};
use windows::Win32::Graphics::Direct3D::{D3D_DRIVER_TYPE, D3D_DRIVER_TYPE_HARDWARE, D3D_DRIVER_TYPE_WARP, D3D_FEATURE_LEVEL_11_0};
use windows::Win32::Graphics::Direct3D11::{
    D3D11_BIND_FLAG, D3D11_BLEND_DESC, D3D11_BLEND_INV_SRC_ALPHA, D3D11_BLEND_ONE, D3D11_BLEND_OP_ADD, D3D11_BUFFER_DESC, D3D11_COLOR_WRITE_ENABLE_ALL, D3D11_CREATE_DEVICE_BGRA_SUPPORT, D3D11_CREATE_DEVICE_PREVENT_INTERNAL_THREADING_OPTIMIZATIONS,
    D3D11_RENDER_TARGET_BLEND_DESC, D3D11_SDK_VERSION, D3D11_SUBRESOURCE_DATA, D3D11_USAGE_DEFAULT, D3D11_USAGE_IMMUTABLE, D3D11CreateDevice, ID3D11BlendState, ID3D11Buffer, ID3D11Device, ID3D11DeviceContext, ID3D11Texture2D,
};
use windows::Win32::Graphics::DirectWrite::{
    DWRITE_FACTORY_TYPE_SHARED, DWRITE_FONT_STRETCH_NORMAL, DWRITE_FONT_STYLE_NORMAL, DWRITE_FONT_WEIGHT, DWRITE_PARAGRAPH_ALIGNMENT_CENTER, DWRITE_TEXT_ALIGNMENT_CENTER,
    DWRITE_TEXT_ALIGNMENT_LEADING, DWRITE_TRIMMING, DWRITE_TRIMMING_GRANULARITY_CHARACTER, DWRITE_WORD_WRAPPING_NO_WRAP, DWriteCreateFactory, IDWriteFactory, IDWriteTextFormat,
};
use windows::Win32::Graphics::Dxgi::Common::DXGI_FORMAT_UNKNOWN;
use windows::Win32::Graphics::Dxgi::{IDXGIDevice, IDXGISurface};
use windows::core::{HSTRING, Interface, Result, w};

/// Used when the font of the look is not on this PC.
const FALLBACK_FONT: &str = "Segoe UI";

#[derive(Clone)]
pub struct Gpu {
    pub device: ID3D11Device,
    pub context: ID3D11DeviceContext,
    pub dxgi: IDXGIDevice,
    pub d2d: ID2D1DeviceContext,
    pub dwrite: IDWriteFactory,
}

/// What a successful call must have given.
pub fn given<T>(v: Option<T>) -> Result<T> {
    v.ok_or_else(|| E_FAIL.into())
}

/// For trying what happens when the graphics device is lost, in builds for development only: with `RUSTYPOP_LOSE_GPU` it is lost once, at
/// the given frame.
pub fn pretend_loss(frame: u32) -> bool {
    static DONE: AtomicBool = AtomicBool::new(false);
    cfg!(debug_assertions)
        && std::env::var("RUSTYPOP_LOSE_GPU").is_ok_and(|f| f.parse() == Ok(frame))
        && !DONE.swap(true, Ordering::Relaxed)
}

impl Gpu {
    pub fn new() -> Result<Gpu> {
        let (device, context) = make(D3D_DRIVER_TYPE_HARDWARE).or_else(|e| {
            log::warn!("no graphics card can be used ({e}); drawing in software");
            make(D3D_DRIVER_TYPE_WARP)
        })?;
        let dxgi: IDXGIDevice = device.cast()?;
        // SAFETY: plain creation calls; everything they give is owned by the returned interfaces.
        unsafe {
            let factory: ID2D1Factory1 = D2D1CreateFactory(D2D1_FACTORY_TYPE_SINGLE_THREADED, None)?;
            let d2d = factory.CreateDevice(&dxgi)?.CreateDeviceContext(D2D1_DEVICE_CONTEXT_OPTIONS_NONE)?;
            let dwrite = DWriteCreateFactory(DWRITE_FACTORY_TYPE_SHARED)?;
            Ok(Gpu { device, context, dxgi, d2d, dwrite })
        }
    }

    /// A buffer that never changes, filled with `data`.
    pub fn filled<T: Copy>(&self, data: &[T], bind: D3D11_BIND_FLAG) -> Result<ID3D11Buffer> {
        let desc = D3D11_BUFFER_DESC { ByteWidth: size_of_val(data) as u32, Usage: D3D11_USAGE_IMMUTABLE, BindFlags: bind.0 as u32, ..Default::default() };
        let init = D3D11_SUBRESOURCE_DATA { pSysMem: data.as_ptr().cast(), ..Default::default() };
        let mut out = None;
        // SAFETY: `init` points at `data`, which is as long as the description says and outlives the call.
        unsafe { self.device.CreateBuffer(&desc, Some(&init), Some(&mut out))? };
        given(out)
    }

    /// A buffer for values that change with every draw. `T`'s size must be a multiple of 16.
    pub fn constants<T>(&self, bind: D3D11_BIND_FLAG) -> Result<ID3D11Buffer> {
        let desc = D3D11_BUFFER_DESC { ByteWidth: size_of::<T>() as u32, Usage: D3D11_USAGE_DEFAULT, BindFlags: bind.0 as u32, ..Default::default() };
        let mut out = None;
        // SAFETY: only the description is read.
        unsafe { self.device.CreateBuffer(&desc, None, Some(&mut out))? };
        given(out)
    }

    /// Colours over what is there (both premultiplied), or in its place.
    pub fn blend(&self, over: bool) -> Result<ID3D11BlendState> {
        let mut desc = D3D11_BLEND_DESC::default();
        desc.RenderTarget[0] = D3D11_RENDER_TARGET_BLEND_DESC {
            BlendEnable: over.into(),
            SrcBlend: D3D11_BLEND_ONE,
            DestBlend: D3D11_BLEND_INV_SRC_ALPHA,
            BlendOp: D3D11_BLEND_OP_ADD,
            SrcBlendAlpha: D3D11_BLEND_ONE,
            DestBlendAlpha: D3D11_BLEND_INV_SRC_ALPHA,
            BlendOpAlpha: D3D11_BLEND_OP_ADD,
            RenderTargetWriteMask: D3D11_COLOR_WRITE_ENABLE_ALL.0 as u8,
        };
        let mut out = None;
        // SAFETY: only the description is read.
        unsafe { self.device.CreateBlendState(&desc, Some(&mut out))? };
        given(out)
    }

    pub fn update<T: Copy>(&self, buffer: &ID3D11Buffer, value: &T) {
        // SAFETY: every buffer made by `constants` has the size of the type it is updated with.
        unsafe { self.context.UpdateSubresource(buffer, 0, None, (value as *const T).cast(), 0, 0) };
    }
}

/// A texture as something Direct2D draws from or on.
pub fn bitmap(gpu: &Gpu, texture: &ID3D11Texture2D, scale: f32, target: bool) -> Result<ID2D1Bitmap1> {
    let props = D2D1_BITMAP_PROPERTIES1 {
        pixelFormat: D2D1_PIXEL_FORMAT { format: DXGI_FORMAT_UNKNOWN, alphaMode: D2D1_ALPHA_MODE_PREMULTIPLIED },
        dpiX: 96.0 * scale,
        dpiY: 96.0 * scale,
        bitmapOptions: if target { D2D1_BITMAP_OPTIONS_TARGET | D2D1_BITMAP_OPTIONS_CANNOT_DRAW } else { D2D1_BITMAP_OPTIONS_NONE },
        ..Default::default()
    };
    // SAFETY: the texture is of the device Direct2D was made for; the bitmap keeps it alive.
    unsafe { gpu.d2d.CreateBitmapFromDxgiSurface(&texture.cast::<IDXGISurface>()?, Some(&props)) }
}

/// Whether a font of this name is on this PC.
pub fn has_font(gpu: &Gpu, font: &str) -> Result<bool> {
    let (mut fonts, mut index, mut found) = (None, 0, false.into());
    // SAFETY: calls on live objects; the string outlives them.
    unsafe {
        gpu.dwrite.GetSystemFontCollection(&mut fonts, false)?;
        given(fonts)?.FindFamilyName(&HSTRING::from(font), &mut index, &mut found)?;
    }
    Ok(found.as_bool())
}

pub fn text_format(gpu: &Gpu, font: &str, weight: DWRITE_FONT_WEIGHT, size: f32, centered: bool) -> Result<IDWriteTextFormat> {
    // SAFETY: calls on live objects; the strings outlive them.
    unsafe {
        let font = if has_font(gpu, font)? { font } else { FALLBACK_FONT };
        let f = gpu.dwrite.CreateTextFormat(&HSTRING::from(font), None, weight, DWRITE_FONT_STYLE_NORMAL, DWRITE_FONT_STRETCH_NORMAL, size, w!(""))?;
        f.SetWordWrapping(DWRITE_WORD_WRAPPING_NO_WRAP)?;
        f.SetParagraphAlignment(DWRITE_PARAGRAPH_ALIGNMENT_CENTER)?;
        f.SetTextAlignment(if centered { DWRITE_TEXT_ALIGNMENT_CENTER } else { DWRITE_TEXT_ALIGNMENT_LEADING })?;
        // A long name ends in dots.
        let dots = gpu.dwrite.CreateEllipsisTrimmingSign(&f)?;
        f.SetTrimming(&DWRITE_TRIMMING { granularity: DWRITE_TRIMMING_GRANULARITY_CHARACTER, delimiter: 0, delimiterCount: 0 }, &dots)?;
        Ok(f)
    }
}

fn make(kind: D3D_DRIVER_TYPE) -> Result<(ID3D11Device, ID3D11DeviceContext)> {
    let (mut device, mut context) = (None, None);
    // SAFETY: the out-pointers are valid for the call. Without the driver's own worker threads the device costs less memory.
    unsafe {
        D3D11CreateDevice(
            None,
            kind,
            HMODULE::default(),
            D3D11_CREATE_DEVICE_BGRA_SUPPORT | D3D11_CREATE_DEVICE_PREVENT_INTERNAL_THREADING_OPTIMIZATIONS,
            Some(&[D3D_FEATURE_LEVEL_11_0]),
            D3D11_SDK_VERSION,
            Some(&mut device),
            None,
            Some(&mut context),
        )?;
    }
    Ok((given(device)?, given(context)?))
}
