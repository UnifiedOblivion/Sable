//! On-demand Whisper installation and loopback speech/assistant routing.
//! Only catalog entries have write paths. PATH workers are read-only.
use crate::{
    context::ScreenContext,
    http::{self, AskReply, AskRequest, CleanupRequest, Piece, SttRequest, Transport, VoiceError},
    sapi,
};
use platform_win::{
    files,
    preferences::{
        LocalLlmMode, LocalSttEngine as Engine, LocalWhisperModel as Model, Preferences, VoiceMode,
    },
    storage,
};
use serde::{Deserialize, Serialize};
use std::{
    ffi::OsString,
    fs,
    io::{Read, Write},
    os::windows::{fs::MetadataExt, io::AsRawHandle, process::CommandExt},
    path::{Path, PathBuf},
    process::{Command, Stdio},
    sync::{
        atomic::{AtomicBool, Ordering},
        Arc,
    },
    time::{Duration, Instant},
};
use windows::Win32::{
    Foundation::HANDLE, Security::Cryptography::*, System::Threading::WaitForSingleObject,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Asset {
    Runtime,
    Model(Model),
}

#[derive(Serialize)]
pub struct Entry {
    pub asset: Asset,
    pub name: &'static str,
    pub bytes: u64,
    pub installed: bool,
    #[serde(skip)]
    hash: &'static str,
}

fn catalog(asset: Asset) -> Entry {
    let (name, bytes, hash) = match asset {
        Asset::Runtime => (
            "whisper-cli.exe",
            9168428,
            "ecca07b277d943e9b9f4712856a144b857271a6b333104e511e1988e80db582b",
        ),
        Asset::Model(Model::TinyEn) => (
            "ggml-tiny.en.bin",
            77704715,
            "921e4cf8686fdd993dcd081a5da5b6c365bfde1162e72b08d75ac75289920b1f",
        ),
        Asset::Model(Model::BaseEn) => (
            "ggml-base.en.bin",
            147964211,
            "a03779c86df3323075f5e796cb2ce5029f00ec8869eee3fdfb897afe36c6d002",
        ),
        Asset::Model(Model::SmallEn) => (
            "ggml-small.en.bin",
            487614201,
            "c6138d6d58ecc8322097e0f987c32f1be8bb0a18532a3f88f734d1bbf9c41e5d",
        ),
        Asset::Model(Model::LargeV3Turbo) => (
            "ggml-large-v3-turbo-q5_0.bin",
            574041195,
            "394221709cd5ad1f40c46e6031ca61bce88931e6e088c188294c6d5a55ffa7e2",
        ),
        // The smaller of two: as few words wrong as the one of 669 MB on 68
        // clips, and a third quicker.
        Asset::Model(Model::ParakeetV3) => (
            "ggml-parakeet-tdt-0.6b-v3-q4_0.bin",
            355615679,
            "aa7fe2f5fb47d863ca23e8b1d490632d63a2599f515268b6d6bd656158dad45e",
        ),
    };
    Entry {
        asset,
        name,
        bytes,
        hash,
        installed: false,
    }
}

fn path_in(root: &Path, dir: &str, name: &str) -> Option<PathBuf> {
    if !matches!(dir, "bin" | "whisper")
        || name.is_empty()
        || name.contains("..")
        || !name
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"._-".contains(&b))
    {
        return None;
    }
    let path = root.join("models").join(dir).join(name);
    if !files::allowed(&path) {
        return None;
    }
    for parent in path.ancestors() {
        match fs::symlink_metadata(parent) {
            Ok(m) if m.file_attributes() & 0x400 != 0 => return None,
            Err(e) if e.kind() != std::io::ErrorKind::NotFound => return None,
            _ => {}
        }
    }
    Some(path)
}
fn path(dir: &str, name: &str) -> Result<PathBuf, String> {
    storage::data_dir()
        .and_then(|root| path_in(&root, dir, name))
        .ok_or_else(|| "Unsafe Sable model path".into())
}

const PARAKEET: &str = "parakeet-cli.exe";

fn runtime() -> Option<PathBuf> {
    program(&["whisper-cli.exe", "main.exe"])
}
/// The program that runs a model. Both come in the one archive.
fn worker(model: Model) -> Option<PathBuf> {
    if model == Model::ParakeetV3 {
        program(&[PARAKEET])
    } else {
        runtime()
    }
}
fn program(names: &[&str]) -> Option<PathBuf> {
    for exe in names {
        if let Ok(p) = path("bin", exe) {
            if p.is_file() {
                return Some(p);
            }
        }
    }
    let dirs = std::env::var_os("PATH")?;
    for exe in names {
        for dir in std::env::split_paths(&dirs) {
            let p = dir.join(exe);
            // Check allowed() (no I/O) and non-following symlink_metadata()
            // (1 stat syscall) before files::local()'s ancestor walk.
            if files::allowed(&p)
                && fs::symlink_metadata(&p).is_ok_and(|m| m.file_type().is_file())
                && files::local(&p)
            {
                return Some(p);
            }
        }
    }
    None
}
fn model_path(model: Model) -> Option<PathBuf> {
    let entry = catalog(Asset::Model(model));
    path("whisper", entry.name).ok().filter(|p| {
        p.metadata()
            .is_ok_and(|m| m.is_file() && m.len() == entry.bytes)
    })
}

pub fn library() -> Vec<Entry> {
    [
        Asset::Runtime,
        Asset::Model(Model::TinyEn),
        Asset::Model(Model::BaseEn),
        Asset::Model(Model::SmallEn),
        Asset::Model(Model::ParakeetV3),
        Asset::Model(Model::LargeV3Turbo),
    ]
    .into_iter()
    .map(|asset| {
        let mut entry = catalog(asset);
        entry.installed = match asset {
            Asset::Runtime => runtime().is_some(),
            // Somebody with Whisper from before has the archive without this
            // program in it. The download brings what is missing.
            Asset::Model(m @ Model::ParakeetV3) => ready(m),
            Asset::Model(m) => model_path(m).is_some(),
        };
        entry
    })
    .collect()
}

fn ready(model: Model) -> bool {
    model_path(model).is_some() && worker(model).is_some()
}

pub fn delete_model(model: Model) -> Result<(), String> {
    if crate::simulated() {
        return Err("Disabled in fixtures".into());
    }
    fs::remove_file(path("whisper", catalog(Asset::Model(model)).name)?).map_err(|e| e.to_string())
}

struct Digest(BCRYPT_HASH_HANDLE);
impl Drop for Digest {
    fn drop(&mut self) {
        unsafe {
            let _ = BCryptDestroyHash(self.0);
        }
    }
}
impl Digest {
    fn new() -> Result<Self, String> {
        let mut h = Default::default();
        unsafe { BCryptCreateHash(BCRYPT_SHA256_ALG_HANDLE, &mut h, None, None, 0) }
            .ok()
            .map_err(|e| e.to_string())?;
        Ok(Self(h))
    }
    fn finish(&self) -> Result<String, String> {
        let mut output = [0; 32];
        unsafe { BCryptFinishHash(self.0, &mut output, 0) }
            .ok()
            .map_err(|e| e.to_string())?;
        Ok(output.iter().map(|x| format!("{x:02x}")).collect())
    }
}
struct Pending(PathBuf);
impl Drop for Pending {
    fn drop(&mut self) {
        let _ = fs::remove_file(&self.0);
    }
}

/// A download Sable was closed in the middle of stays behind, half a
/// gigabyte of it. The next one of the same file clears it away.
fn clear_abandoned(dir: &Path, name: &str) {
    let own = std::process::id().to_string();
    for file in fs::read_dir(dir).into_iter().flatten().flatten() {
        let abandoned = file
            .file_name()
            .to_str()
            .and_then(|n| {
                n.strip_prefix(name)?
                    .strip_prefix('.')?
                    .strip_suffix(".tmp")
            })
            .is_some_and(|id| id != own && id.bytes().all(|b| b.is_ascii_digit()));
        if abandoned {
            let _ = fs::remove_file(file.path());
        }
    }
}

fn pending(dir: &str, name: &str) -> Result<(fs::File, Pending), String> {
    let tmp = path(dir, &format!("{name}.{}.tmp", std::process::id()))?;
    let folder = tmp.parent().unwrap();
    fs::create_dir_all(folder).map_err(|e| e.to_string())?;
    clear_abandoned(folder, name);
    let file = fs::File::create_new(&tmp).map_err(|e| e.to_string())?;
    Ok((file, Pending(tmp)))
}

pub fn install(
    asset: Asset,
    cancel: &AtomicBool,
    mut progress: impl FnMut(u64, u64),
) -> Result<(), String> {
    if crate::simulated() {
        return Err("Disabled in fixtures".into());
    }
    if asset == Asset::Model(Model::ParakeetV3) {
        if worker(Model::ParakeetV3).is_none() {
            // By name: a closure here would be a new type in each round, without end.
            fn unseen(_: u64, _: u64) {}
            install(Asset::Runtime, cancel, unseen)?;
        }
        if ready(Model::ParakeetV3) {
            return Ok(());
        }
    }
    let entry = catalog(asset);
    let (dir, url) = match asset {
        Asset::Runtime => (
            "bin",
            "https://github.com/ggml-org/whisper.cpp/releases/download/b5907/whisper-bin-x64.zip"
                .into(),
        ),
        Asset::Model(model) => (
            "whisper",
            format!(
                "https://huggingface.co/{}/resolve/main/{}",
                if model == Model::ParakeetV3 {
                    "ggml-org/parakeet-GGUF"
                } else {
                    "ggerganov/whisper.cpp"
                },
                entry.name
            ),
        ),
    };
    let hash = Digest::new()?;
    let (mut file, tmp) = pending(dir, entry.name)?;
    let mut received = 0;
    let mut reported = 0;
    let result = http::transfer(&url, true, None, |chunk| {
        if cancel.load(Ordering::Acquire) {
            return Err("Download cancelled".into());
        }
        received += chunk.len() as u64;
        if received > entry.bytes {
            return Err("Unexpected download size".into());
        }
        unsafe { BCryptHashData(hash.0, chunk, 0) }
            .ok()
            .map_err(|e| e.to_string())?;
        file.write_all(chunk).map_err(|e| e.to_string())?;
        if received * 100 / entry.bytes > reported {
            reported = received * 100 / entry.bytes;
            progress(received, entry.bytes);
        }
        Ok(())
    });
    let synced = file.sync_all();
    drop(file);
    result?;
    synced.map_err(|e| e.to_string())?;
    if received != entry.bytes || hash.finish()? != entry.hash {
        return Err("Download failed SHA-256 verification".into());
    }
    if cancel.load(Ordering::Acquire) {
        return Err("Download cancelled".into());
    }
    if asset == Asset::Runtime {
        install_runtime(&fs::read(&tmp.0).map_err(|e| e.to_string())?, cancel)
    } else {
        fs::rename(&tmp.0, path(dir, entry.name)?).map_err(|e| e.to_string())
    }
}

// The pinned x64 archive uses regular ZIP central-directory entries. Ignore
// every directory and tool except the two CLIs and their sibling DLLs. Never
// use an archive path as a destination. Publish the executables last.
fn install_runtime(zip: &[u8], cancel: &AtomicBool) -> Result<(), String> {
    let mut entries = Vec::new();
    unpack(zip, |name, program, bytes| {
        let dest = path("bin", name)?;
        let (mut file, tmp) = pending("bin", name)?;
        file.write_all(&bytes)
            .and_then(|_| file.sync_all())
            .map_err(|e| e.to_string())?;
        drop(file);
        entries.push((program, tmp, dest));
        Ok(())
    })?;
    entries.sort_by_key(|e| e.0);
    if entries.iter().filter(|e| e.0).count() != 2 {
        return Err("Whisper CLI missing".into());
    }
    if cancel.load(Ordering::Acquire) {
        return Err("Download cancelled".into());
    }
    for (_, tmp, dest) in entries {
        fs::rename(&tmp.0, dest).map_err(|e| e.to_string())?
    }
    Ok(())
}

/// Hands over each file that is wanted: its name, whether it is one of the
/// two programs, and what is in it.
fn unpack(
    zip: &[u8],
    mut take: impl FnMut(&str, bool, Vec<u8>) -> Result<(), String>,
) -> Result<(), String> {
    let invalid = "Invalid Whisper release archive";
    let word = |i: usize| -> Result<usize, String> {
        Ok(u16::from_le_bytes(zip.get(i..i + 2).ok_or(invalid)?.try_into().unwrap()) as usize)
    };
    let long = |i: usize| -> Result<usize, String> {
        Ok(u32::from_le_bytes(zip.get(i..i + 4).ok_or(invalid)?.try_into().unwrap()) as usize)
    };
    let end = zip
        .windows(4)
        .rposition(|b| b == b"PK\x05\x06")
        .ok_or(invalid)?;
    let mut i = long(end + 16)?;
    for _ in 0..word(end + 10)? {
        if long(i)? != 0x02014b50 {
            return Err(invalid.into());
        }
        let n = word(i + 28)?;
        let full = std::str::from_utf8(zip.get(i + 46..i + 46 + n).ok_or(invalid)?)
            .map_err(|_| invalid)?;
        let name = full.rsplit(['/', '\\']).next().ok_or(invalid)?;
        let program = matches!(name, "whisper-cli.exe" | PARAKEET);
        if program || name.ends_with(".dll") {
            let pos = long(i + 42)?;
            let offset = pos + 30 + word(pos + 26)? + word(pos + 28)?;
            let data = zip.get(offset..offset + long(i + 20)?).ok_or(invalid)?;
            let size = long(i + 24)?;
            if size > 64 * 1024 * 1024 {
                return Err(invalid.into());
            }
            let bytes = match word(i + 10)? {
                0 if data.len() == size => data.to_vec(),
                8 => storage::inflate_entry(data, size).map_err(|e| e.to_string())?,
                _ => return Err(invalid.into()),
            };
            take(name, program, bytes)?;
        }
        i += 46 + n + word(i + 30)? + word(i + 32)?;
    }
    Ok(())
}

/// Parakeet takes no word list, and stops at a word it does not know.
fn args(exe: &Path, model: &Path, prompt: &str) -> Vec<OsString> {
    let mut args = vec![
        "-m".into(),
        model.into(),
        "--no-prints".into(),
        "-f".into(),
        "-".into(),
    ];
    if exe.ends_with(PARAKEET) {
        return args;
    }
    // Whisper takes "-" for where the text goes as well, and then writes only
    // what it is told to write. Without this it says nothing at all.
    args.extend(["--no-timestamps".into(), "-otxt".into()]);
    if !prompt.is_empty() {
        args.extend([OsString::from("--prompt"), prompt.into()])
    }
    args
}
/// One take through a program of its own. It ends with the take, and all of
/// its memory with it.
fn whisper(
    exe: &Path,
    model: &Path,
    prompt: &str,
    wav: &[u8],
    stop: &AtomicBool,
) -> Result<String, String> {
    // A test may start one it brought itself, and nothing of the owner's.
    let brought = cfg!(test) && !exe.starts_with(storage::data_dir().unwrap_or_default());
    if crate::simulated() && !brought || stop.load(Ordering::Acquire) {
        return Err("Cancelled".into());
    }
    let mut child = Command::new(exe)
        .args(args(exe, model, prompt))
        .creation_flags(0x08000000)
        .current_dir(exe.parent().unwrap())
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|e| format!("Could not start Whisper: {e}"))?;
    let mut input = child.stdin.take().unwrap();
    let mut output = child.stdout.take().unwrap();
    std::thread::scope(|scope| {
        let writer = scope.spawn(move || input.write_all(wav));
        let reader = scope.spawn(move || {
            let mut bytes = Vec::new();
            output.read_to_end(&mut bytes).map(|_| bytes)
        });
        let start = Instant::now();
        loop {
            if stop.load(Ordering::Acquire) || start.elapsed() > Duration::from_secs(180) {
                let _ = child.kill();
                let _ = child.wait();
                return Err("Whisper cancelled or timed out".into());
            }
            match child.try_wait() {
                Ok(Some(exit)) if exit.success() => break,
                Ok(Some(_)) => return Err("Whisper failed to transcribe".into()),
                Err(e) => {
                    let _ = child.kill();
                    let _ = child.wait();
                    return Err(e.to_string());
                }
                // Awake the moment it ends, and now and then for a stop.
                // SAFETY: `child` owns the handle and outlives the wait.
                Ok(None) => unsafe {
                    WaitForSingleObject(HANDLE(child.as_raw_handle()), 25);
                },
            }
        }
        writer.join().unwrap().map_err(|e| e.to_string())?;
        let bytes = reader.join().unwrap().map_err(|e| e.to_string())?;
        Ok(http::clean_transcript(&String::from_utf8_lossy(&bytes)))
    })
}

pub fn effective(p: &Preferences) -> Engine {
    if p.voice_mode == VoiceMode::Local
        && p.local_stt_engine == Engine::Whisper
        && !ready(p.local_whisper_model)
    {
        Engine::WindowsOffline
    } else {
        p.local_stt_engine
    }
}
pub fn label(p: &Preferences) -> &'static str {
    label_and_fallback(p).0
}
/// The fallback hint follows the resolved engine, independent of its display name.
pub fn label_and_fallback(p: &Preferences) -> (&'static str, bool) {
    if p.voice_mode == VoiceMode::Cloud {
        return ("Cloud", false);
    }
    match effective(p) {
        Engine::Whisper if p.local_whisper_model == Model::ParakeetV3 => ("Parakeet", false),
        Engine::Whisper => ("Whisper", false),
        Engine::WindowsOffline => ("SAPI", p.local_stt_engine == Engine::Whisper),
        Engine::LocalServer => ("Local Server", false),
    }
}
#[derive(Clone)]
pub struct Local {
    pub prefs: Preferences,
    pub screen: ScreenContext,
    pub stop: Arc<AtomicBool>,
}
impl Transport for Local {
    fn writing(
        &self,
        body: serde_json::Value,
        seconds: u64,
    ) -> Result<serde_json::Value, VoiceError> {
        let server = self.clone();
        http::within(std::time::Duration::from_secs(seconds), move || {
            server.chat(body, seconds, &mut |_| true)
        })
    }
    fn complete(
        &self,
        body: serde_json::Value,
        delta: &mut dyn FnMut(&str),
    ) -> Result<serde_json::Value, VoiceError> {
        self.chat(body, 90, &mut |piece| {
            if let Piece::Text(text) = piece {
                delta(text)
            }
            true
        })
    }
    fn chat(
        &self,
        mut body: serde_json::Value,
        seconds: u64,
        on: &mut dyn FnMut(Piece<'_>) -> bool,
    ) -> Result<serde_json::Value, VoiceError> {
        let p = &self.prefs;
        if p.local_llm_mode != LocalLlmMode::LocalServer
            || platform_win::preferences::loopback(&p.local_llm_url).is_none()
        {
            return Err(VoiceError::Local(
                "Enable a loopback Local Server for Ask".into(),
            ));
        }
        body["model"] = p.local_llm_model.clone().into();
        let url = format!("{}/chat/completions", p.local_llm_url.trim_end_matches('/'));
        http::ask_local(http::for_local(body), |body| {
            http::chat_at(&url, None, body, seconds, on)
        })
    }
    fn transcribe(&self, r: &SttRequest<'_>) -> Result<String, VoiceError> {
        let p = &self.prefs;
        let prompt = self.screen.vocabulary();
        match effective(p) {
            Engine::WindowsOffline => {
                sapi::transcribe(r.wav, &self.stop).map_err(VoiceError::Local)
            }
            Engine::Whisper => {
                let exe = worker(p.local_whisper_model)
                    .ok_or_else(|| VoiceError::Local("Missing Whisper worker".into()))?;
                let model = model_path(p.local_whisper_model)
                    .ok_or_else(|| VoiceError::Local("Missing Whisper model".into()))?;
                whisper(&exe, &model, &prompt, r.wav, &self.stop).map_err(VoiceError::Local)
            }
            Engine::LocalServer => {
                http::local_stt(&p.local_stt_url, &p.local_stt_model, r.wav, &prompt)
            }
        }
    }
    fn ask(&self, r: &AskRequest<'_>) -> Result<AskReply, VoiceError> {
        let p = &self.prefs;
        if p.local_llm_mode == LocalLlmMode::Off {
            return Err(VoiceError::Local(
                "Local Server is off. Turn it on in Voice & Assistant.".into(),
            ));
        }
        http::local_chat(
            &p.local_llm_url,
            r.body(&p.local_llm_model, false),
            &Default::default(),
            false,
        )
    }
    fn cleanup(&self, r: &CleanupRequest<'_>) -> Result<String, VoiceError> {
        let p = &self.prefs;
        if p.local_llm_mode == LocalLlmMode::Off {
            return Ok(crate::cleanup::format(r.raw, r.style, r.screen));
        }
        // A model on this PC answers slower than a cloud one, and may still
        // have to load. Past this the local text is used.
        let (url, body) = (p.local_llm_url.clone(), r.payload(&p.local_llm_model));
        let screen = r.screen.clone();
        let clean = r.style == platform_win::preferences::CleanupStyle::Clean;
        http::within(r.patience() * 3, move || {
            http::local_chat(&url, body, &screen, clean).map(|reply| reply.text)
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn catalog_and_storage_are_bounded() {
        assert!(path_in(Path::new(r"D:\Sable"), "bin", "worker").is_none());
        assert!(path_in(Path::new(r"C:\Users\..\Sable"), "bin", "worker").is_none());
        assert!(path_in(Path::new(r"C:\Sable"), "bin", "../other").is_none());
        for model in Model::ALL {
            let entry = catalog(Asset::Model(*model));
            assert!(entry.bytes > 70_000_000 && entry.hash.len() == 64)
        }
        assert!(install_runtime(b"corrupt", &AtomicBool::new(false)).is_err());
        let hash = Digest::new().unwrap();
        assert_eq!(
            hash.finish().unwrap(),
            "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855"
        );
    }
    #[test]
    fn a_download_cut_short_is_cleared_by_the_next() {
        let dir = std::env::temp_dir().join(platform_win::agents::unique().unwrap());
        fs::create_dir(&dir).unwrap();
        let own = format!("a.bin.{}.tmp", std::process::id());
        for name in ["a.bin", "a.bin.1.tmp", &own, "b.bin.1.tmp", "a.bin.x.tmp"] {
            fs::write(dir.join(name), b"").unwrap()
        }
        clear_abandoned(&dir, "a.bin");
        assert!(!dir.join("a.bin.1.tmp").exists());
        for name in ["a.bin", &own, "b.bin.1.tmp", "a.bin.x.tmp"] {
            assert!(dir.join(name).exists(), "{name}")
        }
        fs::remove_dir_all(dir).unwrap();
    }
    #[test]
    fn worker_uses_stdin_and_one_prompt_argument() {
        let exe = Path::new(r"C:\bin\whisper-cli.exe");
        let line = args(exe, Path::new("base.bin"), "OpenRouter, useEffect");
        assert!(line.contains(&"--no-timestamps".into()) && line.contains(&"-otxt".into()));
        assert_eq!(line[line.len() - 2], "--prompt");
        assert_eq!(line.last().unwrap(), "OpenRouter, useEffect");
        // Parakeet ends with an error at an argument it does not know.
        let exe = Path::new(r"C:\bin").join(PARAKEET);
        let line = args(&exe, Path::new("p.bin"), "OpenRouter");
        assert_eq!(line, ["-m", "p.bin", "--no-prints", "-f", "-"]);
    }

    /// Goes through Sable's own code with the files in the folder named by
    /// `SABLE_SPEECH`: `archive.zip`, `take.wav` and the two models, all made
    /// or fetched for a test. Prints what was heard and how long it took.
    #[test]
    #[ignore]
    fn both_programs_of_the_archive_hear_a_take() {
        let dir = PathBuf::from(std::env::var_os("SABLE_SPEECH").expect("a folder"));
        let zip = fs::read(dir.join("archive.zip")).unwrap();
        assert_eq!(zip.len() as u64, catalog(Asset::Runtime).bytes);
        let _ = fs::create_dir(dir.join("bin"));
        let mut programs = 0;
        unpack(&zip, |name, program, bytes| {
            programs += usize::from(program);
            fs::write(dir.join("bin").join(name), bytes).map_err(|e| e.to_string())
        })
        .unwrap();
        assert_eq!(programs, 2);
        let wav = fs::read(dir.join("take.wav")).unwrap();
        let stop = AtomicBool::new(false);
        for (exe, model, hint) in [
            ("whisper-cli.exe", Model::BaseEn, "Discord, Obsidian"),
            (PARAKEET, Model::ParakeetV3, ""),
        ] {
            let exe = dir.join("bin").join(exe);
            let model = dir.join(catalog(Asset::Model(model)).name);
            for _ in 0..5 {
                let start = Instant::now();
                let text = whisper(&exe, &model, hint, &wav, &stop).unwrap();
                println!("{} ms: {text}", start.elapsed().as_millis());
                assert!(!text.is_empty());
            }
            // A stop ends the program with the take still in it.
            let late = std::thread::scope(|s| {
                let run = s.spawn(|| whisper(&exe, &model, "", &wav, &stop));
                std::thread::sleep(Duration::from_millis(100));
                stop.store(true, Ordering::Release);
                let start = Instant::now();
                assert!(run.join().unwrap().is_err());
                start.elapsed()
            });
            println!("a stop took {} ms", late.as_millis());
            assert!(late < Duration::from_millis(100));
            stop.store(false, Ordering::Release);
        }
    }

    #[test]
    fn the_archive_gives_both_programs_or_nothing_is_published() {
        // One stored file, no parakeet-cli.exe: an archive of another kind.
        let mut zip = Vec::new();
        let name = b"Release/readme.txt";
        zip.extend(b"PK\x01\x02");
        zip.resize(46, 0);
        zip[28] = name.len() as u8;
        zip.extend(name);
        let end = zip.len();
        zip.extend(b"PK\x05\x06");
        zip.resize(end + 22, 0);
        zip[end + 10] = 1;
        let refused = install_runtime(&zip, &AtomicBool::new(false));
        assert_eq!(refused.unwrap_err(), "Whisper CLI missing");
    }
}
