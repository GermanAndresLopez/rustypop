//! Compiles the shaders, so that the program carries bytecode and needs no compiler at run time, and puts the languages of `lang/` into it.

use std::path::{Path, PathBuf};

use serde_json::Value;
use windows::Win32::Graphics::Direct3D::Fxc::{D3DCOMPILE_OPTIMIZATION_LEVEL3, D3DCOMPILE_WARNINGS_ARE_ERRORS, D3DCompile};
use windows::Win32::Graphics::Direct3D::ID3DBlob;
use windows::core::PCSTR;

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

fn main() {
    println!("cargo:rerun-if-changed=shaders");
    let out = PathBuf::from(std::env::var_os("OUT_DIR").expect("cargo sets OUT_DIR"));
    languages(&out);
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
