use std::{env, path::PathBuf, process::Command};

fn main() {
    for file in [
        "assets/app.rc",
        "assets/app.manifest",
        "assets/app.ico",
        "THIRD-PARTY-NOTICES.txt",
    ] {
        println!("cargo:rerun-if-changed={file}");
    }
    let gnu = env::var("CARGO_CFG_TARGET_ENV").unwrap() == "gnu";
    let output =
        PathBuf::from(env::var_os("OUT_DIR").unwrap()).join(if gnu { "app.o" } else { "app.res" });
    let result = if gnu {
        Command::new("windres")
            .args(["-i", "assets/app.rc", "-O", "coff", "-o"])
            .arg(&output)
            .status()
    } else {
        Command::new("rc.exe")
            .args(["/nologo", "/fo"])
            .arg(&output)
            .arg("assets/app.rc")
            .status()
    };
    assert!(
        result
            .expect("Install windres or use a Visual Studio developer shell with rc.exe")
            .success()
    );
    println!("cargo:rustc-link-arg-bin=window-snap={}", output.display());
    if gnu {
        println!(
            "cargo:rustc-link-arg-bin=window-snap=-Wl,--dynamicbase,--nxcompat,--high-entropy-va,--no-insert-timestamp"
        );
    } else {
        println!("cargo:rustc-link-arg-bin=window-snap=/MANIFEST:NO");
    }
}
