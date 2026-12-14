use std::{env, fs, path::PathBuf, process::Command};

fn sdk_compiler() -> Option<PathBuf> {
    let kits = PathBuf::from(env::var_os("ProgramFiles(x86)")?).join("Windows Kits/10/bin");
    let arch = match env::var("HOST").ok()?.split('-').next()? {
        "aarch64" => "arm64",
        "i686" => "x86",
        _ => "x64",
    };
    fs::read_dir(kits)
        .ok()?
        .flatten()
        .map(|e| e.path().join(arch).join("rc.exe"))
        .filter(|p| p.is_file())
        .max()
}

fn main() {
    println!("cargo:rerun-if-changed=../../assets/sable.ico");
    println!("cargo:rerun-if-changed=sable.rc");
    println!("cargo:rustc-check-cfg=cfg(sable_rc)");
    let output = PathBuf::from(env::var_os("OUT_DIR").unwrap()).join("sable.res");
    let rc = sdk_compiler().unwrap_or_else(|| "rc.exe".into());
    let status = Command::new(rc)
        .current_dir("../..")
        .args(["/nologo", "/fo"])
        .arg(&output)
        .arg("crates/host/sable.rc")
        .status();
    match status {
        Ok(code) if code.success() => {
            println!("cargo:rustc-cfg=sable_rc");
            println!("cargo:rustc-link-arg={}", output.display());
        }
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => {
            println!(
                "cargo:warning=rc.exe unavailable. Using the runtime Marten PNG without a PE icon."
            );
        }
        other => panic!("Windows icon resource compilation failed: {other:?}"),
    }
}
