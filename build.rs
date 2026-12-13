//! Incorpora icona e informazioni di versione nell'exe (target GNU, con windres).
//! Se windres non c'è, l'exe viene compilato lo stesso, solo senza icona.

use std::env;
use std::path::PathBuf;
use std::process::Command;

fn main() {
    println!("cargo:rerun-if-changed=assets/app.rc");
    println!("cargo:rerun-if-changed=assets/app.ico");

    if env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("windows")
        || env::var("CARGO_CFG_TARGET_ENV").as_deref() != Ok("gnu")
    {
        return;
    }
    let out = PathBuf::from(env::var("OUT_DIR").unwrap()).join("app_res.o");
    for tool in ["windres", "x86_64-w64-mingw32-windres"] {
        let ok = Command::new(tool)
            .args(["assets/app.rc", "-O", "coff", "-o"])
            .arg(&out)
            .status()
            .is_ok_and(|s| s.success());
        if ok {
            println!("cargo:rustc-link-arg-bins={}", out.display());
            return;
        }
    }
    println!("cargo:warning=windres non trovato: exe senza icona");
}
