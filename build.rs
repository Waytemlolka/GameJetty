use std::{env, path::PathBuf, process::Command};
fn main() {
    println!("cargo:rerun-if-changed=app.rc");
    println!("cargo:rerun-if-changed=assets/icon.ico");
    if env::var("TARGET").unwrap() == "x86_64-pc-windows-gnu" {
        let out = PathBuf::from(env::var_os("OUT_DIR").unwrap()).join("version.o");
        let ok = Command::new("windres")
            .args(["app.rc", "-O", "coff", "-o"])
            .arg(&out)
            .status()
            .expect("MinGW windres required");
        assert!(ok.success());
        println!("cargo:rustc-link-arg={}", out.display());
    }
}
