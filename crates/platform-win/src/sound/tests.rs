//! What plays here is a copy of this test program that opens silent sounds.
//! No sound of another program is ever set: `may_touch` knows only processes
//! a test started.
use super::*;
use std::{
    fs,
    io::{BufRead, BufReader, Write},
    process::{Child, ChildStdout, Command, Stdio},
};

const PLAYER: &str = "sound::tests::a_silent_player";
/// A folder of this test's own with copies of the test program in it.
struct Folder(PathBuf);
impl Folder {
    fn new(name: &str) -> Self {
        let own = format!("sable-sound-{}-{name}", std::process::id());
        let folder = std::env::temp_dir().join(own);
        fs::create_dir_all(&folder).unwrap();
        Self(folder)
    }
    fn program(&self, name: &str) -> PathBuf {
        let to = self.0.join(name);
        fs::create_dir_all(to.parent().unwrap()).unwrap();
        fs::copy(std::env::current_exe().unwrap(), &to).unwrap();
        to
    }
}
impl Drop for Folder {
    fn drop(&mut self) {
        // A program that just ended is let go a moment later.
        for _ in 0..40 {
            if fs::remove_dir_all(&self.0).is_ok() {
                return;
            }
            std::thread::sleep(Duration::from_millis(50))
        }
    }
}
/// One run of the silent player. It ends with this value, or with the test.
struct Silent {
    child: Child,
    said: BufReader<ChildStdout>,
    ours: Vec<u32>,
}
fn player_at(exe: &Path) -> Command {
    let mut command = Command::new(exe);
    command
        .args([PLAYER, "--exact", "--ignored", "--nocapture"])
        .env("SABLE_SILENT", "1")
        .stdin(Stdio::piped())
        .stderr(Stdio::null());
    command
}
impl Silent {
    fn start(exe: &Path) -> Self {
        let mut child = player_at(exe).stdout(Stdio::piped()).spawn().unwrap();
        let said = BufReader::new(child.stdout.take().unwrap());
        let mut this = Self {
            child,
            said,
            ours: vec![],
        };
        this.hear("ready");
        this
    }
    /// Lets this test change what the process plays.
    fn mine(mut self, pid: u32) -> Self {
        OURS.lock().unwrap().push(pid);
        self.ours.push(pid);
        self
    }
    fn hear(&mut self, word: &str) -> String {
        let mut line = String::new();
        while self.said.read_line(&mut line).unwrap() > 0 {
            if let Some(at) = line.find(word) {
                return line[at + word.len()..].trim().into();
            }
            line.clear()
        }
        panic!("the player ended before it said {word}")
    }
    fn say(&mut self, line: &str) {
        writeln!(self.child.stdin.as_mut().unwrap(), "{line}").unwrap()
    }
    fn play(&mut self, sounds: usize) {
        self.say(&format!("play {sounds}"));
        self.hear("playing");
    }
    /// Has the player start another program, and gives its number.
    fn helper(&mut self, exe: &Path) -> u32 {
        self.say(&format!("start {}", exe.display()));
        self.hear("started").parse().unwrap()
    }
}
impl Drop for Silent {
    fn drop(&mut self) {
        // It ends when nobody speaks to it any more, and its helper with it.
        drop(self.child.stdin.take());
        let _ = self.child.wait();
        if let Ok(mut ours) = OURS.lock() {
            ours.retain(|pid| !self.ours.contains(pid))
        }
    }
}
/// Opens sounds without a sound in them, which Windows is told not to keep.
fn silent_sounds(count: usize) -> Result<Vec<(IAudioClient, IAudioRenderClient)>> {
    let mut all = vec![];
    unsafe {
        let device = devices()?.GetDefaultAudioEndpoint(eRender, eConsole)?;
        for i in 0..count {
            let client: IAudioClient = device.Activate(CLSCTX_ALL, None)?;
            let format = client.GetMixFormat()?;
            let own = GUID::from_u128(0x5ab1e001_0000_4000_8000_000000000000 + i as u128);
            let second = 10_000_000;
            client.Initialize(
                AUDCLNT_SHAREMODE_SHARED,
                AUDCLNT_STREAMFLAGS_NOPERSIST,
                second,
                0,
                format,
                Some(&own),
            )?;
            CoTaskMemFree(Some(format.cast()));
            let out: IAudioRenderClient = client.GetService()?;
            let frames = client.GetBufferSize()?;
            out.GetBuffer(frames)?;
            out.ReleaseBuffer(frames, AUDCLNT_BUFFERFLAGS_SILENT.0 as u32)?;
            client.Start()?;
            all.push((client, out))
        }
    }
    Ok(all)
}
#[test]
#[ignore = "The other half of the tests here: they start it"]
fn a_silent_player() {
    if std::env::var_os("SABLE_SILENT").is_none() {
        return;
    }
    let _com = Apartment::enter();
    let (mut sounds, mut helper) = (vec![], None);
    println!("ready");
    for line in std::io::stdin().lines().map_while(std::io::Result::ok) {
        match line.split_once(' ') {
            Some(("play", count)) => {
                sounds.extend(silent_sounds(count.parse().unwrap()).unwrap());
                println!("playing")
            }
            Some(("start", exe)) => {
                let mut child = player_at(Path::new(exe))
                    .stdout(Stdio::null())
                    .spawn()
                    .unwrap();
                writeln!(child.stdin.as_mut().unwrap(), "play 1").unwrap();
                println!("started {}", child.id());
                helper = Some(child)
            }
            _ => break,
        }
    }
    if let Some(mut helper) = helper {
        drop(helper.stdin.take());
        let _ = helper.wait();
    }
}
fn no_output() -> bool {
    let _com = Apartment::enter();
    find(&Source::Pc).is_err()
}
fn app(exe: &Path) -> AppId {
    AppId {
        name: "Player".into(),
        family: None,
        exe: exe.into(),
    }
}
fn levels(heard: &[Heard]) -> Vec<u8> {
    let mut all: Vec<u8> = heard.iter().map(Heard::percent).collect();
    all.sort_unstable();
    all
}
/// Looks until the sounds of an app are there: a helper starts on its own time.
fn heard(source: &Source, count: usize) -> Vec<Heard> {
    let end = Instant::now() + Duration::from_secs(20);
    loop {
        match read(source) {
            Ok(all) if all.len() == count => return all,
            other if Instant::now() > end => {
                panic!("{count} sounds, not {:?}", other.map(|v| v.len()))
            }
            _ => std::thread::sleep(Duration::from_millis(20)),
        }
    }
}

fn at(percent: u8, muted: bool) -> Heard {
    Heard {
        device: "d".into(),
        session: "s".into(),
        level: f32::from(percent) / 100.,
        muted,
    }
}
/// Nobody who says "quieter" ends in silence, and small steps stay small where
/// the level is low already.
#[test]
fn quieter_never_ends_in_silence() {
    let to = |want, now| (wanted(want, &at(now, false)).0 * 100.).round() as u8;
    for (want, now, then) in [
        (Want::By(-10), 50, 40),
        (Want::By(-10), 20, 10),
        // Under 20 a step is 5.
        (Want::By(-10), 19, 14),
        (Want::By(-10), 12, 7),
        (Want::By(-3), 12, 9),
        // The way down stops at 5, then at 1.
        (Want::By(-25), 22, 5),
        (Want::By(-10), 7, 5),
        (Want::By(-10), 5, 1),
        (Want::By(-10), 1, 1),
        (Want::By(-10), 0, 0),
        (Want::Of(50), 60, 30),
        (Want::Of(50), 8, 5),
        (Want::Of(0), 60, 5),
        (Want::Of(200), 30, 60),
        (Want::Of(200), 70, 100),
        (Want::By(10), 15, 25),
        (Want::By(10), 96, 100),
        // Said in so many words, silence is silence.
        (Want::To(0), 60, 0),
        (Want::To(255), 60, 100),
    ] {
        assert_eq!(to(want, now), then, "{want:?} at {now}")
    }
    for now in 0..=100 {
        for by in i8::MIN..0 {
            assert!(to(Want::By(by), now) >= now.min(1), "{by} at {now}")
        }
    }
}
/// A level that is there already stays to the last digit, so a wish that
/// changes nothing sets nothing.
#[test]
fn a_mute_ends_with_louder_and_stays_with_quieter() {
    let muted = |want, now| wanted(want, &at(now, true)).1;
    assert!(muted(Want::By(-10), 50) && muted(Want::To(0), 50) && muted(Want::Of(50), 50));
    assert!(!muted(Want::By(10), 50) && !muted(Want::Of(200), 50) && !muted(Want::By(5), 100));
    // "Set it to 30" is asked for to be heard at 30, from wherever it stood.
    assert!(!muted(Want::To(20), 50) && !muted(Want::To(50), 50));
    assert!(!muted(Want::Mute(false), 50));
    assert_eq!(wanted(Want::Mute(true), &at(37, false)), (0.37, true));
    let mut odd = at(50, false);
    odd.level = 0.5012;
    assert_eq!(wanted(Want::To(50), &odd).0, 0.5012);
}

const APPLE: &str = "AppleInc.AppleMusicWin_nzyj5cx40ttqa";
fn plays(exe: &str, family: &str) -> Player {
    Player {
        exe: plain(Path::new(exe)),
        family: family.into(),
    }
}
/// The sound of Apple Music comes from another program of its package. Its own
/// name on a program from anywhere else is not enough.
#[test]
fn an_app_is_known_by_package_path_and_child() {
    let music = AppId::of(&Application {
        name: "Apple Music".into(),
        aumid: format!("{}!App", APPLE.to_lowercase()),
        ..Default::default()
    });
    let store = r"C:\Program Files\WindowsApps\Apple\";
    assert!(itself(
        &music,
        &plays(&format!("{store}AMPLibraryAgent.exe"), APPLE)
    ));
    assert!(!itself(&music, &plays(r"C:\x\AppleMusic.exe", "")));

    let chat = AppId::of(&Application {
        name: "Chat".into(),
        target: r"C:\Users\me\AppData\Local\Chat\Update.exe".into(),
        args: "--processStart Chat.exe".into(),
        ..Default::default()
    });
    let local = r"C:\Users\me\AppData\Local\Chat";
    // An update moves the program to a folder with another number.
    assert!(itself(
        &chat,
        &plays(&format!(r"{local}\app-1.0.9\Chat.exe"), "")
    ));
    assert!(itself(
        &chat,
        &plays(&format!(r"\\?\{local}\app-2.10.0\chat.EXE"), "")
    ));
    assert!(!itself(&chat, &plays(r"C:\Other\Chat.exe", "")));

    // What it started counts where it is a part of it.
    assert!(helps(
        &chat,
        &plays(&format!(r"{local}\app-1.0.9\bin\voice.exe"), "")
    ));
    assert!(helps(&chat, &plays(r"C:\Edge\msedgewebview2.exe", "")));
    assert!(!helps(&chat, &plays(r"C:\Browser\browser.exe", "")));
    let shop = app(Path::new(r"C:\Steam\steam.exe"));
    assert!(helps(
        &shop,
        &plays(r"C:\Steam\bin\cef\steamwebhelper.exe", "")
    ));
    assert!(!helps(
        &shop,
        &plays(r"C:\Steam\steamapps\common\Game\game.exe", "")
    ));
    // Everything a person opens is a child of the Explorer.
    let explorer = app(Path::new(r"C:\Windows\explorer.exe"));
    assert!(!helps(
        &explorer,
        &plays(r"C:\Windows\System32\player.exe", "")
    ));
    // Without a program and a package there is nothing to go by.
    assert!(
        !itself(&AppId::default(), &plays("", "")) && !helps(&AppId::default(), &plays("", ""))
    );
}
/// The name in a media session leads to the same app as its sound.
#[test]
fn a_player_is_known_by_the_name_it_gives() {
    let listed = |name: &str, exe: &str, aumid: &str| Application {
        name: name.into(),
        executable: exe.into(),
        aumid: aumid.into(),
        ..Default::default()
    };
    let apps = [
        listed("Apple Music", "", &format!("{}!app", APPLE.to_lowercase())),
        listed("Vivaldi", r"c:\v\vivaldi.exe", ""),
        listed("Microsoft Edge", r"c:\e\msedge.exe", ""),
        listed("Firefox", r"c:\f\firefox.exe", ""),
        listed("Spotify", r"c:\s\spotify.exe", ""),
    ];
    for (source, name) in [
        (format!("{APPLE}!App").as_str(), "Apple Music"),
        ("Vivaldi.CEWBH2SCDJF6V3ZYPKQ1RMVGLE", "Vivaldi"),
        ("MSEdge", "Microsoft Edge"),
        ("308046B0AF4A39CB", "Firefox"),
        ("Spotify.exe", "Spotify"),
    ] {
        assert_eq!(AppId::of_player(source, &apps).name, name, "{source}")
    }
    // One that no list holds: its package, or its program by name alone.
    let other = AppId::of_player("Some.Player_abc!App", &apps);
    assert_eq!(other.family.as_deref(), Some("Some.Player_abc"));
    let other = AppId::of_player("foobar2000.exe", &apps);
    assert!(itself(&other, &plays(r"D:\portable\foobar2000.exe", "")));
    assert!(other.plays_as("foobar2000.exe") && !other.plays_as("Spotify.exe"));
    assert!(!AppId::default().plays_as(""));
}
/// Music moves, calls stay on the device that was chosen for them.
#[test]
fn a_new_output_leaves_the_device_for_calls() {
    let roles = |a: &str, b: &str, c: &str| [a, b, c].map(|id| Some(id.to_owned()));
    assert_eq!(
        moves(&roles("tv", "tv", "headset"), "desk"),
        [true, true, false]
    );
    assert_eq!(moves(&roles("tv", "tv", "tv"), "desk"), [true, true, true]);
    assert_eq!(
        moves(&roles("tv", "tv", "headset"), "headset"),
        [true, true, false]
    );
    assert_eq!(moves(&roles("tv", "tv", "headset"), "tv"), [false; 3]);
    assert_eq!(moves(&[None, None, None], "desk"), [true; 3]);
    assert_eq!(
        moves(&[Some("tv".into()), Some("tv".into()), None], "desk"),
        [true, true, false]
    );
}
/// The table of the undocumented interface is read only after it answered to
/// its number. Asking changes nothing.
#[test]
fn an_interface_that_is_refused_is_not_called() {
    let _com = Apartment::enter();
    assert!(Policy::ask(&GUID::from_u128(0x5ab1e001_dead_4000_8000_000000000000)).is_none());
    assert!(Policy::ask(&IPOLICY_CONFIG).is_some());
}
#[test]
fn headphones_are_named_without_their_part() {
    for part in [
        "WH-1 Stereo",
        "WH-1 Hands-Free AG Audio",
        " WH-1 ",
        "WH-1 Hands-Free",
    ] {
        assert_eq!(headset_name(part), "WH-1")
    }
    assert_eq!(headset_name("Stereo"), "Stereo");
    // Reading them opens nothing and calls nobody.
    assert!(headsets().iter().all(|h| !h.id.is_empty()));
}
/// Success is a device that can be heard, not a driver that said yes.
#[test]
fn headphones_are_there_when_they_can_be_heard() {
    use Flow::{Input, Output};
    let stands = |parts: &[(Flow, bool)], on| stands(parts.iter().copied(), on);
    let only_calls = [(Output, false), (Input, true)];
    assert!(!stands(&only_calls, true) && !stands(&only_calls, false));
    assert!(stands(
        &[(Output, false), (Output, true), (Input, false)],
        true
    ));
    assert!(stands(&[(Input, true)], true));
    assert!(stands(&[(Output, false), (Input, false)], false));
    assert!(!stands(&[(Output, false), (Input, false)], true));
}
/// The way from a device to its driver, walked with the devices of this PC up
/// to the door that takes the request. Nothing is asked of any of them.
#[test]
fn every_device_leads_to_its_driver() {
    let _com = Apartment::enter();
    for part in parts(|_| true) {
        assert!(part.driver.starts_with(r"{2}.\\?\"), "no driver's address");
        assert!(part.headset.starts_with('{') && part.headset.ends_with('}'));
        assert!(!part.active() || part.control().is_ok());
    }
    assert!(bluetooth(r"{2}.\\?\bthenum#{0000110b}_x") && bluetooth(r"{2}.\\?\BTHHFENUM#x"));
    assert!(!bluetooth(r"{2}.\\?\usb#vid_bth") && !bluetooth(""));
}
/// A test process is never armed. Each door that changes the PC is tried with
/// a wish that would change nothing if it stood open.
#[test]
fn nothing_changes_unarmed() {
    assert!(!hardware::armed());
    let still = Want::By(0);
    for source in [Source::Pc, Source::Microphone] {
        if let Ok(before) = read(&source) {
            assert_eq!(set(&source, still), Err(Why::Off));
            let after = before.clone();
            let change = Change { before, after };
            assert_eq!(put_back(&change), Err(Why::Off));
            assert_eq!(read(&source), Ok(change.before))
        }
    }
    for flow in [Flow::Output, Flow::Input] {
        let now = roles(flow);
        let id = now[0].clone().unwrap_or_default();
        assert_eq!(set_device(flow, &id), Err(Why::Off));
        let still = Moved {
            flow,
            before: [None, None, None],
            after: now.clone(),
        };
        assert_eq!(put_back_device(&still), Err(Why::Off));
        assert_eq!(roles(flow), now)
    }
    assert_eq!(connect("", true, &|| false), Err(Why::Off));
}
/// A sound of a program this test did not claim is left alone, though it is
/// found.
#[test]
fn a_foreign_sound_is_not_touched() {
    if no_output() {
        return;
    }
    let folder = Folder::new("foreign");
    let exe = folder.program("app.exe");
    let mut other = Silent::start(&exe);
    other.play(1);
    let source = Source::App(app(&exe));
    let before = heard(&source, 1);
    assert_eq!(set(&source, Want::To(20)), Err(Why::Off));
    let of = |level| Heard {
        level,
        ..before[0].clone()
    };
    let change = Change {
        before: vec![of(0.4)],
        after: vec![of(0.8)],
    };
    assert_eq!(put_back(&change), Err(Why::Off));
    assert_eq!(read(&source), Ok(before))
}
/// An app with two sounds at different levels: each moves from its own, both
/// are read back, and both return to where they were.
#[test]
fn every_sound_of_an_app_follows() {
    if no_output() {
        return;
    }
    let folder = Folder::new("two");
    let exe = folder.program("app.exe");
    let source = Source::App(app(&exe));
    let player = Silent::start(&exe);
    let pid = player.child.id();
    let mut player = player.mine(pid);
    assert_eq!(read(&source), Err(Why::Silent));
    assert_eq!(set(&source, Want::To(20)), Err(Why::Silent));
    player.play(2);
    heard(&source, 2);
    {
        let _com = Apartment::enter();
        let two = sessions(|p| p == pid);
        two[0].knob.set(Some(0.8), None).unwrap();
        two[1].knob.set(Some(0.4), None).unwrap();
    }
    let down = set(&source, Want::By(-10)).unwrap();
    assert_eq!(levels(&down.before), [40, 80]);
    assert_eq!(levels(&down.after), [30, 70]);
    assert_eq!(
        (down.percent(), down.muted(), down.nothing()),
        (70, false, false)
    );
    let back = put_back(&down).unwrap();
    assert_eq!(levels(&back.after), [40, 80]);
    let half = set(&source, Want::Of(50)).unwrap();
    assert_eq!(levels(&half.after), [20, 40]);
    let muted = set(&source, Want::Mute(true)).unwrap();
    assert!(muted.muted() && levels(&muted.after) == [20, 40]);
    // Louder is heard again, and the way back is into silence.
    let loud = set(&source, Want::To(50)).unwrap();
    assert!(!loud.muted() && levels(&loud.after) == [50, 50]);
    assert!(put_back(&loud).unwrap().muted());
    assert!(set(&source, Want::Mute(true)).unwrap().nothing());
    assert_eq!(levels(&read(&source).unwrap()), [20, 40]);
    // An app that ended has nothing to put back.
    drop(player);
    assert_eq!(put_back(&loud), Err(Why::Silent));
}
/// Windows took the level and something else moved it at once. What is told is
/// what is read, never what was sent.
#[test]
fn a_level_that_does_not_stay_is_not_called_done() {
    if no_output() {
        return;
    }
    let folder = Folder::new("odd");
    let exe = folder.program("app.exe");
    let player = Silent::start(&exe);
    let pid = player.child.id();
    let mut player = player.mine(pid);
    player.play(1);
    heard(&Source::App(app(&exe)), 1);
    let _com = Apartment::enter();
    let mine = || sessions(|p| p == pid);
    let other_hand = || {
        for f in mine() {
            f.knob.set(Some(0.77), None).unwrap()
        }
        Ok(mine())
    };
    match turn(mine(), |_| (0.3, false), other_hand) {
        Err(Why::Unseen(change)) => assert_eq!(change.percent(), 77),
        other => panic!("{other:?}"),
    }
    let ended = || Ok(vec![]);
    assert_eq!(turn(mine(), |_| (0.3, false), ended), Err(Why::Silent));
}
/// A second run of the program takes the place of the first, by the part of
/// the name that Windows keeps.
#[test]
fn the_way_back_outlives_the_program() {
    if no_output() {
        return;
    }
    let folder = Folder::new("again");
    let exe = folder.program("app.exe");
    let source = Source::App(app(&exe));
    let play = || {
        let player = Silent::start(&exe);
        let pid = player.child.id();
        let mut player = player.mine(pid);
        player.play(1);
        heard(&source, 1);
        player
    };
    let first = play();
    let change = set(&source, Want::To(35)).unwrap();
    drop(first);
    let _second = play();
    set(&source, Want::To(60)).unwrap();
    let back = put_back(&change).unwrap();
    assert_eq!(levels(&back.after), levels(&change.before));
}
/// What plays may be a helper the app started from its own folder. A program
/// from elsewhere that it started is an app of its own.
#[test]
fn a_helper_plays_for_its_app() {
    if no_output() {
        return;
    }
    let folder = Folder::new("helper");
    let exe = folder.program(r"app\app.exe");
    let part = folder.program(r"app\bin\engine.exe");
    let browser = folder.program(r"browser\browser.exe");
    let source = Source::App(app(&exe));
    let mut main = Silent::start(&exe);
    let engine = main.helper(&part);
    let mut main = main.mine(engine);
    heard(&source, 1);
    let quiet = set(&source, Want::To(25)).unwrap();
    assert_eq!(levels(&quiet.after), [25]);
    main.play(1);
    heard(&source, 2);
    drop(main);

    let mut main = Silent::start(&exe);
    main.helper(&browser);
    heard(&Source::App(app(&browser)), 1);
    assert_eq!(read(&source), Err(Why::Silent));
}
/// The wish waits for the first sound and is carried out on it, once.
#[test]
fn a_silent_app_is_set_at_its_first_sound() {
    if no_output() {
        return;
    }
    let folder = Folder::new("first");
    let exe = folder.program("app.exe");
    let player = Silent::start(&exe);
    let pid = player.child.id();
    let mut player = player.mine(pid);
    let (tell, told) = mpsc::channel();
    let wait = |limit, want| {
        let tell = tell.clone();
        let said = move |came| tell.send(came).unwrap();
        when_heard(app(&exe), want, limit, said).unwrap()
    };
    // Nothing comes: it says so when its time is up.
    let began = Instant::now();
    let none = wait(Duration::from_millis(300), Want::To(10));
    assert_eq!(
        told.recv_timeout(Duration::from_secs(10)),
        Ok(Err(Why::Silent))
    );
    assert!(began.elapsed() >= Duration::from_millis(300));
    drop(none);
    // A wish that was dropped is never carried out, nor told.
    drop(wait(FIRST_SOUND, Want::To(11)));
    let _held = wait(FIRST_SOUND, Want::To(22));
    player.play(1);
    let came = told.recv_timeout(Duration::from_secs(10)).unwrap().unwrap();
    assert_eq!(levels(&came.after), [22]);
    assert!(told.recv_timeout(Duration::from_millis(300)).is_err());
    assert_eq!(levels(&heard(&Source::App(app(&exe)), 1)), [22]);
}
/// A wait ends when it is there, when it is stopped and when its time is up,
/// and says which.
#[test]
fn a_wait_ends_three_ways() {
    let (ring, rung) = mpsc::channel();
    let looks = std::cell::Cell::new(0);
    let there = || looks.replace(looks.get() + 1) > 0;
    ring.send(()).unwrap();
    let long = Duration::from_secs(20);
    assert_eq!(wait_until(there, long, &|| false, &rung), Ok(()));
    let began = Instant::now();
    let stop = || began.elapsed() > Duration::from_millis(100);
    assert_eq!(wait_until(|| false, long, &stop, &rung), Err(Why::Stopped));
    assert!(began.elapsed() < Duration::from_secs(5));
    let short = Duration::from_millis(80);
    assert_eq!(
        wait_until(|| false, short, &|| false, &rung),
        Err(Why::Late)
    );
}
/// `cargo test -p platform-win -- --ignored --nocapture sound::tests::measure`
#[test]
#[ignore = "Prints times"]
fn measure() {
    let folder = Folder::new("measure");
    let exe = folder.program("app.exe");
    let source = Source::App(app(&exe));
    let player = Silent::start(&exe);
    let pid = player.child.id();
    let mut player = player.mine(pid);
    let print = |what: &str, mut ms: Vec<f64>| {
        ms.sort_by(f64::total_cmp);
        let (middle, worst) = (ms[ms.len() / 2], ms[ms.len() - 1]);
        println!(
            "{what}: middle {middle:.1} ms, worst {worst:.1} ms of {}",
            ms.len()
        )
    };
    let time = |f: &mut dyn FnMut()| {
        let began = Instant::now();
        f();
        began.elapsed().as_secs_f64() * 1000.
    };
    // Windows hands out a new session at once, or the first sound is missed.
    let (tell, told) = mpsc::channel();
    let _wait = when_heard(app(&exe), Want::To(30), FIRST_SOUND, move |c| {
        tell.send((Instant::now(), c.is_ok())).unwrap()
    });
    let began = Instant::now();
    player.play(2);
    let (at, ok) = told.recv_timeout(Duration::from_secs(10)).unwrap();
    let ms = at.duration_since(began).as_secs_f64() * 1000.;
    println!("first sound asked for to set: {ms:.1} ms, {ok}");
    let turns = |f: &mut dyn FnMut(usize)| (0..40).map(|i| time(&mut || f(i))).collect();
    let mut wrong = 0;
    let set_app = turns(&mut |i| {
        wrong += usize::from(set(&source, Want::To(30 + (i % 2) as u8 * 25)).is_err())
    });
    print("app volume, found, set, found, read back", set_app);
    println!("wrong {wrong}");
    print("app volume read", turns(&mut |_| drop(read(&source))));
    print("master read", turns(&mut |_| drop(read(&Source::Pc))));
    print("roles read", turns(&mut |_| drop(roles(Flow::Output))));
    print("headsets read", turns(&mut |_| drop(headsets())));
    let _com = Apartment::enter();
    println!("devices followed to a driver: {}", parts(|_| true).len());
    // Waits that were dropped leave no thread and no handle behind.
    let wait = || {
        drop(when_heard(
            AppId::default(),
            Want::To(1),
            FIRST_SOUND,
            |_| {},
        ))
    };
    let rest = || {
        std::thread::sleep(Duration::from_secs(1));
        Stats::read().unwrap().handles
    };
    (0..5).for_each(|_| wait());
    let before = rest();
    (0..30).for_each(|_| wait());
    println!("handles before 30 waits {before}, after {}", rest());
}
