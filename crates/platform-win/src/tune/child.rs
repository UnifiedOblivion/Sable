//! The second `sable.exe`, which lives for one setting and is gone.
//!
//! Windows keeps the logic of its own settings in libraries that answer to
//! an id. They are not documented, so a fault or a hang in one of them must
//! not reach the shell: a process of its own asks, has a second and a half,
//! and is ended hard. The same way one act is done as an administrator.
//!
//! Only an id and a value go in. Both sides look them up in the table, and a
//! library is only ever loaded from the folder of Windows itself.
use super::doors::{late_at, quietly, system32};
use super::registry::{self as reg, Map};
use super::*;
use std::ffi::c_void;
use std::process::{Child, Command, Stdio};
use windows::{
    core::{s, w, IInspectable, Interface, HRESULT, HSTRING, PCWSTR},
    Foundation::{IPropertyValue, PropertyType, PropertyValue},
    Win32::{
        Foundation::*,
        System::{
            LibraryLoader::{SetDefaultDllDirectories, LOAD_LIBRARY_SEARCH_SYSTEM32},
            Pipes::PeekNamedPipe,
            Threading::*,
            WinRT::{RoInitialize, RO_INIT_MULTITHREADED},
        },
        UI::{Shell::*, WindowsAndMessaging::SW_HIDE},
    },
};

const FLAG: &str = "--setting";
/// How long Windows' own part may take.
const LIMIT: Duration = Duration::from_millis(1500);
const ADMIN_LIMIT: Duration = Duration::from_secs(20);
const DONE: i32 = 0;
const REFUSED: i32 = 2;
const FAILED: i32 = 3;

/// The first thing a program does that uses this module: when it was started
/// for one setting, it does that and ends here, before anything of the shell
/// exists.
pub fn serve() {
    let mut args = std::env::args_os().skip(1);
    if args.next().is_some_and(|flag| flag == FLAG) {
        let args: Vec<_> = args.map(|a| a.to_string_lossy().into_owned()).collect();
        child(&args)
    }
}
/// It does not come back: some of these libraries hang when they are
/// unloaded.
fn child(args: &[String]) -> ! {
    let text = |i: usize| args.get(i).map_or("", String::as_str);
    let admin = text(0) == "admin";
    if admin {
        // Whatever is loaded from here on comes from the folder of Windows.
        // What came with the program is held to that by its manifest.
        let only = unsafe { SetDefaultDllDirectories(LOAD_LIBRARY_SEARCH_SYSTEM32) };
        if only.is_err() {
            end(FAILED)
        }
    }
    std::thread::spawn(move || {
        // Whoever started this may be gone by now.
        std::thread::sleep(if admin { ADMIN_LIMIT } else { 2 * LIMIT });
        end(FAILED)
    });
    #[cfg(not(test))]
    if matches!(text(0), "set" | "admin") {
        // This is the armed session's own hand. A test's stays unarmed.
        hardware::arm()
    }
    end(match (text(0), args.len()) {
        ("get", 2) => tell(handled(text(1), None)),
        ("set", 3) => tell(handled(text(1), Some(text(2)))),
        ("admin", 3) => as_admin(text(1), text(2)),
        _ => REFUSED,
    })
}
fn end(code: i32) -> ! {
    use std::io::Write;
    let _ = std::io::stdout().flush();
    unsafe {
        let _ = TerminateProcess(GetCurrentProcess(), code as u32);
    }
    // Not reached: a process always may end itself.
    std::process::exit(code)
}
/// One line for the one who asked.
fn tell(answer: Res<String>) -> i32 {
    let (line, code) = match answer {
        Ok(value) => (format!("ok={value}"), DONE),
        Err(Fault::Page) => ("no=page".into(), REFUSED),
        Err(Fault::NotHere(_)) => ("no=here".into(), REFUSED),
        Err(Fault::Unarmed) => ("no=armed".into(), REFUSED),
        Err(Fault::Failed(code)) => (format!("no={code}"), FAILED),
        Err(_) => ("no=refused".into(), FAILED),
    };
    println!("{line}");
    code
}
fn told(output: &str) -> Res<String> {
    let line = |start| output.lines().find_map(|l| l.strip_prefix(start));
    if let Some(value) = line("ok=") {
        return Ok(value.into());
    }
    Err(match line("no=") {
        Some("page") => Fault::Page,
        Some("here") => Fault::NotHere("support for this in this version of Windows"),
        Some("armed") => Fault::Unarmed,
        Some(code) => code.parse().map_or(Fault::Refused, Fault::Failed),
        // It fell over before it could say anything.
        None => Fault::Failed(0),
    })
}

/// Whether the table names this id. No other is ever asked.
fn named(id: &str) -> bool {
    id == format!("{PREFIX}{EDGE}")
        || rows().iter().flat_map(Setting::specs).any(|spec| {
            let spec = spec.trim_start_matches('=');
            let mine = spec.strip_prefix("h:").and_then(|s| s.split(':').next());
            mine.is_some_and(|name| id.strip_prefix(PREFIX) == Some(name))
        })
}
const PREFIX: &str = "SystemSettings_";
/// Windows' own part for an id: ask it for the value, or give it a new one
/// and ask again.
fn handled(id: &str, new: Option<&str>) -> Res<String> {
    if !named(id) {
        return Err(Fault::Page);
    }
    if new.is_some() {
        may()?
    }
    const PLACE: &str = r"L\SOFTWARE\Microsoft\SystemSettings\SettingId";
    let library = reg::text(&format!(r"{PLACE}\{id}\DllPath")).ok_or(Fault::NotHere("it"))?;
    // The name alone counts. The folder is Windows' own, whatever is written
    // there.
    let name = std::path::Path::new(&library)
        .file_name()
        .ok_or(Fault::Page)?;
    let path = system32(&name.to_string_lossy());
    unsafe {
        let _ = RoInitialize(RO_INIT_MULTITHREADED);
        type Get = unsafe extern "system" fn(*mut c_void, *mut *mut c_void, *mut c_void) -> HRESULT;
        let get = late_at(&path, s!("GetSetting"))?;
        let get: Get = std::mem::transmute(get);
        let name = HSTRING::from(id);
        let mut o = std::ptr::null_mut();
        get(
            std::mem::transmute_copy(&name),
            &mut o,
            std::ptr::null_mut(),
        )
        .ok()?;
        if o.is_null() {
            return Err(Fault::Page);
        }
        // Published in 2017 and the same in every Windows since. The parts
        // never leave this process, and their own ends are not waited for.
        type Is = unsafe extern "system" fn(*mut c_void, *mut u8) -> HRESULT;
        type Value =
            unsafe extern "system" fn(*mut c_void, *mut c_void, *mut *mut c_void) -> HRESULT;
        type Set = unsafe extern "system" fn(*mut c_void, *mut c_void, *mut c_void) -> HRESULT;
        let (enabled, applicable): (Is, Is) = (slot(o, 9), slot(o, 10));
        let (value, set): (Value, Set) = (slot(o, 13), slot(o, 14));
        let word = HSTRING::from("Value");
        let read = || {
            let mut v = std::ptr::null_mut();
            value(o, std::mem::transmute_copy(&word), &mut v).ok()?;
            if v.is_null() {
                return Err(Fault::Page);
            }
            spelt(&IInspectable::from_raw(v))
        };
        // Some fill themselves in after they were made.
        let until = |fits: &dyn Fn(&str) -> bool| {
            let mut last = Err(Fault::Page);
            for _ in 0..20 {
                last = read();
                if last.as_ref().is_ok_and(|v| fits(v)) {
                    break;
                }
                std::thread::sleep(Duration::from_millis(20))
            }
            last
        };
        let now = until(&|_| true)?;
        for is in [enabled, applicable] {
            let mut yes = 1;
            // Greyed out on this PC: by a policy, or for want of the device.
            if is(o, &mut yes).is_ok() && yes == 0 {
                return Err(Fault::Page);
            }
        }
        let Some(new) = new else {
            return Ok(now);
        };
        // The kind it has now is the kind it takes.
        if new.get(..2) != now.get(..2) {
            return Err(Fault::Page);
        }
        let boxed = unspelt(new)?;
        set(o, std::mem::transmute_copy(&word), boxed.as_raw()).ok()?;
        until(&|v| v == new)
    }
}
/// A method by its place in the table of an object.
unsafe fn slot<F: Copy>(o: *mut c_void, n: usize) -> F {
    std::mem::transmute_copy(&*(*(o as *mut *mut *mut c_void)).add(n))
}
/// `b:true`, `i:3`, `s:White`: a value with its kind.
fn spelt(v: &IInspectable) -> Res<String> {
    let p: IPropertyValue = v.cast()?;
    Ok(match p.Type()? {
        PropertyType::Boolean => format!("b:{}", p.GetBoolean()?),
        PropertyType::Int32 => format!("i:{}", p.GetInt32()?),
        PropertyType::UInt32 => format!("u:{}", p.GetUInt32()?),
        PropertyType::Double => format!("d:{}", p.GetDouble()?),
        PropertyType::String => format!("s:{}", p.GetString()?),
        _ => return Err(Fault::Page),
    })
}
fn unspelt(text: &str) -> Res<IInspectable> {
    let (kind, v) = text.split_once(':').ok_or(Fault::Page)?;
    fn number<T: std::str::FromStr>(v: &str) -> Res<T> {
        v.parse().map_err(|_| Fault::Page)
    }
    Ok(match kind {
        "b" => PropertyValue::CreateBoolean(number(v)?)?,
        "i" => PropertyValue::CreateInt32(number(v)?)?,
        "u" => PropertyValue::CreateUInt32(number(v)?)?,
        "d" => PropertyValue::CreateDouble(number(v)?)?,
        "s" => PropertyValue::CreateString(&HSTRING::from(v))?,
        _ => return Err(Fault::Page),
    })
}

/// Ask the second process. A test has the test program itself stand in.
fn ask(args: &[&str]) -> Res<String> {
    if args.first() != Some(&"get") {
        may()?
    }
    let mut child = second(args)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|e| Fault::Failed(e.raw_os_error().unwrap_or(0) as u32))?;
    ended(&mut child, LIMIT, &patient)?;
    // One line, which was there before the process ended. What Windows' own
    // part has started may hold the other end open for longer, so nothing is
    // waited for.
    let mut output = vec![];
    if let Some(mut out) = child.stdout.take() {
        use std::os::windows::io::AsRawHandle;
        let mut there = 0;
        let pipe = HANDLE(out.as_raw_handle());
        let _ = unsafe { PeekNamedPipe(pipe, None, 0, None, Some(&mut there), None) };
        output.resize(there as usize, 0);
        if std::io::Read::read_exact(&mut out, &mut output).is_err() {
            output.clear()
        }
    }
    told(&String::from_utf8_lossy(&output))
}
#[cfg(not(test))]
fn second(args: &[&str]) -> Command {
    use std::os::windows::process::CommandExt;
    let mut c = Command::new(std::env::current_exe().unwrap_or_default());
    c.arg(FLAG).args(args).creation_flags(CREATE_NO_WINDOW.0);
    c
}
#[cfg(test)]
use tests::second;
/// Wait for a process: its answer, or its end when the time is over.
pub fn ended(child: &mut Child, limit: Duration, wait: Wait) -> Res<u32> {
    use std::os::windows::io::AsRawHandle;
    let end = Instant::now() + limit;
    loop {
        // Wakes at the very moment it ends, and in between for a stop.
        unsafe { WaitForSingleObject(HANDLE(child.as_raw_handle()), 20) };
        if let Ok(Some(status)) = child.try_wait() {
            return Ok(status.code().unwrap_or(-1) as u32);
        }
        let stopped = wait(Duration::ZERO);
        if stopped || Instant::now() >= end {
            let _ = child.kill();
            let _ = child.wait();
            return Err(if stopped {
                Fault::Stopped
            } else {
                Fault::Failed(WAIT_TIMEOUT.0)
            });
        }
    }
}

/// A setting by Windows' own part for it.
pub struct Handler {
    id: &'static str,
    map: Map,
    /// Added to the number Windows holds for the one people know.
    more: i32,
    kind: Kind,
}
impl Handler {
    /// `Id[:MAP]`, where the map may be `+100` for a number.
    pub fn of(spec: &'static str, kind: Kind) -> Option<Self> {
        let (id, map) = spec.split_once(':').unwrap_or((spec, ""));
        let more = map.strip_prefix('+').map(str::parse).transpose().ok()?;
        Some(Self {
            id,
            map: Map(match (kind, more) {
                (_, Some(_)) => "",
                (Kind::Switch, _) if map.is_empty() => "true/false",
                _ => map,
            }),
            more: more.unwrap_or(0),
            kind,
        })
    }
}
impl Door for Handler {
    fn read(&self, _: Option<&Value>) -> Res<String> {
        ask(&["get", &format!("{PREFIX}{}", self.id)])
    }
    fn write(&self, state: &str) -> Res<()> {
        ask(&["set", &format!("{PREFIX}{}", self.id), state]).map(|_| ())
    }
    fn aim(&self, want: &Value, now: &str) -> Res<String> {
        let kind = now.get(..2).ok_or(Fault::Page)?;
        let to = match want {
            Value::To(n) => Value::To(n - self.more),
            v => v.clone(),
        };
        Ok(format!("{kind}{}", self.map.text(&to).ok_or(Fault::Page)?))
    }
    fn means(&self, state: &str) -> Option<Value> {
        match self.map.value(self.kind, state.get(2..)?)? {
            Value::To(n) => Some(Value::To(n + self.more)),
            v => Some(v),
        }
    }
}

/// The edge that Windows' taskbar lies on. It is moved by Windows' own part,
/// and looked for where it is: how that part counts the edges is known from
/// a list, and not from Microsoft.
pub struct Edge;
const EDGE: &str = "DesktopTaskbar_Lo";
impl Door for Edge {
    fn read(&self, _: Option<&Value>) -> Res<String> {
        Ok(screen::taskbar_edge()?.to_string())
    }
    fn write(&self, state: &str) -> Res<()> {
        let edge: usize = state.parse().map_err(|_| Fault::Page)?;
        // Bottom, top, left, right; Windows' messages say left, top, right,
        // bottom.
        let n = [2, 1, 3, 0].get(edge).ok_or(Fault::Page)?;
        ask(&["set", &format!("{PREFIX}{EDGE}"), &format!("i:{n}")]).map(|_| ())
    }
    fn aim(&self, want: &Value, _: &str) -> Res<String> {
        match want {
            Value::Pick(n) => Ok(n.to_string()),
            _ => Err(Fault::Page),
        }
    }
    fn means(&self, state: &str) -> Option<Value> {
        Some(Value::Pick(state.parse().ok().filter(|n| *n < 4)?))
    }
}

/// Whether an administrator may do this for a row: one that is marked for
/// it, and a state its door knows. Asked on both sides.
pub fn permitted(s: &Setting, state: &str) -> bool {
    if !s.admin || s.risk == Risk::Never || state.contains('"') {
        return false;
    }
    match s.kind {
        Kind::Action => state == "do",
        _ => {
            let door = s.ways().into_iter().find(|d| !d.read_only());
            door.is_some_and(|d| d.allowed(state))
        }
    }
}
/// One act as an administrator: Windows asks the person, and shows them the
/// name of this program. What is begun there also ends there, so a stop is
/// looked at afterwards.
pub fn elevated(s: &Setting, state: &str) -> Res<()> {
    may()?;
    if !permitted(s, state) {
        return Err(Fault::Page);
    }
    let exe = std::env::current_exe().map_err(|_| Fault::Page)?;
    let exe = HSTRING::from(exe.as_path());
    let args = HSTRING::from(format!("{FLAG} admin {} \"{state}\"", s.id));
    let owner = crate::shell::Owner::new(crate::shell::Prompt::Setting);
    let mut how = SHELLEXECUTEINFOW {
        hwnd: owner.0,
        cbSize: size_of::<SHELLEXECUTEINFOW>() as u32,
        fMask: SEE_MASK_NOCLOSEPROCESS | SEE_MASK_NOASYNC | SEE_MASK_FLAG_NO_UI,
        lpVerb: w!("runas"),
        lpFile: PCWSTR(exe.as_ptr()),
        lpParameters: PCWSTR(args.as_ptr()),
        nShow: SW_HIDE.0,
        ..Default::default()
    };
    unsafe {
        if let Err(e) = ShellExecuteExW(&mut how) {
            return Err(if e.code() == ERROR_CANCELLED.to_hresult() {
                Fault::Declined
            } else {
                e.into()
            });
        }
        drop(owner);
        let process = crate::Process(how.hProcess);
        let limit = ADMIN_LIMIT.as_millis() as u32 + 1000;
        let mut code = FAILED as u32;
        if WaitForSingleObject(process.0, limit) == WAIT_OBJECT_0 {
            GetExitCodeProcess(process.0, &mut code)?
        }
        match code as i32 {
            DONE => Ok(()),
            REFUSED => Err(Fault::Page),
            _ => Err(Fault::Refused),
        }
    }
}
/// The other side of it.
fn as_admin(row: &str, state: &str) -> i32 {
    let _own = com();
    let Some(s) = setting(row).filter(|s| permitted(s, state)) else {
        return REFUSED;
    };
    let done = match s.kind {
        Kind::Action => sync_clock(),
        _ => match s.ways().into_iter().find(|d| !d.read_only()) {
            Some(door) => door.write(state),
            None => return REFUSED,
        },
    };
    if done.is_ok() {
        DONE
    } else {
        FAILED
    }
}
/// The only act among them. The service sleeps until it is needed.
fn sync_clock() -> Res<()> {
    may()?;
    let limit = Some((Duration::from_secs(5), &patient as Wait));
    let _ = quietly("sc.exe", &["start", "w32time"], limit);
    let mut last = Err(Fault::Page);
    for _ in 0..3 {
        last = quietly("w32tm.exe", &["/resync", "/force"], limit);
        if last.is_ok() {
            break;
        }
        std::thread::sleep(Duration::from_millis(500))
    }
    last
}

#[cfg(test)]
pub mod tests {
    use super::*;
    use std::sync::Mutex;

    /// What the stand-in is told to do. The variable belongs to the process
    /// it starts, and not to this one.
    const JOB: &str = "SABLE_TEST_SETTING";
    static PLAY: Mutex<Option<&'static str>> = Mutex::new(None);
    pub fn second(args: &[&str]) -> Command {
        let play = PLAY.lock().unwrap_or_else(|e| e.into_inner());
        let job = play.map_or(args.join("\n"), str::to_owned);
        let mut c = Command::new(std::env::current_exe().unwrap());
        c.args(["--exact", "tune::child::tests::stand_in"])
            .args(["--ignored", "--nocapture", "--test-threads=1"])
            .env(JOB, job);
        c
    }
    /// Not a test: the second process of the tests below.
    #[test]
    #[ignore = "started by other tests as their second process"]
    fn stand_in() {
        let Ok(job) = std::env::var(JOB) else { return };
        // After whatever the test program itself has printed on this line.
        println!();
        match job.as_str() {
            "hang" => std::thread::sleep(Duration::from_secs(30)),
            "fall" => end(-1073741819),
            "leaves" => {
                // Something that goes on with the pipe of this one.
                let mut other = Command::new(std::env::current_exe().unwrap());
                other.args(["--exact", "tune::child::tests::stand_in"]);
                other.args(["--ignored", "--nocapture"]).env(JOB, "stays");
                // Nobody waits for it. That is what this is about.
                #[allow(clippy::zombie_processes)]
                other.spawn().unwrap();
                println!("ok=1");
                end(DONE)
            }
            "stays" => std::thread::sleep(Duration::from_secs(4)),
            "chatter" => println!("what is this"),
            "again" => {
                for id in ["transparency", "text_size", "scroll_bars"].repeat(3) {
                    let s = setting(id).unwrap();
                    assert!(matches!(read(s), Outcome::Read { .. }), "{id}");
                }
                println!("ok=again");
            }
            _ => child(&job.split('\n').map(str::to_owned).collect::<Vec<_>>()),
        }
    }
    fn play(job: Option<&'static str>, f: impl FnOnce()) {
        static ONE: Mutex<()> = Mutex::new(());
        let _one = ONE.lock().unwrap_or_else(|e| e.into_inner());
        *PLAY.lock().unwrap() = job;
        f();
        *PLAY.lock().unwrap() = None;
    }

    #[test]
    fn one_that_hangs_is_ended_and_one_that_falls_is_no_answer() {
        play(Some("hang"), || {
            let t = Instant::now();
            let get = ask(&["get", "x"]);
            assert_eq!(get, Err(Fault::Failed(WAIT_TIMEOUT.0)));
            assert!(
                t.elapsed() < LIMIT + Duration::from_secs(1),
                "{:?}",
                t.elapsed()
            );
        });
        play(Some("fall"), || {
            assert_eq!(ask(&["get", "x"]), Err(Fault::Failed(0)))
        });
        play(Some("chatter"), || {
            assert_eq!(ask(&["get", "x"]), Err(Fault::Failed(0)))
        });
    }
    #[test]
    fn what_it_leaves_running_holds_nobody_up() {
        play(Some("leaves"), || {
            let t = Instant::now();
            assert_eq!(ask(&["get", "x"]), Ok("1".into()));
            assert!(t.elapsed() < LIMIT, "{:?}", t.elapsed());
        })
    }
    /// In a process of its own, where no other thread keeps COM: what makes
    /// Windows' components is kept from its first use on, and their code went
    /// with the last thread that left. The next question was a crash.
    #[test]
    fn a_second_question_finds_windows_code_still_there() {
        play(Some("again"), || {
            assert_eq!(ask(&["get", "x"]), Ok("again".into()))
        })
    }
    #[test]
    fn a_stop_ends_the_wait_at_once() {
        play(Some("hang"), || {
            let mut child = second(&[]).stdout(Stdio::null()).spawn().unwrap();
            let t = Instant::now();
            let end = ended(&mut child, Duration::from_secs(20), &|_| true);
            assert_eq!(end, Err(Fault::Stopped));
            assert!(t.elapsed() < Duration::from_secs(5));
        })
    }
    /// The real parts of Windows, only read. A harmless one that every
    /// Windows 11 has.
    #[test]
    fn windows_own_part_answers_a_question_and_takes_no_order() {
        play(None, || {
            let door = Handler::of("Personalize_Color_EnableTransparency", Kind::Switch).unwrap();
            let now = door.read(None);
            let Ok(now) = now else {
                panic!("no answer: {now:?}")
            };
            assert!(matches!(door.means(&now), Some(Value::On(_))), "{now}");
            assert_eq!(door.write(&now), Err(Fault::Unarmed));
            // Also when the first side forgot to ask.
            let id = "SystemSettings_Personalize_Color_EnableTransparency";
            let mut c = second(&["set", id, &now]);
            let out = c.output().unwrap().stdout;
            assert_eq!(told(&String::from_utf8_lossy(&out)), Err(Fault::Unarmed));
        })
    }
    #[test]
    fn an_id_the_table_does_not_name_is_not_asked() {
        assert!(named("SystemSettings_Personalize_Color_EnableTransparency"));
        assert!(named("SystemSettings_DesktopTaskbar_Lo"));
        for id in [
            "SystemSettings_Personalize_Color_EnableTransparency2",
            "Personalize_Color_EnableTransparency",
            "SystemSettings_",
            r"SystemSettings_..\..\x",
            "",
        ] {
            assert!(!named(id), "{id}");
            assert_eq!(handled(id, None), Err(Fault::Page));
        }
    }
    #[test]
    fn an_administrator_does_only_what_the_table_marks() {
        let ok = |row: &str, state: &str| setting(row).is_some_and(|s| permitted(s, state));
        assert!(ok("fast_startup", "0") && ok("fast_startup", "-") && ok("time_sync", "do"));
        for (row, state) in [
            ("fast_startup", "7"),
            ("fast_startup", "1\" & calc"),
            ("time_sync", "undo"),
            ("dns", "everything"),
            // Not marked, or never.
            ("dark_mode", "0 0"),
            ("clock_seconds", "1"),
            ("firewall", "0"),
            ("uac", "0"),
            ("no such row", "1"),
        ] {
            assert!(!ok(row, state), "{row} {state}");
            assert_eq!(as_admin(row, state), REFUSED, "{row} {state}");
        }
        // Allowed, and still not done by a test.
        assert_eq!(as_admin("fast_startup", "0"), FAILED);
        assert_eq!(
            elevated(setting("fast_startup").unwrap(), "0"),
            Err(Fault::Unarmed)
        );
        let marked = rows().iter().filter(|s| s.admin).count();
        assert_eq!(marked, 4, "another row for the administrator: is it meant?");
    }
    #[test]
    fn a_value_keeps_the_kind_windows_gave_it() {
        let size = Handler::of(
            "Accessibility_TextSizeScale:+100",
            Kind::Level {
                lo: 100,
                hi: 225,
                step: 10,
                unit: "%",
            },
        )
        .unwrap();
        assert_eq!(size.means("u:25"), Some(Value::To(125)));
        assert_eq!(size.aim(&Value::To(130), "u:0").unwrap(), "u:30");
        let colour = Handler::of("X:White/Black", Kind::Pick("white/black")).unwrap();
        assert_eq!(colour.means("s:Black"), Some(Value::Pick(1)));
        assert_eq!(colour.aim(&Value::Pick(0), "s:Black").unwrap(), "s:White");
        let plain = Handler::of("X", Kind::Switch).unwrap();
        assert_eq!(plain.aim(&Value::On(false), "b:true").unwrap(), "b:false");
        assert!(plain.aim(&Value::On(false), "").is_err());
        for v in ["b:true", "i:-3", "u:7", "d:1.5", "s:a:b"] {
            assert_eq!(spelt(&unspelt(v).unwrap()).unwrap(), v);
        }
        assert!(unspelt("b:1").is_err() && unspelt("x:1").is_err() && unspelt("").is_err());
    }
}
