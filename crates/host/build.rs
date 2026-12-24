use std::{env, ffi::c_void, fs, path::PathBuf, process::Command, ptr};

#[link(name = "cabinet", kind = "raw-dylib")]
extern "system" {
    fn CreateCompressor(way: u32, allocator: *const c_void, state: *mut *mut c_void) -> i32;
    fn Compress(
        state: *mut c_void,
        from: *const u8,
        size: usize,
        to: *mut u8,
        room: usize,
        packed: *mut usize,
    ) -> i32;
    fn CloseCompressor(state: *mut c_void) -> i32;
}
/// Pack the page Settings and the editor show, for `page.rs` to unpack.
fn pack_page(to: PathBuf) {
    const PAGE: &str = "../../ui/dist/index.html";
    const MSZIP: u32 = 2;
    println!("cargo:rerun-if-changed={PAGE}");
    let page = fs::read(PAGE).unwrap_or_else(|e| panic!("{PAGE}: {e}. Build the UI first."));
    let mut out = vec![0; page.len() * 2 + 1024];
    let (mut state, mut size) = (ptr::null_mut(), 0);
    unsafe {
        assert_ne!(CreateCompressor(MSZIP, ptr::null(), &mut state), 0);
        let (from, room) = (page.as_ptr(), out.len());
        let done = Compress(state, from, page.len(), out.as_mut_ptr(), room, &mut size);
        assert_ne!(done, 0, "the page was not packed");
        CloseCompressor(state);
    }
    fs::write(to, &out[..size]).unwrap()
}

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
    println!("cargo:rerun-if-changed=sable.manifest");
    println!("cargo:rustc-check-cfg=cfg(sable_rc)");
    if env::var("CARGO_CFG_TARGET_ENV").as_deref() == Ok("msvc") {
        // The libraries of this program come from the folder of Windows and
        // from nowhere else, as long as it has the manifest of `sable.rc`.
        // One run of it is an administrator, and its own folder can be
        // written to by any program of the person.
        println!("cargo:rustc-link-arg=/DEPENDENTLOADFLAG:0x800");
    }
    let out = PathBuf::from(env::var_os("OUT_DIR").unwrap());
    pack_page(out.join("page.bin"));
    let output = out.join("sable.res");
    let rc = sdk_compiler().unwrap_or_else(|| "rc.exe".into());
    let version = env!("CARGO_PKG_VERSION").replace('.', ",");
    let status = Command::new(rc)
        .current_dir("../..")
        .args(["/nologo", "/d", &format!("VERSION={version},0"), "/fo"])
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
