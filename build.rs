//! Compiles the shaders, so that the program carries bytecode and needs no compiler at run time, puts the languages of `lang/` into it, and
//! gives the exe its icon and version.

use std::path::{Path, PathBuf};

use serde_json::Value;
use windows::Win32::Graphics::Direct3D::Fxc::{D3DCOMPILE_OPTIMIZATION_LEVEL3, D3DCOMPILE_WARNINGS_ARE_ERRORS, D3DCompile};
use windows::Win32::Graphics::Direct3D::ID3DBlob;
use windows::core::PCSTR;

#[path = "src/logo.rs"]
mod logo;

fn bytes(blob: &ID3DBlob) -> &[u8] {
    // SAFETY: the blob owns that many bytes for as long as it lives.
    unsafe { std::slice::from_raw_parts(blob.GetBufferPointer().cast(), blob.GetBufferSize()) }
}

/// Every `lang/<code>.json` becomes a language of the program.
fn languages(out: &Path) {
    println!("cargo:rerun-if-changed=lang");
    let mut files: Vec<PathBuf> = std::fs::read_dir("lang").expect("the folder lang is there").map(|f| f.expect("lang can be read").path()).collect();
    files.retain(|f| f.extension().is_some_and(|e| e == "json"));
    files.sort();
    let mut code = String::from("static LANGUAGES: &[Language] = &[\n    Language { code: \"en\", name: \"English\", texts: &[] },\n");
    for file in files {
        println!("cargo:rerun-if-changed={}", file.display());
        let name = file.display();
        let id = file.file_stem().and_then(|s| s.to_str()).unwrap_or_else(|| panic!("{name}: the file's name has to be a language code, such as fr.json"));
        let text = std::fs::read_to_string(&file).unwrap_or_else(|e| panic!("{name}: {e}"));
        let json: Value = serde_json::from_str(text.trim_start_matches('\u{feff}')).unwrap_or_else(|e| panic!("{name} is not valid JSON: {e}"));
        let own = json["language"].as_str().unwrap_or_else(|| panic!("{name}: \"language\" has to be the language's name in itself, such as \"Français\""));
        let texts = json["translations"].as_object().unwrap_or_else(|| panic!("{name}: \"translations\" is missing"));
        // Sorted as the program searches them; one that is still empty stays English.
        let mut pairs: Vec<(&str, &str)> = texts.iter().map(|(k, v)| (k.as_str(), v.as_str().unwrap_or_else(|| panic!("{name}: \"{k}\" has to be a text")))).collect();
        pairs.retain(|(_, v)| !v.trim().is_empty());
        pairs.sort();
        code += &format!("    Language {{ code: {id:?}, name: {own:?}, texts: &{pairs:?} }},\n");
    }
    code += "];\n";
    std::fs::write(out.join("languages.rs"), code).expect("OUT_DIR is writable");
}

/// One entry of a .res file, which the linker takes as it is: no resource compiler is needed.
fn resource(res: &mut Vec<u8>, kind: u16, id: u16, data: &[u8]) {
    res.extend((data.len() as u32).to_le_bytes());
    res.extend(32u32.to_le_bytes());
    for v in [0xffff, kind, 0xffff, id] {
        res.extend(v.to_le_bytes());
    }
    // Data version, flags (movable, discardable), language (US English), version, characteristics.
    res.extend(0u32.to_le_bytes());
    res.extend(0x1030u16.to_le_bytes());
    res.extend(0x0409u16.to_le_bytes());
    res.extend([0; 8]);
    res.extend(data);
    res.resize(res.len().next_multiple_of(4), 0);
}

/// A picture as icons hold it: 32 bits, from the bottom to the top, with an empty mask after it.
fn icon(size: usize) -> Vec<u8> {
    let mut out = Vec::new();
    for v in [40, size as u32, size as u32 * 2, 1 | 32 << 16, 0, 0, 0, 0, 0, 0] {
        out.extend(v.to_le_bytes());
    }
    for row in logo::pixels(size).chunks(size * 4).rev() {
        for p in row.as_chunks::<4>().0 {
            let a = p[3] as u32;
            out.extend([0, 1, 2].map(|c| (p[c] as u32 * 255 + a / 2).checked_div(a).unwrap_or(0).min(255) as u8));
            out.push(p[3]);
        }
    }
    out.resize(out.len() + size.div_ceil(32) * 4 * size, 0);
    out
}

/// A node of the version information: its length, the length of its value, whether that is text, the name, the value and the children.
fn version_node(name: &str, value: &[u8], value_len: usize, text: bool, children: &[Vec<u8>]) -> Vec<u8> {
    let mut out = vec![0, 0];
    out.extend((value_len as u16).to_le_bytes());
    out.extend((text as u16).to_le_bytes());
    out.extend(wide(name));
    out.resize(out.len().next_multiple_of(4), 0);
    out.extend(value);
    for child in children {
        out.resize(out.len().next_multiple_of(4), 0);
        out.extend(child);
    }
    let len = out.len() as u16;
    out[..2].copy_from_slice(&len.to_le_bytes());
    out
}

fn wide(s: &str) -> Vec<u8> {
    s.encode_utf16().chain([0]).flat_map(u16::to_le_bytes).collect()
}

fn resources(out: &Path) {
    println!("cargo:rerun-if-changed=src/logo.rs");
    println!("cargo:rerun-if-changed=assets/rustypop-256.png");
    let mut res = Vec::new();
    // A file begins with an empty entry.
    for v in [0u32, 32, 0xffff, 0xffff, 0, 0, 0, 0] {
        res.extend(v.to_le_bytes());
    }
    let mut pictures: Vec<(usize, Vec<u8>)> = [16, 20, 24, 32, 40, 48, 64].map(|s| (s, icon(s))).into();
    // The large one is a PNG: 12 KB and not 270.
    pictures.push((256, std::fs::read("assets/rustypop-256.png").expect("the logo is there")));
    let mut group = [0u16, 1, pictures.len() as u16].map(u16::to_le_bytes).concat();
    for (i, (size, data)) in pictures.iter().enumerate() {
        let id = i as u16 + 1;
        resource(&mut res, 3, id, data);
        // 256 is written as 0.
        group.extend([*size as u8, *size as u8, 0, 0, 1, 0, 32, 0]);
        group.extend((data.len() as u32).to_le_bytes());
        group.extend(id.to_le_bytes());
    }
    resource(&mut res, 14, 1, &group);

    let version = std::env::var("CARGO_PKG_VERSION").expect("cargo sets it");
    let n: Vec<u32> = version.split('.').map(|v| v.parse().unwrap_or(0)).collect();
    let (high, low) = (n[0] << 16 | n[1], n[2] << 16);
    // VS_FIXEDFILEINFO: signature, layout, the version of file and product, flags, Windows, a program.
    let fixed = [0xfeef_04bd, 0x1_0000, high, low, high, low, 0x3f, 0, 0x4_0004, 1, 0, 0, 0].map(u32::to_le_bytes).concat();
    let text = |name, value: &str| version_node(name, &wide(value), value.encode_utf16().count() + 1, true, &[]);
    let texts = [
        text("FileDescription", "RustyPop"),
        text("FileVersion", &version),
        text("InternalName", "rustypop"),
        text("LegalCopyright", "MIT License"),
        text("OriginalFilename", "rustypop.exe"),
        text("ProductName", "RustyPop"),
        text("ProductVersion", &version),
    ];
    let strings = version_node("StringFileInfo", &[], 0, true, &[version_node("040904b0", &[], 0, true, &texts)]);
    let translation = version_node("VarFileInfo", &[], 0, true, &[version_node("Translation", &[0x09, 0x04, 0xb0, 0x04], 4, false, &[])]);
    resource(&mut res, 16, 1, &version_node("VS_VERSION_INFO", &fixed, fixed.len(), false, &[strings, translation]));

    let file = out.join("rustypop.res");
    std::fs::write(&file, res).expect("OUT_DIR is writable");
    if std::env::var("CARGO_CFG_TARGET_ENV").is_ok_and(|e| e == "msvc") {
        println!("cargo:rustc-link-arg-bins={}", file.display());
    }
}

fn main() {
    println!("cargo:rerun-if-changed=shaders");
    let out = PathBuf::from(std::env::var_os("OUT_DIR").expect("cargo sets OUT_DIR"));
    languages(&out);
    resources(&out);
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
