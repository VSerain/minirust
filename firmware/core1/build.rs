//! Compile le décodeur MP3 Helix (C, `helix/`) et nos ajouts en C (`c/`) en bibliothèque
//! statique pour le cœur 1.
//! Pas de dépendance `cc` : un appel direct à `arm-none-eabi-gcc`, puis `ar`.
use std::path::{Path, PathBuf};
use std::process::Command;

fn main() {
    let out = PathBuf::from(std::env::var("OUT_DIR").unwrap());
    let helix = Path::new("helix");
    let mut sources: Vec<PathBuf> = Vec::new();
    for dir in [helix.to_path_buf(), helix.join("real"), PathBuf::from("c")] {
        for entry in std::fs::read_dir(&dir).unwrap() {
            let path = entry.unwrap().path();
            if path.extension().is_some_and(|e| e == "c") {
                sources.push(path);
            }
        }
    }
    sources.sort();
    let mut objects = Vec::new();
    for source in &sources {
        println!("cargo:rerun-if-changed={}", source.display());
        let object = out.join(source.file_stem().unwrap()).with_extension("o");
        let status = Command::new("arm-none-eabi-gcc")
            .args(["-mcpu=cortex-m3", "-mthumb", "-mfloat-abi=soft", "-O2", "-ffunction-sections", "-fdata-sections"])
            .args(["-fno-common", "-ffreestanding", "-Wno-unused-but-set-variable"])
            .arg("-I").arg(helix.join("pub"))
            .arg("-I").arg(helix.join("real"))
            .arg("-c").arg(source)
            .arg("-o").arg(&object)
            .status()
            .expect("arm-none-eabi-gcc introuvable");
        assert!(status.success(), "échec de compilation : {}", source.display());
        objects.push(object);
    }
    for header in ["pub", "real"] {
        println!("cargo:rerun-if-changed={}", helix.join(header).display());
    }
    let library = out.join("libhelix.a");
    let _ = std::fs::remove_file(&library);
    let status = Command::new("arm-none-eabi-ar").arg("crs").arg(&library).args(&objects).status().expect("arm-none-eabi-ar introuvable");
    assert!(status.success());
    println!("cargo:rustc-link-search=native={}", out.display());
    println!("cargo:rustc-link-lib=static=helix");
    println!("cargo:rerun-if-changed=build.rs");
}
