//! A named pipe for this user, on this PC, between copies of this program.
//!
//! Whoever waits at one says until when: the other end may hang.
use std::{
    io,
    os::windows::{
        ffi::{OsStrExt, OsStringExt},
        io::{AsRawHandle, FromRawHandle, OwnedHandle},
    },
    path::{Path, PathBuf},
    sync::Arc,
    time::Instant,
};
use windows::{
    core::{Error, HSTRING, PWSTR},
    Win32::{
        Foundation::*,
        Security::{Authorization::*, *},
        Storage::FileSystem::*,
        System::{Pipes::*, RemoteDesktop::ProcessIdToSessionId, Threading::*, IO::*},
    },
};

fn io(e: Error) -> io::Error {
    let code = e.code().0 as u32;
    io::Error::from_raw_os_error(if code & 0xffff_0000 == 0x8007_0000 {
        code & 0xffff
    } else {
        code
    } as i32)
}
fn owned(h: HANDLE) -> OwnedHandle {
    unsafe { OwnedHandle::from_raw_handle(h.0) }
}
fn raw(h: &OwnedHandle) -> HANDLE {
    HANDLE(h.as_raw_handle())
}
/// Set once, and then for good.
struct Event(OwnedHandle);
impl Event {
    fn new() -> io::Result<Self> {
        unsafe { CreateEventW(None, true, false, None) }
            .map(|h| Self(owned(h)))
            .map_err(io)
    }
}

/// This user's SID as text, and whether this process has an administrator's
/// rights that its user normally does not.
fn user() -> io::Result<(String, bool)> {
    unsafe {
        let mut token = HANDLE::default();
        OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &mut token).map_err(io)?;
        let token = owned(token);
        let mut block = [0u64; 32];
        let to = Some(block.as_mut_ptr().cast());
        let mut size = 0;
        GetTokenInformation(raw(&token), TokenUser, to, 256, &mut size).map_err(io)?;
        let mut text = PWSTR::null();
        let user = &*block.as_ptr().cast::<TOKEN_USER>();
        ConvertSidToStringSidW(user.User.Sid, &mut text).map_err(io)?;
        let sid = text.to_string().unwrap_or_default();
        LocalFree(Some(HLOCAL(text.0.cast())));
        let mut kind = TOKEN_ELEVATION_TYPE::default();
        let to = Some((&raw mut kind).cast());
        GetTokenInformation(raw(&token), TokenElevationType, to, 4, &mut size).map_err(io)?;
        Ok((sid, kind == TokenElevationTypeFull))
    }
}
/// This user as Windows writes them in the name of a folder: `S-1-5-21-…`.
pub fn user_id() -> Option<String> {
    user().ok().map(|u| u.0).filter(|id| !id.is_empty())
}
/// This was started "as administrator", by a user who normally is not one.
pub fn elevated() -> bool {
    user().is_ok_and(|u| u.1)
}
/// A path as Windows compares them.
fn key(path: &Path) -> Vec<u16> {
    let lower = |u| char::from_u32(u).and_then(|c| c.to_lowercase().next());
    let wide = path.as_os_str().encode_wide().map(u32::from);
    wide.map(|u| lower(u).map_or(u, u32::from) as u16).collect()
}
/// The name of a pipe that does one thing for one folder, such as the one a
/// program lies in: a portable copy has its own. Each session has its own as
/// well, for a window opens where it was asked for.
pub fn name(what: &str, folder: &Path) -> String {
    let sid = user().map(|u| u.0).unwrap_or_default();
    let mut session = 0;
    unsafe {
        let _ = ProcessIdToSessionId(GetCurrentProcessId(), &mut session);
    }
    let step = |h: u64, u: u16| (h ^ u64::from(u)).wrapping_mul(0x100_0000_01b3);
    let place = key(folder).into_iter().fold(0xcbf2_9ce4_8422_2325, step);
    format!(r"\\.\pipe\sable-{what}-{sid}-{session}-{place:016x}")
}

/// The program behind a process.
fn program(process: u32) -> Option<PathBuf> {
    unsafe {
        let process = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, process).ok()?;
        let process = owned(process);
        let mut path = vec![0u16; 32768];
        let mut len = path.len() as u32;
        let to = PWSTR(path.as_mut_ptr());
        QueryFullProcessImageNameW(raw(&process), PROCESS_NAME_WIN32, to, &mut len).ok()?;
        path.truncate(len as usize);
        Some(std::ffi::OsString::from_wide(&path).into())
    }
}
/// `sable.exe`, or the one that the updater has just moved aside.
fn is_sable(program: &Path) -> bool {
    let name = program.file_name().unwrap_or_default().to_string_lossy();
    let name = name.to_lowercase();
    name == "sable.exe" || name.starts_with("sable.previous-") && name.ends_with(".exe")
}
/// The other end is this very program, or a Sable from the same folder.
fn ours(process: u32) -> bool {
    let (Some(other), Some(own)) = (program(process), program(std::process::id())) else {
        return false;
    };
    let beside = other.parent().map(key) == own.parent().map(key);
    key(&other) == key(&own) || beside && is_sable(&other) && is_sable(&own)
}
/// Milliseconds until then, never so many that they mean "for ever".
fn left(by: Instant) -> u32 {
    let left = by.saturating_duration_since(Instant::now()).as_millis();
    left.min(u128::from(INFINITE - 1)) as u32
}

/// One end of a connection.
pub struct Pipe {
    handle: OwnedHandle,
    /// The process at the other end.
    pub other: u32,
}
impl Pipe {
    /// To a running copy. `NotFound` when there is none, and
    /// `PermissionDenied` when somebody else has taken the name.
    pub fn connect(name: &str, by: Instant) -> io::Result<Self> {
        let wide = HSTRING::from(name);
        // The other end may know who this is, and not act as them.
        let flags = FILE_FLAG_OVERLAPPED | SECURITY_SQOS_PRESENT | SECURITY_IDENTIFICATION;
        let access = GENERIC_READ.0 | GENERIC_WRITE.0;
        let handle = loop {
            let open = unsafe {
                CreateFileW(
                    &wide,
                    access,
                    FILE_SHARE_NONE,
                    None,
                    OPEN_EXISTING,
                    flags,
                    None,
                )
            };
            match open {
                Ok(handle) => break owned(handle),
                // Between two connections, or many come at once.
                Err(e) if e.code() == ERROR_PIPE_BUSY.to_hresult() && left(by) > 0 => unsafe {
                    let _ = WaitNamedPipeW(&wide, left(by).max(1));
                },
                Err(e) => return Err(io(e)),
            }
        };
        let mut other = 0;
        unsafe { GetNamedPipeServerProcessId(raw(&handle), &mut other) }.map_err(io)?;
        if !ours(other) {
            return Err(io::ErrorKind::PermissionDenied.into());
        }
        Ok(Self { handle, other })
    }
    /// One read or write. Blocks until some of it is done, and no longer than
    /// it may.
    fn step(
        &self,
        by: Instant,
        start: impl FnOnce(*mut OVERLAPPED) -> windows::core::Result<()>,
    ) -> io::Result<usize> {
        let done = Event::new()?;
        let mut state = OVERLAPPED {
            hEvent: raw(&done.0),
            ..Default::default()
        };
        let mut n = 0;
        unsafe {
            match start(&mut state) {
                Err(e) if e.code() == ERROR_IO_PENDING.to_hresult() => {
                    if WaitForSingleObject(raw(&done.0), left(by)) != WAIT_OBJECT_0 {
                        // Windows still writes to `state` until it says so.
                        let _ = CancelIoEx(raw(&self.handle), Some(&state));
                        let came = GetOverlappedResult(raw(&self.handle), &state, &mut n, true);
                        // Some may have come in the last moment, and would
                        // be missed by whoever reads on.
                        if came.is_ok() && n > 0 {
                            return Ok(n as usize);
                        }
                        return Err(io::ErrorKind::TimedOut.into());
                    }
                }
                r => r.map_err(io)?,
            }
            GetOverlappedResult(raw(&self.handle), &state, &mut n, true).map_err(io)?;
        }
        if n == 0 {
            return Err(io::ErrorKind::BrokenPipe.into());
        }
        Ok(n as usize)
    }
    /// Blocks until all of it has come.
    pub fn read(&self, mut into: &mut [u8], by: Instant) -> io::Result<()> {
        while !into.is_empty() {
            let n = self.step(by, |s| unsafe {
                ReadFile(raw(&self.handle), Some(into), None, Some(s))
            })?;
            into = &mut into[n..]
        }
        Ok(())
    }
    /// Blocks until all of it is in the pipe.
    pub fn write(&self, mut from: &[u8], by: Instant) -> io::Result<()> {
        while !from.is_empty() {
            let n = self.step(by, |s| unsafe {
                WriteFile(raw(&self.handle), Some(from), None, Some(s))
            })?;
            from = &from[n..]
        }
        Ok(())
    }
    /// Blocks until the other end has read everything, or has gone. What is
    /// still in the pipe when this end closes is lost.
    pub fn finish(&self, by: Instant) {
        let _ = self.read(&mut [0], by);
    }
}

/// What came first.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum First {
    End,
    /// The one of this number.
    Other(usize),
    /// The time was over.
    Nobody,
    /// Windows cannot wait for these.
    Failed,
}
/// Ends the wait for the next connection, from any thread and for good.
#[derive(Clone)]
pub struct End(Arc<Event>);
impl End {
    pub fn new() -> io::Result<Self> {
        Ok(Self(Arc::new(Event::new()?)))
    }
    pub fn end(&self) {
        unsafe {
            let _ = SetEvent(raw(&self.0 .0));
        }
    }
    /// Sleep for so many milliseconds. True as soon as this is the end.
    pub fn comes_within(&self, milliseconds: u32) -> bool {
        unsafe { WaitForSingleObject(raw(&self.0 .0), milliseconds) == WAIT_OBJECT_0 }
    }
    /// Sleep until one of these is set, for so many milliseconds.
    pub fn or_one_of(&self, others: &[HANDLE], milliseconds: u32) -> First {
        let mut all = vec![raw(&self.0 .0)];
        all.extend(others);
        let first = unsafe { WaitForMultipleObjects(&all, false, milliseconds) };
        match first.0.checked_sub(WAIT_OBJECT_0.0).map(|i| i as usize) {
            _ if first == WAIT_TIMEOUT => First::Nobody,
            Some(i) if (1..all.len()).contains(&i) => First::Other(i - 1),
            Some(0) => First::End,
            _ => First::Failed,
        }
    }
    /// Sleep until a process has ended. True when this end was first.
    pub fn comes_before(&self, process: &crate::Process) -> bool {
        let both = [raw(&self.0 .0), process.0];
        unsafe { WaitForMultipleObjects(&both, false, INFINITE) == WAIT_OBJECT_0 }
    }
}
/// The end that is asked.
pub struct Server {
    name: HSTRING,
    /// The next connection. There is always one, so that nobody can take the
    /// name between two of them.
    next: Pipe,
    ended: End,
}
impl Server {
    /// Fails when anybody has this name already.
    pub fn new(name: &str, ended: End) -> io::Result<Self> {
        let name = HSTRING::from(name);
        Ok(Self {
            next: Self::one(&name, true)?,
            name,
            ended,
        })
    }
    fn one(name: &HSTRING, first: bool) -> io::Result<Pipe> {
        // Nobody but this user, not even an administrator, and no other PC.
        let rights = HSTRING::from(format!("D:P(A;;GA;;;{})", user()?.0));
        let mut rule = PSECURITY_DESCRIPTOR::default();
        unsafe {
            let revision = SDDL_REVISION_1;
            ConvertStringSecurityDescriptorToSecurityDescriptorW(
                &rights, revision, &mut rule, None,
            )
            .map_err(io)?;
            let with = SECURITY_ATTRIBUTES {
                nLength: size_of::<SECURITY_ATTRIBUTES>() as u32,
                lpSecurityDescriptor: rule.0,
                bInheritHandle: false.into(),
            };
            let first = if first {
                FILE_FLAG_FIRST_PIPE_INSTANCE
            } else {
                FILE_FLAGS_AND_ATTRIBUTES(0)
            };
            let handle = CreateNamedPipeW(
                name,
                PIPE_ACCESS_DUPLEX | FILE_FLAG_OVERLAPPED | first,
                PIPE_TYPE_BYTE | PIPE_READMODE_BYTE | PIPE_WAIT | PIPE_REJECT_REMOTE_CLIENTS,
                PIPE_UNLIMITED_INSTANCES,
                1 << 12,
                1 << 12,
                0,
                Some(&with),
            );
            let failed = Error::from_thread();
            LocalFree(Some(HLOCAL(rule.0)));
            if handle.is_invalid() {
                return Err(io(failed));
            }
            Ok(Pipe {
                handle: owned(handle),
                other: 0,
            })
        }
    }
    /// The next one who connects, and nothing when it is not one of ours.
    /// Blocks until somebody does. `Interrupted` once this is to end.
    pub fn accept(&mut self) -> io::Result<Option<Pipe>> {
        let done = Event::new()?;
        let mut state = OVERLAPPED {
            hEvent: raw(&done.0),
            ..Default::default()
        };
        let pipe = raw(&self.next.handle);
        let came = unsafe {
            match ConnectNamedPipe(pipe, Some(&mut state)) {
                Ok(()) => true,
                Err(e) if e.code() == ERROR_PIPE_CONNECTED.to_hresult() => true,
                Err(e) if e.code() == ERROR_IO_PENDING.to_hresult() => {
                    let both = [raw(&self.ended.0 .0), raw(&done.0)];
                    let first = WaitForMultipleObjects(&both, false, INFINITE);
                    if first == WAIT_OBJECT_0 {
                        let _ = CancelIoEx(pipe, Some(&state));
                    }
                    let came = GetOverlappedResult(pipe, &state, &mut 0, true).is_ok();
                    if first == WAIT_OBJECT_0 {
                        return Err(io::ErrorKind::Interrupted.into());
                    }
                    came
                }
                // It came and went again.
                Err(e) if e.code() == ERROR_NO_DATA.to_hresult() => false,
                Err(e) => return Err(io(e)),
            }
        };
        if !came {
            unsafe { DisconnectNamedPipe(pipe) }.map_err(io)?;
            return Ok(None);
        }
        let mut pipe = std::mem::replace(&mut self.next, Self::one(&self.name, false)?);
        let to = &mut pipe.other;
        let known = unsafe { GetNamedPipeClientProcessId(raw(&pipe.handle), to) }.is_ok();
        Ok((known && ours(pipe.other)).then_some(pipe))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    fn fresh() -> String {
        let id = crate::agents::unique().unwrap();
        name("test", &std::env::temp_dir().join(id))
    }
    fn soon() -> Instant {
        Instant::now() + Duration::from_secs(5)
    }
    fn server(name: &str) -> io::Result<Server> {
        Server::new(name, End::new().unwrap())
    }
    /// A wait that fails is not the end that somebody has asked for.
    #[test]
    fn what_cannot_be_waited_for_is_no_end() {
        let end = End::new().unwrap();
        let none = HANDLE(0x7fff_fff0 as _);
        assert_eq!(end.or_one_of(&[none], 0), First::Failed);
        assert_eq!(end.or_one_of(&[], 0), First::Nobody);
        end.end();
        assert_eq!(end.or_one_of(&[], 0), First::End);
    }
    #[test]
    fn one_asks_and_the_other_answers() {
        let name = fresh();
        let nobody = Pipe::connect(&name, soon()).err().unwrap();
        assert_eq!(nobody.kind(), io::ErrorKind::NotFound);
        let mut first = server(&name).unwrap();
        assert!(server(&name).is_err(), "the name can be taken once");
        // More than the pipe itself holds.
        let long = vec![7u8; 1 << 20];
        std::thread::scope(|threads| {
            for _ in 0..3 {
                threads.spawn(|| {
                    let pipe = Pipe::connect(&name, soon()).unwrap();
                    assert_eq!(pipe.other, std::process::id());
                    pipe.write(&long, soon()).unwrap();
                    let mut told = [0; 2];
                    pipe.read(&mut told, soon()).unwrap();
                    assert_eq!(told, [1, 2]);
                });
            }
            for _ in 0..3 {
                let pipe = first.accept().unwrap().unwrap();
                let mut got = vec![0; long.len()];
                pipe.read(&mut got, soon()).unwrap();
                assert!(got == long);
                pipe.write(&[1, 2], soon()).unwrap();
                pipe.finish(soon());
            }
        });
    }
    #[test]
    fn nobody_waits_longer_than_they_said() {
        let name = fresh();
        let mut server = server(&name).unwrap();
        let client = Pipe::connect(&name, soon()).unwrap();
        let one = server.accept().unwrap().unwrap();
        let from = Instant::now();
        let by = from + Duration::from_millis(60);
        let late = client.read(&mut [0; 4], by).unwrap_err();
        assert_eq!(late.kind(), io::ErrorKind::TimedOut);
        // Nobody reads this, and it is more than the pipe holds.
        let full = client.write(&vec![0; 1 << 20], Instant::now()).unwrap_err();
        assert_eq!(full.kind(), io::ErrorKind::TimedOut);
        assert!(from.elapsed() < Duration::from_secs(2));
        // One that has gone is told at once.
        drop(one);
        let from = Instant::now();
        assert!(client.read(&mut [0; 4], soon()).is_err());
        assert!(from.elapsed() < Duration::from_secs(2));
    }
    #[test]
    fn a_wait_for_the_next_one_can_be_ended() {
        let name = fresh();
        let end = End::new().unwrap();
        let mut first = Server::new(&name, end.clone()).unwrap();
        assert!(!end.comes_within(1));
        std::thread::scope(|threads| {
            let waits = threads.spawn(|| first.accept().err().unwrap().kind());
            std::thread::sleep(Duration::from_millis(30));
            end.end();
            assert_eq!(waits.join().unwrap(), io::ErrorKind::Interrupted);
        });
        assert!(end.comes_within(1000));
        // The name is free again once the server is gone.
        drop(first);
        assert!(server(&name).is_ok());
    }
    #[test]
    fn only_a_sable_from_this_folder_is_believed() {
        let is = |name: &str| is_sable(Path::new(name));
        assert!(is(r"C:\a\sable.exe") && is(r"C:\a\Sable.EXE"));
        assert!(is(r"C:\a\sable.previous-0.8.0-123.exe"));
        assert!(!is(r"C:\a\sable2.exe") && !is(r"C:\a\sable.previous-notes.txt"));
        assert!(ours(std::process::id()));
        // Whoever started this test is another program.
        let mut child = std::process::Command::new("cmd")
            .args(["/c", "pause"])
            .stdin(std::process::Stdio::piped())
            .stdout(std::process::Stdio::null())
            .spawn()
            .unwrap();
        assert!(!ours(child.id()));
        child.kill().unwrap();
        child.wait().unwrap();
    }
    #[test]
    fn each_folder_has_a_name_of_its_own() {
        let at = |folder: &str| name("test", Path::new(folder));
        assert_eq!(at(r"C:\Tools\Sable"), at(r"c:\tools\SABLE"));
        assert_ne!(at(r"C:\Tools\Sable"), at(r"C:\Tools\Sable 2"));
        assert_ne!(at(r"C:\Tools"), name("other", Path::new(r"C:\Tools")));
    }
    /// Only this user is let in: the list has one entry.
    #[test]
    fn the_rights_name_one_user() {
        let server = server(&fresh()).unwrap();
        let mut rule = PSECURITY_DESCRIPTOR::default();
        let mut list = std::ptr::null_mut();
        unsafe {
            let told = GetSecurityInfo(
                raw(&server.next.handle),
                SE_KERNEL_OBJECT,
                DACL_SECURITY_INFORMATION,
                None,
                None,
                Some(&mut list),
                None,
                Some(&mut rule),
            );
            assert_eq!(told, ERROR_SUCCESS);
            assert_eq!((*list).AceCount, 1);
            LocalFree(Some(HLOCAL(rule.0)));
        }
        assert!(!elevated(), "tests run without an administrator's rights");
    }
}
