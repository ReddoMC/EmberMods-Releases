use std::{env, fs, path::PathBuf, process::Command};
fn main() {
    let root = PathBuf::from(env::var("CARGO_MANIFEST_DIR").unwrap());
    let out = PathBuf::from(env::var("OUT_DIR").unwrap());
    println!("cargo:rerun-if-changed=src/assets");
    println!("cargo:rerun-if-changed=src/windows.rc");
    let mut table = String::from("static COVERS:&[&[u8]]=&[\n");
    for f in fs::read_to_string("src/assets/covers.txt").unwrap().lines() {
        let p = root.join("src/assets/covers").join(f);
        assert!(p.is_file(), "Missing cover {f}");
        table.push_str(&format!("include_bytes!({:?}),\n", p))
    }
    fs::write(out.join("covers.rs"), table + "];").unwrap();
    let obj = out.join("ember-icon.o");
    let cat =
        env::var("EMBER_CAT").unwrap_or_else(|_| "C:/Program Files/Git/usr/bin/cat.exe".into());
    let ok = Command::new("windres.exe")
        .arg("--preprocessor")
        .arg(format!("\"{cat}\""))
        .args(["-i", "src/windows.rc", "-O", "coff", "-o"])
        .arg(&obj)
        .status()
        .unwrap();
    assert!(ok.success(), "Failed to embed application icon");
    println!("cargo:rustc-link-arg={}", obj.display());
}
