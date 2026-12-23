//! A named pipe for this user, on this PC, between copies of this program.
//!
//! Reading and writing happen at once on two threads, which Windows allows
//! only when both are asked for as overlapped. `close` ends them all.
use crate::names::*;
use std::{
    io,
    os::windows::io::{AsRawHandle, FromRawHandle, OwnedHandle},
    path::{Path, PathBuf},
};
use windows::{
    core::{Error, HSTRING, PWSTR},
    Win32::{
        Foundation::*,
        Security::{Authorization::*, *},
        Storage::FileSystem::*,
        System::{Pipes::*, Threading::*, IO::*},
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
    fn set(&self) {
        unsafe {
            let _ = SetEvent(raw(&self.0));
        }
    }
    fn is_set(&self) -> bool {
        unsafe { WaitForSingleObject(raw(&self.0), 0) == WAIT_OBJECT_0 }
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
        let mut size = 0;
        GetTokenInformation(
            raw(&token),
            TokenUser,
            Some(block.as_mut_ptr().cast()),
            256,
            &mut size,
        )
        .map_err(io)?;
        let mut text = PWSTR::null();
        ConvertSidToStringSidW((*block.as_ptr().cast::<TOKEN_USER>()).User.Sid, &mut text)
            .map_err(io)?;
        let sid = text.to_string().unwrap_or_default();
        LocalFree(Some(HLOCAL(text.0.cast())));
        let mut kind = TOKEN_ELEVATION_TYPE::default();
        GetTokenInformation(
            raw(&token),
            TokenElevationType,
            Some((&raw mut kind).cast()),
            4,
            &mut size,
        )
        .map_err(io)?;
        Ok((sid, kind == TokenElevationTypeFull))
    }
}
/// This was started "as administrator", by a user who normally is not one.
pub fn elevated() -> bool {
    user().is_ok_and(|u| u.1)
}
/// One name for each user and each folder of data: a portable copy has a
/// worker and a journal of its own.
pub fn name(home: &Path) -> String {
    let sid = user().map(|u| u.0).unwrap_or_default();
    let place = verbatim(home)
        .map(|p| fold(&wide(p.as_os_str())))
        .unwrap_or_default();
    let step = |h: u64, u: &u16| (h ^ u64::from(*u)).wrapping_mul(0x100_0000_01b3);
    format!(
        r"\\.\pipe\sable-files-{sid}-{:016x}",
        place.iter().fold(0xcbf2_9ce4_8422_2325, step)
    )
}

/// The program behind a process.
fn program(process: u32) -> Option<PathBuf> {
    unsafe {
        let process = owned(OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, process).ok()?);
        let (mut path, mut len) = ([0u16; 1024], 1024);
        QueryFullProcessImageNameW(
            raw(&process),
            PROCESS_NAME_WIN32,
            PWSTR(path.as_mut_ptr()),
            &mut len,
        )
        .ok()?;
        Some(PathBuf::from(String::from_utf16_lossy(
            &path[..len as usize],
        )))
    }
}
/// `sable.exe`, or the one that the updater has just moved aside.
fn is_sable(file: &str) -> bool {
    let file = file.to_lowercase();
    file == "sable.exe" || (file.starts_with("sable.previous-") && file.ends_with(".exe"))
}
/// The other end is this very program, or a Sable from the same folder.
fn ours(process: u32) -> bool {
    let (Some(other), Some(own)) = (program(process), program(std::process::id())) else {
        return false;
    };
    let key = |p: &Path| fold(&wide(p.as_os_str()));
    let beside = other.parent().map(key) == own.parent().map(key);
    let names = [&other, &own].map(|p| {
        p.file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_default()
    });
    key(&other) == key(&own) || (beside && names.iter().all(|n| is_sable(n)))
}

/// One end of a connection.
pub struct Pipe {
    handle: OwnedHandle,
    closed: Event,
}
impl Pipe {
    /// To a worker, if there is one. `NotFound` when there is none, and
    /// `PermissionDenied` when somebody else has taken the name.
    pub fn connect(name: &str) -> io::Result<Self> {
        let flags = FILE_FLAG_OVERLAPPED | SECURITY_SQOS_PRESENT | SECURITY_IDENTIFICATION;
        let access = GENERIC_READ.0 | GENERIC_WRITE.0;
        let handle = unsafe {
            CreateFileW(
                &HSTRING::from(name),
                access,
                FILE_SHARE_NONE,
                None,
                OPEN_EXISTING,
                flags,
                None,
            )
        };
        let handle = owned(handle.map_err(io)?);
        let mut process = 0;
        unsafe { GetNamedPipeServerProcessId(raw(&handle), &mut process) }.map_err(io)?;
        if !ours(process) {
            return Err(io::ErrorKind::PermissionDenied.into());
        }
        Ok(Self {
            handle,
            closed: Event::new()?,
        })
    }
    /// End every read and write, now and from now on.
    pub fn close(&self) {
        self.closed.set()
    }
    /// One read or write. Blocks until some of it is done.
    fn step(
        &self,
        start: impl FnOnce(*mut OVERLAPPED) -> windows::core::Result<()>,
    ) -> io::Result<usize> {
        let done = Event::new()?;
        let mut state = OVERLAPPED {
            hEvent: raw(&done.0),
            ..Default::default()
        };
        let gone = || io::Error::from(io::ErrorKind::BrokenPipe);
        if self.closed.is_set() {
            return Err(gone());
        }
        unsafe {
            match start(&mut state) {
                Err(e) if e.code() == ERROR_IO_PENDING.to_hresult() => {
                    if WaitForMultipleObjects(&[raw(&done.0), raw(&self.closed.0)], false, INFINITE)
                        != WAIT_OBJECT_0
                    {
                        // Windows still writes to `state` until it says so.
                        let _ = CancelIoEx(raw(&self.handle), Some(&state));
                        let _ = GetOverlappedResult(raw(&self.handle), &state, &mut 0, true);
                        return Err(gone());
                    }
                }
                r => r.map_err(io)?,
            }
            let mut n = 0;
            GetOverlappedResult(raw(&self.handle), &state, &mut n, true).map_err(io)?;
            if n == 0 {
                return Err(gone());
            }
            Ok(n as usize)
        }
    }
    /// Blocks until all of it has come.
    pub fn read(&self, mut into: &mut [u8]) -> io::Result<()> {
        while !into.is_empty() {
            let n =
                self.step(|s| unsafe { ReadFile(raw(&self.handle), Some(into), None, Some(s)) })?;
            into = &mut into[n..]
        }
        Ok(())
    }
    /// Blocks until all of it is in the pipe.
    pub fn write(&self, mut from: &[u8]) -> io::Result<()> {
        while !from.is_empty() {
            let n =
                self.step(|s| unsafe { WriteFile(raw(&self.handle), Some(from), None, Some(s)) })?;
            from = &from[n..]
        }
        Ok(())
    }
}

/// The worker's end.
pub struct Server {
    name: HSTRING,
    /// The next connection. There is always one, so that nobody can take the
    /// name between two of them.
    next: Pipe,
}
impl Server {
    /// Fails when anybody has this name already.
    pub fn new(name: &str) -> io::Result<Self> {
        let name = HSTRING::from(name);
        Ok(Self {
            next: Self::one(&name, true)?,
            name,
        })
    }
    fn one(name: &HSTRING, first: bool) -> io::Result<Pipe> {
        // Nobody but this user, not even an administrator, and no other PC.
        let rights = HSTRING::from(format!("D:P(A;;GA;;;{})", user()?.0));
        let mut rule = PSECURITY_DESCRIPTOR::default();
        unsafe {
            ConvertStringSecurityDescriptorToSecurityDescriptorW(
                &rights,
                SDDL_REVISION_1,
                &mut rule,
                None,
            )
            .map_err(io)?;
            let with = SECURITY_ATTRIBUTES {
                nLength: size_of::<SECURITY_ATTRIBUTES>() as u32,
                lpSecurityDescriptor: rule.0,
                bInheritHandle: false.into(),
            };
            let open = PIPE_ACCESS_DUPLEX
                | FILE_FLAG_OVERLAPPED
                | if first {
                    FILE_FLAG_FIRST_PIPE_INSTANCE
                } else {
                    FILE_FLAGS_AND_ATTRIBUTES(0)
                };
            let mode = PIPE_TYPE_BYTE | PIPE_READMODE_BYTE | PIPE_WAIT | PIPE_REJECT_REMOTE_CLIENTS;
            let handle = CreateNamedPipeW(
                name,
                open,
                mode,
                PIPE_UNLIMITED_INSTANCES,
                1 << 16,
                1 << 16,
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
                closed: Event::new()?,
            })
        }
    }
    /// The next one who connects, and nothing when it is not one of ours.
    /// Blocks until somebody does, or for so many milliseconds.
    pub fn accept(&mut self, ms: u32) -> io::Result<Option<Pipe>> {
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
                    if WaitForSingleObject(raw(&done.0), ms) != WAIT_OBJECT_0 {
                        let _ = CancelIoEx(pipe, Some(&state));
                    }
                    // It may have come at the last moment.
                    GetOverlappedResult(pipe, &state, &mut 0, true).is_ok()
                }
                // It came and went again.
                Err(e) if e.code() == ERROR_NO_DATA.to_hresult() => {
                    let _ = DisconnectNamedPipe(pipe);
                    return Ok(None);
                }
                Err(e) => return Err(io(e)),
            }
        };
        if !came {
            return Err(io::ErrorKind::TimedOut.into());
        }
        let pipe = std::mem::replace(&mut self.next, Self::one(&self.name, false)?);
        let mut process = 0;
        let known = unsafe { GetNamedPipeClientProcessId(raw(&pipe.handle), &mut process) }.is_ok();
        Ok((known && ours(process)).then_some(pipe))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Arc;

    fn fresh() -> String {
        name(&std::env::temp_dir().join(format!(
            "sable-fileops-pipe-{:x}",
            windows::core::GUID::new().unwrap().to_u128()
        )))
    }
    #[test]
    fn both_ways_at_once_and_ended_by_close() {
        let name = fresh();
        assert_eq!(
            Pipe::connect(&name).err().unwrap().kind(),
            io::ErrorKind::NotFound
        );
        let mut server = Server::new(&name).unwrap();
        assert!(Server::new(&name).is_err(), "the name can be taken once");
        let client = Arc::new(Pipe::connect(&name).unwrap());
        let one = Arc::new(server.accept(1000).unwrap().unwrap());
        let big = vec![7u8; 3 << 20];
        std::thread::scope(|s| {
            for (a, b) in [(&client, &one), (&one, &client)] {
                s.spawn(|| a.write(&big).unwrap());
                s.spawn(|| {
                    let mut got = vec![0; big.len()];
                    b.read(&mut got).unwrap();
                    assert!(got == big);
                });
            }
        });
        // A read that waits ends when its own side closes, or the other goes.
        std::thread::scope(|s| {
            let waits = s.spawn(|| one.read(&mut [0; 4]));
            std::thread::sleep(std::time::Duration::from_millis(20));
            one.close();
            assert!(waits.join().unwrap().is_err());
        });
        drop(one);
        assert!(client.read(&mut [0; 4]).is_err());
        assert_eq!(
            server.accept(10).err().unwrap().kind(),
            io::ErrorKind::TimedOut
        );
        // And another one can come.
        let _second = Pipe::connect(&name).unwrap();
        assert!(server.accept(1000).unwrap().is_some());
    }
    #[test]
    fn only_a_sable_from_this_folder() {
        assert!(
            is_sable("sable.exe")
                && is_sable("Sable.EXE")
                && is_sable("sable.previous-0.8.0-123.exe")
        );
        assert!(
            !is_sable("sable2.exe")
                && !is_sable("other.exe")
                && !is_sable("sable.previous-notes.txt")
        );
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
    /// Only this user is let in: the list has one entry.
    #[test]
    fn the_rights_name_one_user() {
        let name = fresh();
        let server = Server::new(&name).unwrap();
        let mut rule = PSECURITY_DESCRIPTOR::default();
        let mut list = std::ptr::null_mut();
        unsafe {
            let r = GetSecurityInfo(
                raw(&server.next.handle),
                SE_KERNEL_OBJECT,
                DACL_SECURITY_INFORMATION,
                None,
                None,
                Some(&mut list),
                None,
                Some(&mut rule),
            );
            assert_eq!(r, ERROR_SUCCESS);
            assert_eq!((*list).AceCount, 1);
            LocalFree(Some(HLOCAL(rule.0)));
        }
        assert!(!elevated(), "tests run without an administrator's rights");
    }
}
