//! What people ask about their PC and nobody changes: read when it is asked,
//! kept by nobody, and sent nowhere.
use super::doors::{late, Raw};
use super::registry as reg;
use super::say::fact;
use super::*;
use crate::{files, vitals};
use std::net::IpAddr;
use windows::{
    core::{s, w, GUID, HRESULT, HSTRING, PCWSTR},
    Win32::Foundation::DEVPROPKEY,
};

/// The answer to a row of the table.
pub fn answer(name: &str) -> Res<String> {
    Ok(match name {
        "battery" => {
            let p = vitals::power().ok_or(Fault::NotHere("a battery"))?;
            fact::battery(p.charge, p.charging, p.plugged, p.left)
        }
        "ip" => fact::address(&address().ok_or(Fault::NotHere("a network connection"))?),
        "space" => {
            let one = |s: files::Space| (s.label(), files::size(s.free), files::size(s.total));
            let all: Vec<_> = files::space().into_iter().map(one).collect();
            if all.is_empty() {
                return Err(Fault::Page);
            }
            fact::space(&all)
        }
        "memory" => {
            let r = vitals::Vitals::default().read();
            let share = (r.memory * 100.).round() as u32;
            fact::memory(
                &files::size(r.memory_used),
                &files::size(r.memory_total),
                share,
            )
        }
        "version" => version()?,
        "devices" => fact::devices(&devices()?),
        "internet" => fact::internet(net::online()?),
        "wifi" => fact::wifi(net::wifi_name()?.as_deref()),
        "restart" => {
            const AT: &str = r"L\SOFTWARE\Microsoft\Windows\CurrentVersion";
            fact::restart(
                [
                    r"WindowsUpdate\Auto Update\RebootRequired",
                    r"Component Based Servicing\RebootPending",
                ]
                .iter()
                .any(|k| reg::exists(&format!(r"{AT}\{k}\"))),
            )
        }
        "apps" => fact::apps(apps_installed()),
        "name" => fact::name(&computer()?),
        "processor" => {
            const AT: &str =
                r"L\HARDWARE\DESCRIPTION\System\CentralProcessor\0\ProcessorNameString";
            fact::processor(reg::text(AT).ok_or(Fault::Page)?.trim())
        }
        "uptime" => {
            let ms = unsafe { windows::Win32::System::SystemInformation::GetTickCount64() };
            fact::uptime((ms / 60_000) as u32)
        }
        _ => {
            let what = name.strip_prefix("may:").ok_or(Fault::Page)?;
            fact::may(
                if what == "webcam" { "camera" } else { what },
                may_use(what)?,
            )
        }
    })
}
/// The address of this PC in its own network, the older kind first: that is
/// what people type into another device.
fn address() -> Option<String> {
    let all = net::adapters();
    let from = all.iter().find(|a| a.gateway)?;
    let good = |a: &&IpAddr| match a {
        IpAddr::V4(a) => !a.is_link_local(),
        IpAddr::V6(a) => a.segments()[0] & 0xffc0 != 0xfe80,
    };
    let mut good: Vec<_> = from.addresses.iter().filter(good).collect();
    good.sort_by_key(|a| a.is_ipv6());
    good.first().map(|a| a.to_string())
}
fn version() -> Res<String> {
    const AT: &str = r"L\SOFTWARE\Microsoft\Windows NT\CurrentVersion";
    let text = |name| reg::text(&format!(r"{AT}\{name}"));
    let build = text("CurrentBuild").ok_or(Fault::Page)?;
    let name = text("ProductName").unwrap_or("Windows".into());
    // The registry still says 10 on every Windows 11.
    let name = if build.parse::<u32>().is_ok_and(|b| b >= 22000) {
        name.replace("Windows 10", "Windows 11")
    } else {
        name
    };
    let small = reg::number(&format!(r"{AT}\UBR")).unwrap_or(0);
    let release = text("DisplayVersion").unwrap_or_default();
    Ok(fact::version(&name, &release, &format!("{build}.{small}")))
}
fn computer() -> Res<String> {
    use windows::Win32::System::SystemInformation::*;
    let (mut name, mut n) = ([0u16; 256], 256);
    let to = Some(windows::core::PWSTR(name.as_mut_ptr()));
    unsafe { GetComputerNameExW(ComputerNamePhysicalDnsHostname, to, &mut n)? };
    Ok(String::from_utf16_lossy(
        &name[..(n as usize).min(name.len())],
    ))
}
/// Programs that Windows would list, and apps of its store.
fn apps_installed() -> usize {
    const UNINSTALL: &str = r"Microsoft\Windows\CurrentVersion\Uninstall\";
    let mut names = std::collections::HashSet::new();
    for root in [r"L\SOFTWARE", r"L\SOFTWARE\WOW6432Node", r"U\Software"] {
        let at = format!(r"{root}\{UNINSTALL}");
        for key in reg::keys(&at) {
            let hidden = reg::number(&format!(r"{at}{key}\SystemComponent")) == Some(1);
            let title = reg::text(&format!(r"{at}{key}\DisplayName"));
            names.extend(title.filter(|t| !hidden && !t.is_empty()));
        }
    }
    const STORE: &str = r"U\Software\Classes\Local Settings\Software\Microsoft\Windows\CurrentVersion\AppModel\Repository\Packages\";
    let system = |p: &String| {
        reg::text(&format!(r"{STORE}{p}\PackageRootFolder"))
            .is_none_or(|f| f.to_ascii_lowercase().contains(r"\windows\"))
    };
    names.len() + reg::keys(STORE).iter().filter(|p| !system(p)).count()
}
/// Whether Windows lets this program use it.
fn may_use(what: &str) -> Res<bool> {
    use windows::Security::Authorization::AppCapabilityAccess::*;
    let now = AppCapability::Create(&HSTRING::from(what))?.CheckAccess()?;
    Ok(now == AppCapabilityAccessStatus::Allowed)
}

/// Protection as Windows' own security centre sees it, whoever makes it.
pub struct Health(pub &'static str);
impl Door for Health {
    fn read(&self, _: Option<&Value>) -> Res<String> {
        type Ask = unsafe extern "system" fn(u32, *mut i32) -> HRESULT;
        const FIREWALL: u32 = 1;
        const ANTIVIRUS: u32 = 4;
        let which = if self.0 == "firewall" {
            FIREWALL
        } else {
            ANTIVIRUS
        };
        let mut health = -1;
        unsafe {
            let ask = late(w!("wscapi.dll"), s!("WscGetSecurityProviderHealth"))?;
            std::mem::transmute::<Raw, Ask>(ask)(which, &mut health).ok()?;
        }
        Ok(health.to_string())
    }
    fn write(&self, _: &str) -> Res<()> {
        Err(Fault::Page)
    }
    fn aim(&self, _: &Value, _: &str) -> Res<String> {
        Err(Fault::Page)
    }
    fn means(&self, state: &str) -> Option<Value> {
        // Good, not watched, poor and put off for a while. Only the first
        // is a protection that is on.
        match state {
            "0" => Some(Value::On(true)),
            "2" | "3" => Some(Value::On(false)),
            _ => None,
        }
    }
}

/// The lists of Windows' device manager, only read. Loaded when somebody
/// asks: Sable has no other use for it.
mod plug {
    use super::*;
    use windows::Win32::Devices::Properties::*;
    type Size = unsafe extern "system" fn(*mut u32, PCWSTR, u32) -> u32;
    type List = unsafe extern "system" fn(PCWSTR, *mut u16, u32, u32) -> u32;
    type Locate = unsafe extern "system" fn(*mut u32, PCWSTR, u32) -> u32;
    type Get =
        unsafe extern "system" fn(u32, *const DEVPROPKEY, *mut u32, *mut u8, *mut u32, u32) -> u32;
    pub struct Tree {
        locate: Locate,
        get: Get,
        size: Size,
        list: List,
    }
    const LIBRARY: PCWSTR = w!("cfgmgr32.dll");
    impl Tree {
        pub fn open() -> Res<Self> {
            // The four calls as Microsoft documents them.
            unsafe {
                Ok(Self {
                    locate: std::mem::transmute::<Raw, Locate>(late(
                        LIBRARY,
                        s!("CM_Locate_DevNodeW"),
                    )?),
                    get: std::mem::transmute::<Raw, Get>(late(
                        LIBRARY,
                        s!("CM_Get_DevNode_PropertyW"),
                    )?),
                    size: std::mem::transmute::<Raw, Size>(late(
                        LIBRARY,
                        s!("CM_Get_Device_ID_List_SizeW"),
                    )?),
                    list: std::mem::transmute::<Raw, List>(late(
                        LIBRARY,
                        s!("CM_Get_Device_ID_ListW"),
                    )?),
                })
            }
        }
        /// The devices on one kind of connection that are there now.
        pub fn on(&self, bus: &str) -> Vec<u32> {
            const ENUMERATOR: u32 = 1;
            const PRESENT: u32 = 0x100;
            let bus = HSTRING::from(bus);
            let bus = PCWSTR(bus.as_ptr());
            let mut n = 0;
            let how = ENUMERATOR | PRESENT;
            if unsafe { (self.size)(&mut n, bus, how) } != 0 || n == 0 {
                return vec![];
            }
            let mut all = vec![0u16; n as usize];
            if unsafe { (self.list)(bus, all.as_mut_ptr(), n, how) } != 0 {
                return vec![];
            }
            all.split(|c| *c == 0)
                .filter(|id| !id.is_empty())
                .filter_map(|id| {
                    let id: Vec<u16> = id.iter().copied().chain([0]).collect();
                    let mut node = 0;
                    (unsafe { (self.locate)(&mut node, PCWSTR(id.as_ptr()), 0) } == 0)
                        .then_some(node)
                })
                .collect()
        }
        fn property(&self, node: u32, key: &DEVPROPKEY) -> Option<Vec<u8>> {
            let (mut kind, mut n) = (0, 1024u32);
            let mut value = vec![0u8; n as usize];
            (unsafe { (self.get)(node, key, &mut kind, value.as_mut_ptr(), &mut n, 0) } == 0).then(
                || {
                    value.truncate(n as usize);
                    value
                },
            )
        }
        pub fn text(&self, node: u32, key: &DEVPROPKEY) -> Option<String> {
            let bytes = self.property(node, key)?;
            let units: Vec<u16> = bytes
                .as_chunks::<2>()
                .0
                .iter()
                .map(|b| u16::from_le_bytes(*b))
                .collect();
            let text = String::from_utf16_lossy(units.split(|c| *c == 0).next()?);
            Some(text.trim().to_owned()).filter(|t| !t.is_empty())
        }
        /// One thing on the desk is several devices to Windows. They share
        /// this number.
        pub fn thing(&self, node: u32) -> Option<Vec<u8>> {
            self.property(node, &DEVPKEY_Device_ContainerId)
        }
        pub fn on_bluetooth_and_connected(&self, node: u32) -> bool {
            const CONNECTED: DEVPROPKEY = DEVPROPKEY {
                fmtid: GUID::from_u128(0x83da6326_97a6_4088_9453_a1923f573b29),
                pid: 15,
            };
            self.property(node, &CONNECTED)
                .is_some_and(|v| v.first().is_some_and(|b| *b != 0))
        }
    }
}
/// The names of the things on this PC's USB sockets.
fn devices() -> Res<Vec<String>> {
    use windows::Win32::Devices::Properties::*;
    let tree = plug::Tree::open()?;
    let mut things: Vec<(Vec<u8>, String)> = vec![];
    for node in tree.on("USB") {
        // Sockets and the parts of a thing that has several.
        let class = tree.text(node, &DEVPKEY_Device_Class).unwrap_or_default();
        let name = tree.text(node, &DEVPKEY_NAME).unwrap_or_default();
        if name.contains("Hub")
            || name.contains("Host Controller")
            || class == "USBDevice" && name.is_empty()
        {
            continue;
        }
        let Some(thing) = tree.thing(node) else {
            continue;
        };
        // What the thing calls itself, before what its driver is called.
        let own = tree.text(node, &DEVPKEY_Device_BusReportedDeviceDesc);
        let best = own.unwrap_or(name);
        if best.is_empty() || best.contains("Hub") {
            continue;
        }
        if !things.iter().any(|(t, _)| *t == thing) {
            things.push((thing, best))
        }
    }
    let mut names: Vec<_> = things.into_iter().map(|(_, name)| name).collect();
    names.sort();
    names.dedup();
    Ok(names)
}
/// Whether anything is connected by Bluetooth now. None when nobody knows.
pub fn bluetooth_in_use() -> Option<bool> {
    let tree = plug::Tree::open().ok()?;
    let mut all = ["BTHENUM", "BTHLE", "BTHLEDevice"]
        .iter()
        .flat_map(|b| tree.on(b));
    Some(all.any(|node| tree.on_bluetooth_and_connected(node)))
}

#[cfg(test)]
mod tests {
    use super::*;
    /// The real PC, only read. What the answers say goes nowhere: a name or
    /// an address has no place in the output of a test.
    #[test]
    fn every_question_of_the_table_has_an_answer() {
        let _own = crate::Apartment::enter();
        for s in rows() {
            let Some(name) = s.doors.strip_prefix("q:") else {
                continue;
            };
            assert_eq!(s.kind, Kind::Fact, "{}", s.id);
            match answer(name) {
                Ok(says) => assert!(says.ends_with('.') && says.len() > 8, "{}", s.id),
                // A PC without a battery or a network is a PC too.
                Err(Fault::NotHere(_)) => {}
                Err(why) => panic!("{}: {why:?}", s.id),
            }
        }
        assert!(answer("nonsense").is_err());
    }
    #[test]
    fn protection_that_nobody_watches_is_not_called_on() {
        let door = Health("firewall");
        assert_eq!(door.means("0"), Some(Value::On(true)));
        assert_eq!(door.means("2"), Some(Value::On(false)));
        assert_eq!(door.means("1"), None);
        assert!(door.write("0").is_err() && door.aim(&Value::On(false), "0").is_err());
    }
}
