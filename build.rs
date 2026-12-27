//! Compiles the shaders, so that the program carries bytecode and needs no compiler at run time.

use std::path::PathBuf;
use windows::Win32::Graphics::Direct3D::Fxc::{D3DCOMPILE_OPTIMIZATION_LEVEL3, D3DCOMPILE_WARNINGS_ARE_ERRORS, D3DCompile};
use windows::Win32::Graphics::Direct3D::ID3DBlob;
use windows::core::PCSTR;

fn bytes(blob: &ID3DBlob) -> &[u8] {
    // SAFETY: the blob owns that many bytes for as long as it lives.
    unsafe { std::slice::from_raw_parts(blob.GetBufferPointer().cast(), blob.GetBufferSize()) }
}

fn main() {
    println!("cargo:rerun-if-changed=shaders");
    let out = PathBuf::from(std::env::var_os("OUT_DIR").expect("cargo sets OUT_DIR"));
    let entries = [
        ("scene", "vs_model", "vs_5_0"),
        ("scene", "ps_model", "ps_5_0"),
        ("scene", "ps_retro", "ps_5_0"),
        ("scene", "ps_hologram", "ps_5_0"),
        ("scene", "vs_depth", "vs_5_0"),
        ("scene", "vs_ground", "vs_5_0"),
        ("scene", "ps_ground", "ps_5_0"),
        ("card", "vs_card", "vs_5_0"),
        ("card", "ps_card", "ps_5_0"),
        ("card", "vs_picture", "vs_5_0"),
        ("card", "ps_picture", "ps_5_0"),
    ];
    for (file, entry, target) in entries {
        let path = format!("shaders/{file}.hlsl");
        let source = std::fs::read(&path).expect("the shader source is there");
        let (name, entry_z, target_z) = (format!("{path}\0"), format!("{entry}\0"), format!("{target}\0"));
        let (mut code, mut errors) = (None, None);
        // SAFETY: the source is given with its length, the names are terminated and outlive the call.
        let result = unsafe {
            D3DCompile(
                source.as_ptr().cast(),
                source.len(),
                PCSTR(name.as_ptr()),
                None,
                None,
                PCSTR(entry_z.as_ptr()),
                PCSTR(target_z.as_ptr()),
                D3DCOMPILE_OPTIMIZATION_LEVEL3 | D3DCOMPILE_WARNINGS_ARE_ERRORS,
                0,
                &mut code,
                Some(&mut errors),
            )
        };
        if let Err(e) = result {
            panic!("{path} {entry}: {e}\n{}", errors.as_ref().map_or(String::new(), |b| String::from_utf8_lossy(bytes(b)).into_owned()));
        }
        let code = code.expect("a compiled shader");
        std::fs::write(out.join(format!("{entry}.cso")), bytes(&code)).expect("OUT_DIR is writable");
    }
}
