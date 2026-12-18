//! Run the real early-exit subcommand, isolated from the owner's data and configs.
use platform_win::agents::{seconds, unique, Status, Store};
use std::{
    fs,
    io::Write,
    path::Path,
    process::{Command, Stdio},
};

#[test]
fn hook_cli_is_local_and_atomic() {
    let target = Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .unwrap()
        .parent()
        .unwrap()
        .join("target");
    let root = target.join(unique().unwrap());
    fs::create_dir(&root).unwrap();
    let launch = |input: &str| {
        let mut child = Command::new(env!("CARGO_BIN_EXE_sable"))
            .args(["--agent-hook", "codex"])
            .env("LOCALAPPDATA", &root)
            .env("USERPROFILE", &root)
            .env("CODEX_HOME", root.join("test-codex"))
            .env_remove("SABLE_DISPATCH_ID")
            .env_remove("T3CODE_THREAD_ID")
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .unwrap();
        child
            .stdin
            .take()
            .unwrap()
            .write_all(input.as_bytes())
            .unwrap();
        child
    };
    let run = |input: &str| launch(input).wait_with_output().unwrap().status.success();
    let store = Store::at(root.join("Sable/agents")).unwrap();
    assert!(run(
        r#"{"session_id":"42","hook_event_name":"UserPromptSubmit","cwd":"C:/Project","prompt":"Fix tests"}"#
    ));
    assert_eq!(store.get("codex-42").unwrap().state, Status::Working);
    assert!(!run(r#"{"session_id":"../escape"}"#));
    assert!(run(r#"{"session_id":"42","hook_event_name":"Stop"}"#));
    assert_eq!(store.get("codex-42").unwrap().state, Status::Completed);
    assert_eq!(store.snapshot(seconds()).unwrap().len(), 1);
    assert!(store.snapshot(seconds() + 301).unwrap().is_empty());

    // This test has its own process, instruction queue and private monitor name.
    use windows::Win32::{System::Threading::GetCurrentThreadId, UI::WindowsAndMessaging::*};
    let thread = unsafe { GetCurrentThreadId() };
    let msg = WM_APP + 92;
    let take = || unsafe { PeekMessageW(&mut MSG::default(), None, msg, msg, PM_REMOVE).as_bool() };
    let _ = take();
    drop(store.watch(thread, msg).unwrap());
    // The default monitor reports attention and returns without deciding,
    // even while Sable is open.
    let observer = store.watch_with_approvals(thread, msg, false).unwrap();
    let mut notification = launch(
        r#"{"session_id":"42","hook_event_name":"PermissionRequest","tool_input":{"command":"cargo test"}}"#,
    );
    let start = std::time::Instant::now();
    while notification.try_wait().unwrap().is_none() {
        if start.elapsed().as_secs() > 4 {
            let _ = notification.kill();
            panic!("An observation blocked the provider");
        }
        std::thread::sleep(std::time::Duration::from_millis(5));
    }
    let result = notification.wait_with_output().unwrap();
    assert!(result.status.success() && result.stdout.is_empty());
    let row = store.get("codex-42").unwrap();
    assert!(row.state == Status::Waiting && row.request().is_none());
    drop(observer);
    while take() {}
    let before = platform_win::Stats::read().unwrap();
    for approve in [true, false] {
        let monitor = store.watch(thread, msg).unwrap();
        let mut hook = launch(
            r#"{"session_id":"42","hook_event_name":"PermissionRequest","tool_input":{"command":"cargo test"}}"#,
        );
        let start = std::time::Instant::now();
        let row = loop {
            if take() {
                let s = store.get("codex-42").unwrap();
                if s.request().is_some() {
                    break s;
                }
            }
            if start.elapsed().as_secs() > 4 {
                let _ = hook.kill();
                panic!("The CLI posted no permission request")
            }
            std::thread::sleep(std::time::Duration::from_millis(5));
        };
        store.decide(&row, approve).unwrap();
        let start = std::time::Instant::now();
        while hook.try_wait().unwrap().is_none() {
            if start.elapsed().as_secs() > 4 {
                let _ = hook.kill();
                panic!("A decision did not wake the hook")
            }
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
        let result = hook.wait_with_output().unwrap();
        assert!(result.status.success());
        let reply: serde_json::Value = serde_json::from_slice(&result.stdout).unwrap();
        assert_eq!(
            reply["hookSpecificOutput"]["decision"]["behavior"],
            if approve { "allow" } else { "deny" }
        );
        assert_eq!(
            store.get("codex-42").unwrap().state,
            if approve {
                Status::Working
            } else {
                Status::Error
            }
        );
        drop(monitor);
        while take() {}
    }
    for _ in 0..32 {
        drop(store.watch(thread, msg).unwrap())
    }
    let after = platform_win::Stats::read().unwrap();
    assert!(
        after.gdi <= before.gdi && after.user <= before.user && after.handles <= before.handles,
        "{before:?} -> {after:?}"
    );
    assert!(!root.join("test-codex").exists());
    assert_eq!(
        fs::read_dir(root.join("Sable/agents/sessions"))
            .unwrap()
            .count(),
        1
    );
    assert_eq!(
        root.canonicalize().unwrap().parent(),
        Some(target.canonicalize().unwrap().as_path())
    );
    fs::remove_dir_all(root).unwrap();
}

#[test]
fn registration_and_removal_use_only_the_selected_profile() {
    use platform_win::{agents::hooks, preferences::AgentHarness};
    // Run configuration with independent process-wide environment variables.
    let marker = "SABLE_REGISTRATION_TEST";
    if let Some(dir) = std::env::var_os(marker) {
        let root = Path::new(&dir);
        assert_eq!(root.parent(), Some(std::env::temp_dir().as_path()));
        for &h in AgentHarness::ALL {
            let path = hooks::target(h).unwrap();
            assert!(path.starts_with(root));
            let path = hooks::configure(h, true).unwrap();
            let first = fs::read(&path).unwrap();
            hooks::configure(h, true).unwrap();
            assert_eq!(first, fs::read(&path).unwrap());
            assert!(hooks::verified().contains(&h));
            if h == AgentHarness::Codex {
                fs::write(&path, b"{}").unwrap();
                assert!(!hooks::verified().contains(&h));
                assert_eq!(fs::read(&path).unwrap(), b"{}");
                hooks::configure(h, true).unwrap();
                assert!(hooks::verified().contains(&h));
            }
            hooks::configure(h, false).unwrap();
            assert!(!hooks::installed().contains(&h));
            if path.exists() {
                assert!(!fs::read_to_string(path).unwrap().contains("--agent-hook"));
            }
        }
        return;
    }
    let root = std::env::temp_dir().join(unique().unwrap());
    assert!(platform_win::files::allowed(&root));
    fs::create_dir(&root).unwrap();
    let status = Command::new(std::env::current_exe().unwrap())
        .args([
            "--exact",
            "registration_and_removal_use_only_the_selected_profile",
        ])
        .env(marker, &root)
        .env("USERPROFILE", &root)
        .env("LOCALAPPDATA", &root)
        .env("CODEX_HOME", root.join("codex"))
        .env("CLAUDE_CONFIG_DIR", root.join("claude"))
        .env("XDG_CONFIG_HOME", root.join("config"))
        .status()
        .unwrap();
    assert!(status.success());
    assert_eq!(
        root.canonicalize().unwrap().parent(),
        Some(std::env::temp_dir().canonicalize().unwrap().as_path())
    );
    fs::remove_dir_all(root).unwrap();
}

#[test]
fn portable_hook_follows_the_binary_instead_of_the_working_directory() {
    let parent = std::env::temp_dir();
    let root = parent.join(unique().unwrap());
    assert!(platform_win::files::allowed(&root));
    fs::create_dir(&root).unwrap();
    let folder = root.join("Sable Portable");
    fs::create_dir(&folder).unwrap();
    let exe = folder.join("sable.exe");
    fs::copy(env!("CARGO_BIN_EXE_sable"), &exe).unwrap();
    fs::write(folder.join("sable.portable"), b"").unwrap();
    let mut hook = Command::new(exe)
        .args(["--agent-hook", "codex"])
        .current_dir(&root)
        .env("LOCALAPPDATA", root.join("standard"))
        .env("USERPROFILE", &root)
        .env("CODEX_HOME", root.join("test-codex"))
        .env_remove("SABLE_DISPATCH_ID")
        .stdin(Stdio::piped())
        .spawn()
        .unwrap();
    hook.stdin
        .take()
        .unwrap()
        .write_all(br#"{"session_id":"88","hook_event_name":"Stop"}"#)
        .unwrap();
    assert!(hook.wait().unwrap().success());
    assert!(!root.join("standard/Sable").exists());
    assert!(!root.join("Data").exists());
    let store = Store::at(folder.join("Data/agents")).unwrap();
    assert_eq!(store.get("codex-88").unwrap().state, Status::Completed);
    assert_eq!(
        root.canonicalize().unwrap().parent(),
        Some(parent.canonicalize().unwrap().as_path())
    );
    fs::remove_dir_all(root).unwrap();
}

#[test]
fn executable_uses_windows_gui_subsystem() {
    let bytes = fs::read(env!("CARGO_BIN_EXE_sable")).unwrap();
    assert_eq!(&bytes[0..2], b"MZ");
    let pe_offset = u32::from_le_bytes(bytes[0x3C..0x40].try_into().unwrap()) as usize;
    assert_eq!(&bytes[pe_offset..pe_offset + 4], b"PE\0\0");
    // Optional Header starts 24 bytes after PE signature; Subsystem is at +68.
    let subsystem_offset = pe_offset + 24 + 68;
    let subsystem = u16::from_le_bytes(
        bytes[subsystem_offset..subsystem_offset + 2]
            .try_into()
            .unwrap(),
    );
    const IMAGE_SUBSYSTEM_WINDOWS_GUI: u16 = 2;
    assert_eq!(
        subsystem, IMAGE_SUBSYSTEM_WINDOWS_GUI,
        "sable.exe must use the Windows GUI subsystem so launching it never opens a command prompt"
    );
}
