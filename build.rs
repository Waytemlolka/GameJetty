use std::{env, fs, path::PathBuf, process::Command};

fn main() {
    // Packaged source can carry older file timestamps than the previous build.
    println!("cargo:rerun-if-env-changed=GAMEJETTY_PACKAGE_REVISION");
    println!("cargo:rerun-if-changed=app.rc");
    println!("cargo:rerun-if-changed=assets/icon.ico");
    if env::var("TARGET").unwrap() == "x86_64-pc-windows-gnu" {
        let out = PathBuf::from(env::var_os("OUT_DIR").unwrap());
        // Some MinGW windres builds lose non-ASCII characters in CLI paths.
        // Let Rust handle the full paths and keep all windres arguments relative.
        fs::create_dir_all(out.join("assets")).expect("create resource directory");
        for name in ["app.rc", "assets/icon.ico"] {
            fs::copy(name, out.join(name)).expect("stage Windows resource");
        }
        let status = Command::new("windres")
            .current_dir(&out)
            .args(["app.rc", "-O", "coff", "-o", "version.o"])
            .status()
            .expect("MinGW windres required");
        assert!(status.success(), "windres failed to compile app.rc");
        println!("cargo:rustc-link-arg={}", out.join("version.o").display());
    }
}
