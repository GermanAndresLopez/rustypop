//! The graphics devices. Made when a card is needed and let go with it.

use windows::Win32::Foundation::{E_FAIL, HMODULE};
use windows::Win32::Graphics::Direct2D::{D2D1_DEVICE_CONTEXT_OPTIONS_NONE, D2D1_FACTORY_TYPE_SINGLE_THREADED, D2D1CreateFactory, ID2D1DeviceContext, ID2D1Factory1};
use windows::Win32::Graphics::Direct3D::{D3D_DRIVER_TYPE, D3D_DRIVER_TYPE_HARDWARE, D3D_DRIVER_TYPE_WARP, D3D_FEATURE_LEVEL_11_0};
use windows::Win32::Graphics::Direct3D11::{
    D3D11_BIND_FLAG, D3D11_BUFFER_DESC, D3D11_CREATE_DEVICE_BGRA_SUPPORT, D3D11_CREATE_DEVICE_PREVENT_INTERNAL_THREADING_OPTIMIZATIONS,
    D3D11_SDK_VERSION, D3D11_SUBRESOURCE_DATA, D3D11_USAGE_DEFAULT, D3D11_USAGE_IMMUTABLE, D3D11CreateDevice, ID3D11Buffer, ID3D11Device, ID3D11DeviceContext,
};
use windows::Win32::Graphics::DirectWrite::{DWRITE_FACTORY_TYPE_SHARED, DWriteCreateFactory, IDWriteFactory};
use windows::Win32::Graphics::Dxgi::IDXGIDevice;
use windows::core::{Interface, Result};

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

    pub fn update<T: Copy>(&self, buffer: &ID3D11Buffer, value: &T) {
        // SAFETY: every buffer made by `constants` has the size of the type it is updated with.
        unsafe { self.context.UpdateSubresource(buffer, 0, None, (value as *const T).cast(), 0, 0) };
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
