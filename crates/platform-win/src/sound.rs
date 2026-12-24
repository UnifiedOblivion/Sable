//! Sound as Ask changes it: the PC's own volume, the microphone, one app with
//! every helper that plays for it, the device sound goes to, and headphones
//! over Bluetooth. A change is read back before it counts as done, and what
//! was there before comes with it, so that it can be put back.
//!
//! Every function here may take a few hundredths of a second and belongs on a
//! worker. Nothing runs between two calls, but for `when_heard` while it waits.
use super::{
    discovery::{self, Application},
    hardware::{
        collect_device_sessions, device_id, device_name, devices, each_endpoint, process_image,
    },
    *,
};
use std::{
    collections::HashMap,
    path::{Path, PathBuf},
    sync::{
        atomic::{AtomicBool, Ordering},
        mpsc, Arc,
    },
    time::{Duration, Instant},
};
use windows::{
    core::{implement, IUnknown, Interface, GUID, HRESULT, HSTRING, PCWSTR, PWSTR},
    Win32::{
        Devices::FunctionDiscovery::{PKEY_DeviceInterface_FriendlyName, PKEY_Device_ContainerId},
        Media::{
            Audio::{Endpoints::*, *},
            KernelStreaming::*,
        },
        Storage::Packaging::Appx::GetPackageFamilyName,
        System::Com::{StructuredStorage::*, *},
    },
};

/// The longest wait for an app's first sound.
pub const FIRST_SOUND: Duration = Duration::from_secs(120);
/// The longest wait for headphones to answer.
pub const HEADPHONES: Duration = Duration::from_secs(10);
/// How often a wait looks whether it was stopped.
const LOOK: Duration = Duration::from_millis(50);
/// How far a device may stand from the level it was given. Some have a volume
/// in the hardware, with steps of a whole decibel.
pub(crate) const DEVICE_STEP: f32 = 0.03;

/// Why a change did not happen, or cannot be vouched for.
#[derive(Clone, Debug, PartialEq)]
pub enum Why {
    /// This process may not change the PC: a proof or a test.
    Off,
    /// The app has no sound open. `when_heard` waits for it.
    Silent,
    /// No such device, or it is not connected.
    NoDevice,
    /// Windows or the driver said no. Its own page is the way left.
    Refused,
    /// It was set, and reads differently.
    Unseen(Change),
    /// The time was up before it was there.
    Late,
    Stopped,
}

// ---- Who an app is ----

/// An app as Windows shows it in its sounds and its players. Several programs
/// can play for one app, under names a person never sees.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct AppId {
    pub name: String,
    /// The package it was installed as, for an app from the Store and alike.
    pub family: Option<String>,
    pub exe: PathBuf,
}
/// A path as two of them are compared. The folder Squirrel makes anew for each
/// version is left out, so that an app stays itself over an update.
fn plain(path: &Path) -> String {
    let path = path.to_string_lossy().replace('/', r"\").to_lowercase();
    let version = |part: &str| {
        part.strip_prefix("app-")
            .is_some_and(|v| v.starts_with(|c: char| c.is_ascii_digit()))
    };
    let parts: Vec<&str> = path
        .trim_start_matches(r"\\?\")
        .split('\\')
        .filter(|part| !version(part))
        .collect();
    parts.join(r"\")
}
fn stem(path: &str) -> &str {
    let file = path.rsplit('\\').next().unwrap_or(path);
    file.strip_suffix(".exe").unwrap_or(file)
}
impl AppId {
    pub fn of(app: &Application) -> Self {
        let family = app.aumid.split_once('!').map(|(family, _)| family.into());
        let exe = match discovery::squirrel_target(&app.target, &app.args) {
            Some(exe) => Path::new(&app.target).with_file_name(exe),
            None => PathBuf::from(&app.executable),
        };
        Self {
            name: app.name.clone(),
            family,
            exe,
        }
    }
    /// The app behind a player, by the name the player gives itself. One that
    /// no list holds is still known by its package or its program's name.
    pub fn of_player(source: &str, apps: &[Application]) -> Self {
        let mut listed = apps.iter().map(Self::of);
        if let Some(app) = listed.find(|app| app.plays_as(source)) {
            return app;
        }
        let family = source.split_once('!').map(|(family, _)| family.to_owned());
        let name = stem(family.as_deref().unwrap_or(source)).to_owned();
        let exe = match family {
            Some(_) => PathBuf::new(),
            None => PathBuf::from(format!("{name}.exe")),
        };
        Self { name, family, exe }
    }
    /// Whether a media session is this app's, by the name it gives itself:
    /// package and app, a program, or a word of the app's own.
    pub fn plays_as(&self, source: &str) -> bool {
        let source = source.to_lowercase();
        if let Some(family) = &self.family {
            return source
                .strip_prefix(&family.to_lowercase())
                .is_some_and(|rest| rest.starts_with('!'));
        }
        let exe = plain(&self.exe);
        let own = stem(&exe);
        // Firefox signs with a number made of the folder it is installed in.
        let said = match source.as_str() {
            "308046b0af4a39cb" => "firefox",
            s if s.ends_with(".exe") => stem(s),
            // Chromium adds the profile or the web app after a dot.
            s => s.split('.').next().unwrap_or(s),
        };
        !own.is_empty() && own == said
    }
}
/// A process that plays, as far as it takes to tell whose sound it is.
#[derive(Clone, Default)]
struct Player {
    exe: String,
    family: String,
}
fn family(pid: u32) -> String {
    unsafe {
        let Ok(p) = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid).map(Process) else {
            return String::new();
        };
        let mut name = [0u16; 256];
        let mut len = name.len() as u32;
        let to = PWSTR(name.as_mut_ptr());
        match GetPackageFamilyName(p.0, &mut len, Some(to)).is_ok() {
            true => String::from_utf16_lossy(&name[..(len as usize).clamp(1, name.len()) - 1]),
            false => String::new(),
        }
    }
}
fn player(pid: u32) -> Player {
    Player {
        exe: plain(Path::new(&process_image(pid))),
        family: family(pid),
    }
}
/// Whether the app itself plays: its package, or its program.
fn itself(app: &AppId, player: &Player) -> bool {
    if let Some(family) = &app.family {
        return player.family.eq_ignore_ascii_case(family);
    }
    let own = plain(&app.exe);
    match own.contains('\\') {
        true => own == player.exe,
        false => !own.is_empty() && stem(&own) == stem(&player.exe),
    }
}
/// Whether a program can be a helper of the app, once the app is known to have
/// started it. Being started by it is not enough: a browser that opens from a
/// link in a chat is the chat's child, and no part of it.
fn helps(app: &AppId, player: &Player) -> bool {
    // The browser engine that Windows lends to apps plays for the one that
    // started it.
    if stem(&player.exe) == "msedgewebview2" {
        return true;
    }
    let own = plain(&app.exe);
    let Some((folder, _)) = own.rsplit_once('\\') else {
        return false;
    };
    // The games of a shop lie in its folder and are apps of their own.
    let game = player.exe.contains(r"\steamapps\");
    let shared = folder.contains(r"\windows") || folder.ends_with(':');
    !game && !shared && player.exe.starts_with(&format!(r"{folder}\"))
}
/// Every process with the one that started it.
fn parents() -> HashMap<u32, u32> {
    let mut all = HashMap::new();
    unsafe {
        let Ok(list) = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0).map(Process) else {
            return all;
        };
        let mut entry = PROCESSENTRY32W {
            dwSize: size_of::<PROCESSENTRY32W>() as u32,
            ..Default::default()
        };
        let mut more = Process32FirstW(list.0, &mut entry).is_ok();
        while more {
            all.insert(entry.th32ProcessID, entry.th32ParentProcessID);
            more = Process32NextW(list.0, &mut entry).is_ok();
        }
    }
    all
}
fn born(pid: u32) -> Option<u64> {
    unsafe {
        let p = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid).map(Process);
        times(p.ok()?.0).ok().map(|t| t.0)
    }
}
/// Whose sound a process makes, asked once for each process of one look.
struct Kin<'a> {
    app: &'a AppId,
    known: HashMap<u32, bool>,
    parents: Option<HashMap<u32, u32>>,
}
impl<'a> Kin<'a> {
    fn new(app: &'a AppId) -> Self {
        Self {
            app,
            known: HashMap::new(),
            parents: None,
        }
    }
    fn has(&mut self, pid: u32) -> bool {
        if let Some(known) = self.known.get(&pid) {
            return *known;
        }
        let player = player(pid);
        let ours = itself(self.app, &player) || (helps(self.app, &player) && self.started(pid));
        self.known.insert(pid, ours);
        ours
    }
    /// Whether the app started this process, over at most six steps.
    fn started(&mut self, pid: u32) -> bool {
        let parents = self.parents.get_or_insert_with(parents);
        let mut child = pid;
        for _ in 0..6 {
            let Some(&parent) = parents.get(&child).filter(|p| **p != 0) else {
                return false;
            };
            // A number is given again when its process ends. A parent that is
            // younger than its child is somebody else.
            if born(parent) > born(child) {
                return false;
            }
            if itself(self.app, &player(parent)) {
                return true;
            }
            child = parent
        }
        false
    }
}

// ---- What may be touched ----

/// Processes a test started itself, the only ones it may change.
#[cfg(test)]
static OURS: std::sync::Mutex<Vec<u32>> = std::sync::Mutex::new(vec![]);
/// Whether this process may change what `pid` plays. Sable may in a session, a
/// proof never, a test only what it plays itself.
fn may_touch(pid: u32) -> bool {
    #[cfg(test)]
    if OURS.lock().is_ok_and(|ours| ours.contains(&pid)) {
        return true;
    }
    let _ = pid;
    hardware::armed()
}

// ---- Volume ----

#[derive(Clone, Debug, PartialEq)]
pub enum Source {
    /// The output everything plays to.
    Pc,
    /// The device, not the button of a call: Sable cannot hear either then.
    Microphone,
    App(AppId),
}
/// In hundredths.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Want {
    To(u8),
    By(i8),
    /// Of what it is now: "half as loud" is 50.
    Of(u8),
    Mute(bool),
}
/// One volume of Windows as it was read.
#[derive(Clone, Debug, PartialEq)]
pub struct Heard {
    pub device: String,
    /// Empty where it is the device's own volume.
    pub session: String,
    /// 0 to 1.
    pub level: f32,
    pub muted: bool,
}
impl Heard {
    pub fn percent(&self) -> u8 {
        (self.level.clamp(0., 1.) * 100.).round() as u8
    }
    fn reads(&self, other: &Self) -> bool {
        let near = if self.session.is_empty() {
            DEVICE_STEP
        } else {
            0.005
        };
        self.muted == other.muted && (self.level - other.level).abs() <= near
    }
}
#[derive(Clone, Debug, PartialEq)]
pub struct Change {
    pub before: Vec<Heard>,
    pub after: Vec<Heard>,
}
impl Change {
    /// It was so already, and nothing was set.
    pub fn nothing(&self) -> bool {
        self.before == self.after
    }
    /// What to say it is now: the loudest, where an app plays in several.
    pub fn percent(&self) -> u8 {
        self.after.iter().map(Heard::percent).max().unwrap_or(0)
    }
    pub fn muted(&self) -> bool {
        self.after.iter().all(|h| h.muted)
    }
}
/// The level and the mute that are meant, from what is there now.
fn wanted(want: Want, now: &Heard) -> (f32, bool) {
    let at = i32::from(now.percent());
    // Nobody who says "quieter" means silence. A large step ends at 5 and only
    // a further one goes below. Zero and "mute" are said in words of their own.
    let quieter = |to: i32| to.max(if at > 5 { 5 } else { 1 }).min(at);
    let to = match want {
        Want::Mute(on) => return (now.level, on),
        Want::To(n) => i32::from(n),
        Want::By(n) if n < 0 && at < 20 => quieter(at + i32::from(n.max(-5))),
        Want::By(n) if n < 0 => quieter(at + i32::from(n)),
        Want::By(n) => at + i32::from(n),
        Want::Of(n) if n < 100 => quieter((at * i32::from(n) + 50) / 100),
        Want::Of(n) => at * i32::from(n) / 100,
    }
    .clamp(0, 100);
    // Louder, or a level by its figure, is asked for to be heard, and ends a
    // mute as the volume keys do. Quieter leaves it.
    let heard = match want {
        Want::To(n) => n > 0,
        Want::By(n) => n > 0,
        Want::Of(n) => n > 100,
        Want::Mute(_) => false,
    };
    let level = if to == at {
        now.level
    } else {
        to as f32 / 100.
    };
    (level, now.muted && !heard)
}
/// One volume that can be set.
enum Knob {
    Device(IAudioEndpointVolume),
    Session(ISimpleAudioVolume),
}
impl Knob {
    fn read(&self) -> Result<(f32, bool)> {
        unsafe {
            Ok(match self {
                Self::Device(v) => (v.GetMasterVolumeLevelScalar()?, v.GetMute()?.as_bool()),
                Self::Session(v) => (v.GetMasterVolume()?, v.GetMute()?.as_bool()),
            })
        }
    }
    fn set(&self, level: Option<f32>, muted: Option<bool>) -> Result<()> {
        let nobody = std::ptr::null();
        unsafe {
            match (self, level) {
                (Self::Device(v), Some(to)) => v.SetMasterVolumeLevelScalar(to, nobody)?,
                (Self::Session(v), Some(to)) => v.SetMasterVolume(to, nobody)?,
                _ => {}
            }
            match (self, muted) {
                (Self::Device(v), Some(on)) => v.SetMute(on, nobody),
                (Self::Session(v), Some(on)) => v.SetMute(on, nobody),
                _ => Ok(()),
            }
        }
    }
}
/// A volume, whose it is, and how it stands.
struct Found {
    knob: Knob,
    heard: Heard,
    /// The part of the session's name that outlives the program.
    lasting: String,
    /// The process that plays. Zero is the device itself.
    pid: u32,
}
fn device_volume(d: &IMMDevice) -> Option<Found> {
    let volume = unsafe { d.Activate::<IAudioEndpointVolume>(CLSCTX_ALL, None) };
    let knob = Knob::Device(volume.ok()?);
    let (level, muted) = knob.read().ok()?;
    Some(Found {
        knob,
        heard: Heard {
            device: device_id(d)?,
            session: String::new(),
            level,
            muted,
        },
        lasting: String::new(),
        pid: 0,
    })
}
/// The sounds of every process that `whose` takes, on every output.
fn sessions(mut whose: impl FnMut(u32) -> bool) -> Vec<Found> {
    let mut out = vec![];
    each_endpoint(eRender, |d, device| {
        collect_device_sessions(d, "", |_, pid, info, volume| {
            if !whose(pid) {
                return;
            }
            let knob = Knob::Session(volume.clone());
            let name = |name: Result<PWSTR>| name.map(discovery::take).unwrap_or_default();
            let session = name(unsafe { info.GetSessionInstanceIdentifier() });
            let Ok((level, muted)) = knob.read() else {
                return;
            };
            out.push(Found {
                knob,
                heard: Heard {
                    device: device.into(),
                    session,
                    level,
                    muted,
                },
                lasting: name(unsafe { info.GetSessionIdentifier() }),
                pid,
            })
        })
    });
    out
}
fn find(source: &Source) -> std::result::Result<Vec<Found>, Why> {
    let default = |flow| unsafe { devices()?.GetDefaultAudioEndpoint(flow, eConsole) };
    let device = |flow| {
        let found = default(flow).ok().as_ref().and_then(device_volume);
        found.map(|f| vec![f]).ok_or(Why::NoDevice)
    };
    match source {
        Source::Pc => device(eRender),
        Source::Microphone => device(eCapture),
        Source::App(app) => {
            let mut kin = Kin::new(app);
            let found = sessions(|pid| kin.has(pid));
            match found.is_empty() {
                true => Err(Why::Silent),
                false => Ok(found),
            }
        }
    }
}
/// The volumes of a source as they are. Changes nothing.
pub fn read(source: &Source) -> std::result::Result<Vec<Heard>, Why> {
    let _com = Apartment::enter();
    Ok(find(source)?.into_iter().map(|f| f.heard).collect())
}
/// Sets every volume of a source, each from its own level, then finds them
/// again and compares.
pub fn set(source: &Source, want: Want) -> std::result::Result<Change, Why> {
    let _com = Apartment::enter();
    let found = find(source)?;
    turn(found, |now| wanted(want, now), || find(source))
}
/// Puts back what a change found. A session that ended since is known by the
/// part of its name that Windows keeps for the next one.
pub fn put_back(change: &Change) -> std::result::Result<Change, Why> {
    let _com = Apartment::enter();
    let find = || {
        let mut found = vec![];
        for old in change.before.iter().filter(|h| h.session.is_empty()) {
            let device =
                unsafe { devices().and_then(|d| d.GetDevice(&HSTRING::from(&old.device))) };
            found.extend(device.ok().as_ref().and_then(device_volume))
        }
        if change.before.iter().any(|h| !h.session.is_empty()) {
            found.extend(sessions(|_| true));
            found.retain(|f| old(&change.before, f).is_some())
        }
        match found.is_empty() {
            true => Err(Why::Silent),
            false => Ok(found),
        }
    };
    let as_it_was = |f: &Found| {
        let old = old(&change.before, f).unwrap_or(&f.heard);
        (old.level, old.muted)
    };
    turn_each(find()?, as_it_was, find)
}
/// What a volume was before the change that is put back.
fn old<'a>(before: &'a [Heard], f: &Found) -> Option<&'a Heard> {
    let here = || before.iter().filter(|h| h.device == f.heard.device);
    let same = here().find(|h| h.session == f.heard.session);
    same.or_else(|| here().find(|h| !f.lasting.is_empty() && h.session.starts_with(&f.lasting)))
}
fn turn(
    found: Vec<Found>,
    want: impl Fn(&Heard) -> (f32, bool),
    again: impl Fn() -> std::result::Result<Vec<Found>, Why>,
) -> std::result::Result<Change, Why> {
    turn_each(found, |f| want(&f.heard), again)
}
fn turn_each(
    found: Vec<Found>,
    want: impl Fn(&Found) -> (f32, bool),
    again: impl Fn() -> std::result::Result<Vec<Found>, Why>,
) -> std::result::Result<Change, Why> {
    if !found.iter().all(|f| may_touch(f.pid)) {
        return Err(Why::Off);
    }
    let mut meant = vec![];
    let (mut touched, mut refused) = (false, 0);
    for f in &found {
        let (level, muted) = want(f);
        let level = Some(level).filter(|l| *l != f.heard.level);
        let mute = Some(muted).filter(|m| *m != f.heard.muted);
        if level.is_some() || mute.is_some() {
            touched = true;
            refused += usize::from(f.knob.set(level, mute).is_err())
        }
        meant.push(Heard {
            level: level.unwrap_or(f.heard.level),
            muted,
            ..f.heard.clone()
        })
    }
    let before: Vec<Heard> = found.into_iter().map(|f| f.heard).collect();
    if !touched {
        let after = before.clone();
        return Ok(Change { before, after });
    }
    if refused == before.len() {
        return Err(Why::Refused);
    }
    // One that ended meanwhile has nothing left to be wrong. One that began
    // meanwhile was never asked.
    let mut after: Vec<Heard> = again()?.into_iter().map(|f| f.heard).collect();
    let meant = |h: &Heard| {
        let mut all = meant.iter();
        all.find(|m| m.device == h.device && m.session == h.session)
    };
    after.retain(|h| meant(h).is_some());
    if after.is_empty() {
        return Err(Why::Silent);
    }
    let seen = after.iter().all(|h| meant(h).is_some_and(|m| m.reads(h)));
    let change = Change { before, after };
    match seen {
        true => Ok(change),
        false => Err(Why::Unseen(change)),
    }
}

// ---- The first sound of an app ----

/// Rings when an app opens a sound, or when an output comes or goes.
#[implement(IAudioSessionNotification, IMMNotificationClient)]
struct Bell(mpsc::Sender<()>);
impl Bell_Impl {
    fn ring(&self) -> Result<()> {
        let _ = self.0.send(());
        Ok(())
    }
}
impl IAudioSessionNotification_Impl for Bell_Impl {
    fn OnSessionCreated(&self, _: windows::core::Ref<IAudioSessionControl>) -> Result<()> {
        self.ring()
    }
}
impl IMMNotificationClient_Impl for Bell_Impl {
    fn OnDeviceStateChanged(&self, _: &PCWSTR, _: DEVICE_STATE) -> Result<()> {
        self.ring()
    }
    fn OnDeviceAdded(&self, _: &PCWSTR) -> Result<()> {
        Ok(())
    }
    fn OnDeviceRemoved(&self, _: &PCWSTR) -> Result<()> {
        Ok(())
    }
    fn OnDefaultDeviceChanged(&self, _: EDataFlow, _: ERole, _: &PCWSTR) -> Result<()> {
        Ok(())
    }
    fn OnPropertyValueChanged(&self, _: &PCWSTR, _: &PROPERTYKEY) -> Result<()> {
        Ok(())
    }
}
/// Listens for devices that come and go, until it is dropped.
struct Devices {
    all: IMMDeviceEnumerator,
    bell: IMMNotificationClient,
    rung: mpsc::Receiver<()>,
    ring: mpsc::Sender<()>,
}
impl Devices {
    fn listen() -> Option<Self> {
        let (ring, rung) = mpsc::channel();
        let all = devices().ok()?;
        let bell: IMMNotificationClient = Bell(ring.clone()).into();
        unsafe { all.RegisterEndpointNotificationCallback(&bell).ok()? }
        Some(Self {
            all,
            bell,
            rung,
            ring,
        })
    }
}
impl Drop for Devices {
    fn drop(&mut self) {
        unsafe {
            let _ = self.all.UnregisterEndpointNotificationCallback(&self.bell);
        }
    }
}
/// Listens for new sounds on every output there is, until it is dropped.
struct Sounds(Vec<IAudioSessionManager2>, IAudioSessionNotification);
impl Sounds {
    fn listen(devices: &Devices) -> Option<Self> {
        let bell: IAudioSessionNotification = devices.bell.cast().ok()?;
        let mut all = vec![];
        each_endpoint(eRender, |d, _| unsafe {
            let Ok(manager) = d.Activate::<IAudioSessionManager2>(CLSCTX_ALL, None) else {
                return;
            };
            if manager.RegisterSessionNotification(&bell).is_ok() {
                // Windows reports nothing new before it was asked what there is.
                let _ = manager.GetSessionEnumerator().map(|list| list.GetCount());
                all.push(manager)
            }
        });
        Some(Self(all, bell))
    }
}
impl Drop for Sounds {
    fn drop(&mut self) {
        for manager in &self.0 {
            unsafe {
                let _ = manager.UnregisterSessionNotification(&self.1);
            }
        }
    }
}
/// A wish that waits for an app's first sound. Dropping it ends the wait, and
/// nothing is set or told after that.
pub struct Pending {
    over: Arc<AtomicBool>,
    ring: mpsc::Sender<()>,
}
impl Drop for Pending {
    fn drop(&mut self) {
        self.over.store(true, Ordering::Release);
        let _ = self.ring.send(());
    }
}
/// Sets an app's volume when it first makes a sound, within `limit` and never
/// later than `FIRST_SOUND`. `tell` hears what came of it, on the thread that
/// waited: `Silent` where no sound came.
pub fn when_heard(
    app: AppId,
    want: Want,
    limit: Duration,
    tell: impl FnOnce(std::result::Result<Change, Why>) + Send + 'static,
) -> std::result::Result<Pending, Why> {
    #[cfg(test)]
    let may = OURS.lock().is_ok_and(|ours| !ours.is_empty());
    #[cfg(not(test))]
    let may = false;
    if !may && !hardware::armed() {
        return Err(Why::Off);
    }
    let end = Instant::now() + limit.min(FIRST_SOUND);
    let over = Arc::new(AtomicBool::new(false));
    let (ready, ring) = mpsc::channel();
    let ended = over.clone();
    let wait = move || {
        // Windows tells of new sounds only a thread without a window.
        let com = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) }.is_ok();
        if let Some(devices) = Devices::listen() {
            let _ = ready.send(devices.ring.clone());
            let came = first_sound(&Source::App(app), want, end, &ended, &devices);
            drop(devices);
            if let Some(came) = came.filter(|_| !ended.load(Ordering::Acquire)) {
                tell(came)
            }
        }
        if com {
            unsafe { CoUninitialize() }
        }
    };
    let thread = std::thread::Builder::new().name("first sound".into());
    thread.spawn(wait).map_err(|_| Why::Refused)?;
    // The thread hands over its bell once it listens, or ends without one.
    let ring = ring.recv().map_err(|_| Why::NoDevice)?;
    Ok(Pending { over, ring })
}
fn first_sound(
    source: &Source,
    want: Want,
    end: Instant,
    over: &AtomicBool,
    devices: &Devices,
) -> Option<std::result::Result<Change, Why>> {
    loop {
        // Made anew at each ring, for an output that came is not in the old.
        let sounds = Sounds::listen(devices)?;
        if over.load(Ordering::Acquire) {
            return None;
        }
        match set(source, want) {
            Err(Why::Silent) => {}
            came => return Some(came),
        }
        let left = end.saturating_duration_since(Instant::now());
        if left.is_zero() || devices.rung.recv_timeout(left).is_err() {
            return Some(Err(Why::Silent));
        }
        // One act of Windows rings several times.
        while devices.rung.try_recv().is_ok() {}
        drop(sounds)
    }
}

// ---- Which device ----

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Flow {
    Output,
    Input,
}
impl Flow {
    fn raw(self) -> EDataFlow {
        match self {
            Self::Output => eRender,
            Self::Input => eCapture,
        }
    }
}
/// What Windows keeps a device for: its own sounds, music, and calls.
const ROLES: [ERole; 3] = [eConsole, eMultimedia, eCommunications];
/// The device of each role, in the order of `ROLES`.
pub type Roles = [Option<String>; 3];
/// A change of device. A role that stayed is `None` in `before`.
#[derive(Clone, Debug, PartialEq)]
pub struct Moved {
    pub flow: Flow,
    pub before: Roles,
    pub after: Roles,
}
impl Moved {
    /// It was so already, and nothing was set.
    pub fn nothing(&self) -> bool {
        self.before.iter().all(Option::is_none)
    }
}
pub fn roles(flow: Flow) -> Roles {
    let _com = Apartment::enter();
    let all = devices().ok();
    ROLES.map(|role| unsafe {
        let d = all.as_ref()?.GetDefaultAudioEndpoint(flow.raw(), role);
        device_id(&d.ok()?)
    })
}
/// Which roles go to a new device. Calls go along only where they had no
/// device of their own: who chose a headset for them keeps it.
fn moves(old: &Roles, to: &str) -> [bool; 3] {
    let elsewhere = |role: &Option<String>| role.as_deref() != Some(to);
    let [console, music, calls] = old;
    [
        elsewhere(console),
        elsewhere(music),
        elsewhere(calls) && calls == console,
    ]
}
/// CPolicyConfigClient and IPolicyConfig, the interface the Windows sound
/// page uses to choose the default device. Neither is documented.
const POLICY_CONFIG: GUID = GUID::from_u128(0x870af99c_171d_4f9e_af0d_e63df40c2bc9);
const IPOLICY_CONFIG: GUID = GUID::from_u128(0xf8679f50_850a_41cf_9c72_430f290290c8);
/// Slot of SetDefaultEndpoint: IUnknown's three, then GetMixFormat,
/// GetDeviceFormat, ResetDeviceFormat, SetDeviceFormat, GetProcessingPeriod,
/// SetProcessingPeriod, GetShareMode, SetShareMode, GetPropertyValue and
/// SetPropertyValue.
const SET_DEFAULT_ENDPOINT: usize = 13;
struct Policy(IUnknown);
impl Policy {
    /// `None` where this Windows does not know the interface by its number.
    /// Its table is then never touched.
    fn ask(number: &GUID) -> Option<Self> {
        unsafe {
            let client: IUnknown = CoCreateInstance(&POLICY_CONFIG, None, CLSCTX_ALL).ok()?;
            let mut raw = std::ptr::null_mut();
            client.query(number, &mut raw).ok().ok()?;
            // Owned from here on, so it is released however this ends.
            (!raw.is_null()).then(|| Self(IUnknown::from_raw(raw)))
        }
    }
    fn set(&self, id: &str, role: ERole) -> Result<()> {
        type Set = unsafe extern "system" fn(*mut core::ffi::c_void, PCWSTR, i32) -> HRESULT;
        let id = HSTRING::from(id);
        // The interface answered to its number, so its table has this slot.
        unsafe {
            let raw = self.0.as_raw();
            let table = *(raw as *const *const usize);
            let set: Set = std::mem::transmute(*table.add(SET_DEFAULT_ENDPOINT));
            set(raw, PCWSTR(id.as_ptr()), role.0).ok()
        }
    }
}
/// Makes a device the one sound goes to, or comes from. Only the roles that
/// the old one had move.
pub fn set_device(flow: Flow, id: &str) -> std::result::Result<Moved, Why> {
    let _com = Apartment::enter();
    if !hardware::armed() {
        return Err(Why::Off);
    }
    let mut there = false;
    each_endpoint(flow.raw(), |_, known| there |= known == id);
    if !there {
        return Err(Why::NoDevice);
    }
    let old = roles(flow);
    let moves = moves(&old, id);
    let to = [0, 1, 2].map(|i| moves[i].then(|| id.to_owned()));
    let before = [0, 1, 2].map(|i| old[i].clone().filter(|_| moves[i]));
    point(flow, &to, &before)
}
/// Gives each role back the device it had.
pub fn put_back_device(moved: &Moved) -> std::result::Result<Moved, Why> {
    let _com = Apartment::enter();
    if !hardware::armed() {
        return Err(Why::Off);
    }
    let now = roles(moved.flow);
    let before = [0, 1, 2].map(|i| now[i].clone().filter(|_| moved.before[i].is_some()));
    point(moved.flow, &moved.before, &before)
}
/// Points each role that has a device in `to` at it, and reads all of them
/// back. Where one fails, the others return to `before`.
fn point(flow: Flow, to: &Roles, before: &Roles) -> std::result::Result<Moved, Why> {
    let moved = |after| Moved {
        flow,
        before: before.clone(),
        after,
    };
    if to.iter().all(Option::is_none) {
        return Ok(moved(roles(flow)));
    }
    let policy = Policy::ask(&IPOLICY_CONFIG).ok_or(Why::Refused)?;
    let give = |to: &Roles| {
        let mut each = ROLES.into_iter().zip(to);
        each.all(|(role, id)| id.as_ref().is_none_or(|id| policy.set(id, role).is_ok()))
    };
    let there = |now: &Roles| {
        to.iter()
            .zip(now)
            .all(|(to, now)| to.is_none() || to == now)
    };
    if give(to) {
        // Windows has it at once. A driver may take a moment, never long.
        for pause in [0, 10, 20, 40, 80] {
            std::thread::sleep(Duration::from_millis(pause));
            let now = roles(flow);
            if there(&now) {
                return Ok(moved(now));
            }
        }
    }
    give(before);
    Err(Why::Refused)
}

// ---- Headphones over Bluetooth ----

/// A headset or a speaker that is paired with this PC.
#[derive(Clone, Debug, PartialEq)]
pub struct Headset {
    /// The number Windows gives the whole device, in all its parts.
    pub id: String,
    pub name: String,
    pub connected: bool,
}
/// One part of a paired device: an output or a microphone, and the driver
/// that can call it.
struct Part {
    device: IMMDevice,
    flow: Flow,
    headset: String,
    driver: String,
}
fn property(d: &IMMDevice, key: &PROPERTYKEY) -> String {
    unsafe {
        let store = d.OpenPropertyStore(STGM_READ);
        let Ok(mut v) = store.and_then(|s| s.GetValue(key)) else {
            return String::new();
        };
        let text = PropVariantToStringAlloc(&v).map(discovery::take);
        let _ = PropVariantClear(&mut v);
        text.unwrap_or_default()
    }
}
/// The driver at the other end of an endpoint.
fn driver(d: &IMMDevice) -> Option<String> {
    unsafe {
        let endpoint = d.Activate::<IDeviceTopology>(CLSCTX_ALL, None).ok()?;
        let far = endpoint.GetConnector(0).ok()?.GetConnectedTo().ok()?;
        let part = far.cast::<IPart>().ok()?;
        Some(discovery::take(
            part.GetTopologyObject().ok()?.GetDeviceId().ok()?,
        ))
    }
}
/// Music and calls come by drivers of different names that begin alike.
fn bluetooth(driver: &str) -> bool {
    driver.to_lowercase().starts_with(r"{2}.\\?\bth")
}
fn parts(which: impl Fn(&str) -> bool) -> Vec<Part> {
    let mut out = vec![];
    // One that is switched off or out of reach counts as unplugged. One the
    // person disabled is left alone.
    let state = DEVICE_STATE(DEVICE_STATEMASK_ALL & !DEVICE_STATE_DISABLED.0);
    for flow in [Flow::Output, Flow::Input] {
        unsafe {
            let Ok(list) = devices().and_then(|all| all.EnumAudioEndpoints(flow.raw(), state))
            else {
                continue;
            };
            for i in 0..list.GetCount().unwrap_or(0) {
                let Ok(device) = list.Item(i) else { continue };
                let Some(driver) = driver(&device).filter(|d| which(d)) else {
                    continue;
                };
                let headset = property(&device, &PKEY_Device_ContainerId);
                if !headset.is_empty() {
                    out.push(Part {
                        device,
                        flow,
                        headset,
                        driver,
                    })
                }
            }
        }
    }
    out
}
impl Part {
    fn active(&self) -> bool {
        unsafe { self.device.GetState() == Ok(DEVICE_STATE_ACTIVE) }
    }
    /// Asks the driver to call the device, or to let it go. A yes means only
    /// that it tries.
    fn request(&self, connect: bool) -> Result<()> {
        let what = match connect {
            true => KSPROPERTY_ONESHOT_RECONNECT,
            false => KSPROPERTY_ONESHOT_DISCONNECT,
        };
        let request = KSIDENTIFIER {
            Anonymous: KSIDENTIFIER_0 {
                Anonymous: KSIDENTIFIER_0_0 {
                    Set: KSPROPSETID_BtAudio,
                    Id: what.0 as u32,
                    Flags: KSPROPERTY_TYPE_GET,
                },
            },
        };
        let size = size_of::<KSIDENTIFIER>() as u32;
        let control = self.control()?;
        unsafe { control.KsProperty(&request, size, std::ptr::null_mut(), 0, &mut 0) }
    }
    fn control(&self) -> Result<IKsControl> {
        unsafe {
            let driver = devices()?.GetDevice(&HSTRING::from(&self.driver))?;
            driver.Activate(CLSCTX_ALL, None)
        }
    }
}
/// The name of the device in the name of one of its parts. Older drivers say
/// what the part is for behind it.
fn headset_name(part: &str) -> &str {
    let part = part.trim();
    [" Hands-Free AG Audio", " Hands-Free", " Stereo", " Avrcp"]
        .iter()
        .find_map(|end| part.strip_suffix(end))
        .unwrap_or(part)
}
/// Paired headphones, headsets and speakers, connected or not.
pub fn headsets() -> Vec<Headset> {
    let _com = Apartment::enter();
    let parts = parts(bluetooth);
    let mut out: Vec<Headset> = vec![];
    for part in &parts {
        if out.iter().any(|h| h.id == part.headset) {
            continue;
        }
        let mut name = property(&part.device, &PKEY_DeviceInterface_FriendlyName);
        if name.is_empty() {
            name = device_name(&part.device)
        }
        let whole = parts.iter().filter(|p| p.headset == part.headset);
        out.push(Headset {
            name: headset_name(&name).into(),
            id: part.headset.clone(),
            connected: stands(whole.map(|p| (p.flow, p.active())), true),
        })
    }
    out
}
/// Whether a device is there, or gone, by which of its parts are active. Its
/// microphone alone is not enough where there is something to hear with, and
/// it is gone only when all of it is.
fn stands(parts: impl Iterator<Item = (Flow, bool)>, connected: bool) -> bool {
    let (mut heard, mut some, mut output) = (false, false, false);
    for (flow, active) in parts {
        output |= flow == Flow::Output;
        heard |= flow == Flow::Output && active;
        some |= active
    }
    match connected {
        true => heard || (some && !output),
        false => !some,
    }
}
/// Connects headphones or lets them go, and waits until Windows says they are
/// there or gone. `Ok(false)` means it was so before.
pub fn connect(
    id: &str,
    connect: bool,
    stopped: &dyn Fn() -> bool,
) -> std::result::Result<bool, Why> {
    let _com = Apartment::enter();
    if !hardware::armed() {
        return Err(Why::Off);
    }
    let mut parts = parts(bluetooth);
    parts.retain(|p| p.headset == id);
    if parts.is_empty() {
        return Err(Why::NoDevice);
    }
    let there = || stands(parts.iter().map(|p| (p.flow, p.active())), connect);
    if there() {
        return Ok(false);
    }
    let devices = Devices::listen().ok_or(Why::NoDevice)?;
    // Music and calls have a driver each. One of them is enough to try.
    let asked = parts.iter().filter(|p| p.request(connect).is_ok()).count();
    if asked == 0 {
        return Err(Why::Refused);
    }
    wait_until(there, HEADPHONES, stopped, &devices.rung).map(|()| true)
}
/// Looks again at each ring, and in between often enough to stop at once.
fn wait_until(
    there: impl Fn() -> bool,
    limit: Duration,
    stopped: &dyn Fn() -> bool,
    rung: &mpsc::Receiver<()>,
) -> std::result::Result<(), Why> {
    let end = Instant::now() + limit;
    loop {
        if there() {
            return Ok(());
        }
        if stopped() {
            return Err(Why::Stopped);
        }
        let left = end.saturating_duration_since(Instant::now());
        if left.is_zero() {
            return Err(Why::Late);
        }
        let _ = rung.recv_timeout(left.min(LOOK));
    }
}

#[cfg(test)]
mod tests;
