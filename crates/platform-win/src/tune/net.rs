//! Radios, networks, proxy and DNS.
use super::doors::{bit, flag, late, on, Raw};
use super::registry::{self as reg, ABSENT};
use super::*;
use std::net::IpAddr;
use windows::{
    core::{s, w, GUID, HRESULT, HSTRING, PWSTR},
    Devices::Radios::{RadioKind, RadioState},
    Win32::{
        Foundation::*,
        NetworkManagement::{IpHelper::*, Ndis::IfOperStatusUp, WiFi::*},
        Networking::{NetworkListManager::*, WinSock::*},
        System::Com::*,
    },
};

/// Wi-Fi, Bluetooth or mobile data.
pub struct Radio(pub &'static str);
impl Radio {
    fn kind(&self) -> RadioKind {
        match self.0 {
            "wifi" => RadioKind::WiFi,
            "bluetooth" => RadioKind::Bluetooth,
            _ => RadioKind::MobileBroadband,
        }
    }
}
impl Door for Radio {
    fn read(&self, _: Option<&Value>) -> Res<String> {
        let radio = crate::settings::radio_of(self.kind()).ok_or(Fault::NotHere("that radio"))?;
        match radio.State()? {
            RadioState::On => Ok("1".into()),
            RadioState::Off => Ok("0".into()),
            // Switched off by a key of the laptop, or by its driver.
            _ => Err(Fault::Refused),
        }
    }
    fn write(&self, state: &str) -> Res<()> {
        may()?;
        let radio = crate::settings::radio_of(self.kind()).ok_or(Fault::NotHere("that radio"))?;
        crate::settings::set_radio(&radio, state == "1").ok_or(Fault::Refused)
    }
    fn aim(&self, want: &Value, _: &str) -> Res<String> {
        flag(want)
    }
    fn means(&self, state: &str) -> Option<Value> {
        on(state)
    }
    fn gentle(&self, to: &str) -> bool {
        // On cuts nothing off. Bluetooth goes off without a question while
        // no mouse, keyboard or headset hangs on it.
        to == "1" || self.0 == "bluetooth" && facts::bluetooth_in_use() == Some(false)
    }
}

/// Airplane mode. Undocumented, the same since Windows 10.
#[windows::core::interface("db3afbfb-08e6-46c6-aa70-bf9a34c30ab7")]
unsafe trait IRadioManager: windows::core::IUnknown {
    fn supported(&self, state: *mut u32) -> HRESULT;
    fn instances(&self, list: *mut *mut core::ffi::c_void) -> HRESULT;
    fn state(&self, on: *mut i32, other: *mut i32, why: *mut i32) -> HRESULT;
    fn set_state(&self, on: i32) -> HRESULT;
}
pub struct Airplane;
fn radios() -> Res<IRadioManager> {
    const CLASS: GUID = GUID::from_u128(0x581333f6_28db_41be_bc7a_ff201f12f3f6);
    Ok(unsafe { CoCreateInstance(&CLASS, None, CLSCTX_LOCAL_SERVER)? })
}
impl Door for Airplane {
    fn read(&self, _: Option<&Value>) -> Res<String> {
        let (mut radio, mut other, mut why) = (0, 0, 0);
        unsafe { radios()?.state(&mut radio, &mut other, &mut why).ok()? };
        // It says whether radios are on, which is the other way round.
        Ok(bit(radio == 0))
    }
    fn write(&self, state: &str) -> Res<()> {
        may()?;
        let done = unsafe { radios()?.set_state(i32::from(state == "0")) };
        done.ok().map_err(Fault::from)
    }
    fn aim(&self, want: &Value, _: &str) -> Res<String> {
        flag(want)
    }
    fn means(&self, state: &str) -> Option<Value> {
        on(state)
    }
    fn gentle(&self, to: &str) -> bool {
        to == "0"
    }
}

/// A network adapter that is up.
pub struct Adapter {
    /// `{...}`, as the registry names it.
    pub id: String,
    /// "Ethernet" or "Wi-Fi", as Windows shows it.
    pub name: String,
    /// The numbers of its routes, for the older and the newer addresses.
    index: [u32; 2],
    pub wifi: bool,
    /// Leads out of this PC's own network.
    pub gateway: bool,
    pub addresses: Vec<IpAddr>,
}
pub fn adapters() -> Vec<Adapter> {
    let flags = GAA_FLAG_SKIP_ANYCAST
        | GAA_FLAG_SKIP_MULTICAST
        | GAA_FLAG_SKIP_DNS_SERVER
        | GAA_FLAG_INCLUDE_GATEWAYS;
    let mut size = 32 * 1024u32;
    let mut buffer = vec![];
    // The list can grow between two calls.
    let mut code = ERROR_BUFFER_OVERFLOW.0;
    for _ in 0..3 {
        // Eight-byte parts keep the structures where they have to lie.
        buffer = vec![0u64; size as usize / 8 + 1];
        let first = Some(buffer.as_mut_ptr().cast());
        code = unsafe { GetAdaptersAddresses(AF_UNSPEC.0.into(), flags, None, first, &mut size) };
        if code != ERROR_BUFFER_OVERFLOW.0 {
            break;
        }
    }
    let mut all = vec![];
    if code != 0 {
        return all;
    }
    let mut next: *const IP_ADAPTER_ADDRESSES_LH = buffer.as_ptr().cast();
    // The list and all it points to lie in the buffer.
    while let Some(a) = unsafe { next.as_ref() } {
        next = a.Next;
        if a.OperStatus != IfOperStatusUp || a.IfType == IF_TYPE_SOFTWARE_LOOPBACK {
            continue;
        }
        let mut addresses = vec![];
        let mut unicast = a.FirstUnicastAddress;
        while let Some(u) = unsafe { unicast.as_ref() } {
            unicast = u.Next;
            addresses.extend(address(u.Address.lpSockaddr))
        }
        all.push(Adapter {
            id: unsafe { a.AdapterName.to_string() }.unwrap_or_default(),
            name: unsafe { a.FriendlyName.to_string() }.unwrap_or_default(),
            // The other half of that union is the two numbers as one.
            index: [unsafe { a.Anonymous1.Anonymous.IfIndex }, a.Ipv6IfIndex],
            wifi: a.IfType == IF_TYPE_IEEE80211,
            gateway: !a.FirstGatewayAddress.is_null(),
            addresses,
        })
    }
    all
}
fn address(socket: *const SOCKADDR) -> Option<IpAddr> {
    // Windows says by the family which of the two structures this is.
    unsafe {
        match socket.as_ref()?.sa_family {
            AF_INET => {
                let b = (*socket.cast::<SOCKADDR_IN>()).sin_addr.S_un.S_addr;
                Some(IpAddr::from(b.to_ne_bytes()))
            }
            AF_INET6 => Some(IpAddr::from(
                (*socket.cast::<SOCKADDR_IN6>()).sin6_addr.u.Byte,
            )),
            _ => None,
        }
    }
}
/// The adapter that Windows would send something to the internet by. Several
/// can lead there: a cable beside Wi-Fi, or a VPN. Nothing is sent for this.
fn main_adapter() -> Res<Adapter> {
    const OLDER: [u8; 4] = [1, 1, 1, 1];
    const NEWER: [u16; 8] = [0x2606, 0x4700, 0x4700, 0, 0, 0, 0, 0x1111];
    let older = SOCKADDR_IN {
        sin_family: AF_INET,
        sin_addr: IN_ADDR {
            S_un: IN_ADDR_0 {
                S_addr: u32::from_ne_bytes(OLDER),
            },
        },
        ..Default::default()
    };
    let newer = SOCKADDR_IN6 {
        sin6_family: AF_INET6,
        sin6_addr: IN6_ADDR {
            u: IN6_ADDR_0 {
                Word: NEWER.map(u16::to_be),
            },
        },
        ..Default::default()
    };
    let all = adapters();
    let to: [*const SOCKADDR; 2] = [(&raw const older).cast(), (&raw const newer).cast()];
    let best = to.into_iter().enumerate().find_map(|(kind, to)| {
        let mut index = 0;
        let code = unsafe { GetBestInterfaceEx(to, &mut index) };
        all.iter()
            .position(|a| code == 0 && index != 0 && a.index[kind] == index)
    });
    let best = best.and_then(|i| all.into_iter().nth(i));
    best.ok_or(Fault::NotHere("a network connection"))
}
/// `{...}` as a number.
fn number(id: &str) -> Res<GUID> {
    let id = id.trim_matches(['{', '}']).replace('-', "");
    let id = u128::from_str_radix(&id, 16).map_err(|_| Fault::Page)?;
    Ok(GUID::from_u128(id))
}

/// Servers for names. The state is the adapter and its own servers, those of
/// the older and the newer kind of address apart.
pub struct Dns;
const SERVERS: [[&str; 2]; 4] = [
    [ABSENT, ABSENT],
    [
        "1.1.1.1,1.0.0.1",
        "2606:4700:4700::1111,2606:4700:4700::1001",
    ],
    [
        "8.8.8.8,8.8.4.4",
        "2001:4860:4860::8888,2001:4860:4860::8844",
    ],
    ["9.9.9.9,149.112.112.112", "2620:fe::fe,2620:fe::9"],
];
impl Dns {
    fn of(id: &str) -> Res<String> {
        let one = |family: &str| {
            let path = format!(
                r"L\SYSTEM\CurrentControlSet\Services\{family}\Parameters\Interfaces\{id}\NameServer"
            );
            // An empty text is what "automatic" leaves behind.
            let all = reg::text(&path).unwrap_or_default().replace(' ', ",");
            if all.is_empty() {
                ABSENT.into()
            } else {
                all
            }
        };
        Ok(format!("{id} {} {}", one("Tcpip"), one("Tcpip6")))
    }
}
impl Door for Dns {
    fn read(&self, _: Option<&Value>) -> Res<String> {
        Self::of(&main_adapter()?.id)
    }
    fn again(&self, like: &str) -> Res<String> {
        Self::of(like.split(' ').next().unwrap_or_default())
    }
    /// Only ever in the child that is an administrator.
    fn write(&self, state: &str) -> Res<()> {
        may()?;
        let mut parts = state.split(' ');
        let id = number(parts.next().unwrap_or_default())?;
        for (newer, servers) in [false, true].into_iter().zip(parts) {
            let servers = if servers == ABSENT { "" } else { servers };
            let mut servers: Vec<u16> = servers.encode_utf16().chain([0]).collect();
            const IPV6: u32 = 1;
            let settings = DNS_INTERFACE_SETTINGS {
                Version: DNS_INTERFACE_SETTINGS_VERSION1,
                Flags: u64::from(DNS_SETTING_NAMESERVER | if newer { IPV6 } else { 0 }),
                NameServer: PWSTR(servers.as_mut_ptr()),
                ..Default::default()
            };
            unsafe { SetInterfaceDnsSettings(id, &settings) }.ok()?
        }
        Ok(())
    }
    fn aim(&self, want: &Value, now: &str) -> Res<String> {
        let Value::Pick(n) = want else {
            return Err(Fault::Page);
        };
        let id = now.split(' ').next().unwrap_or_default();
        let [old, new] = SERVERS.get(usize::from(*n)).ok_or(Fault::Page)?;
        Ok(format!("{id} {old} {new}"))
    }
    fn means(&self, state: &str) -> Option<Value> {
        let mut parts = state.split(' ').skip(1);
        let both = [parts.next()?, parts.next()?];
        let n = SERVERS.iter().position(|s| *s == both)?;
        Some(Value::Pick(n as u8))
    }
    fn about(&self, state: &str) -> Option<String> {
        let id = state.split(' ').next()?;
        let one = adapters().into_iter().find(|a| a.id == id)?;
        Some(one.name)
    }
    /// One of this PC's adapters, and nothing but addresses.
    fn allowed(&self, state: &str) -> bool {
        let parts: Vec<_> = state.split(' ').collect();
        let [id, old, new] = parts[..] else {
            return false;
        };
        let good = |list: &str, newer: bool| {
            list == ABSENT
                || list.split(',').count() <= 4
                    && list
                        .split(',')
                        .all(|a| a.parse::<IpAddr>().is_ok_and(|a| a.is_ipv6() == newer))
        };
        good(old, false) && good(new, true) && adapters().iter().any(|a| a.id == id)
    }
}

/// The network an adapter is in now, by Windows' own list of them. A PC can
/// be in several, one by its cable and another over Wi-Fi.
fn network(adapter: &GUID) -> Res<INetwork> {
    unsafe {
        let list: INetworkListManager = CoCreateInstance(&NetworkListManager, None, CLSCTX_ALL)?;
        let all = list.GetNetworkConnections()?;
        let mut one = [None];
        while all.Next(&mut one, None).is_ok() {
            match one[0].take() {
                Some(c) if c.GetAdapterId().is_ok_and(|id| id == *adapter) => {
                    return Ok(c.GetNetwork()?)
                }
                Some(_) => {}
                None => break,
            }
        }
        Err(Fault::NotHere("a network connection"))
    }
}
fn network_name(adapter: &GUID) -> Res<String> {
    Ok(unsafe { network(adapter)?.GetName()? }.to_string())
}
/// The name of the Wi-Fi network this PC is in, or nothing when it is not.
pub fn wifi_name() -> Res<Option<String>> {
    // A hotspot of this PC is a Wi-Fi adapter as well, in no network.
    let mut all = adapters().into_iter().filter(|a| a.wifi);
    Ok(all.find_map(|a| network_name(&number(&a.id).ok()?).ok()))
}
/// Whether other PCs of the network may see this one.
pub struct Profile;
impl Profile {
    fn state(n: &INetwork) -> Res<String> {
        let (id, category) = unsafe { (n.GetNetworkId()?, n.GetCategory()?) };
        Ok(format!("{:032x} {}", id.to_u128(), category.0))
    }
    fn of(id: &str) -> Res<INetwork> {
        let id = u128::from_str_radix(id, 16).map_err(|_| Fault::Page)?;
        unsafe {
            let list: INetworkListManager =
                CoCreateInstance(&NetworkListManager, None, CLSCTX_ALL)?;
            Ok(list.GetNetwork(GUID::from_u128(id))?)
        }
    }
}
impl Door for Profile {
    fn read(&self, _: Option<&Value>) -> Res<String> {
        Self::state(&network(&number(&main_adapter()?.id)?)?)
    }
    fn about(&self, state: &str) -> Option<String> {
        let one = Self::of(state.split(' ').next()?).ok()?;
        Some(unsafe { one.GetName() }.ok()?.to_string())
    }
    fn again(&self, like: &str) -> Res<String> {
        Self::state(&Self::of(like.split(' ').next().unwrap_or_default())?)
    }
    fn write(&self, state: &str) -> Res<()> {
        may()?;
        let (id, category) = state.split_once(' ').ok_or(Fault::Page)?;
        let category = category.parse().map_err(|_| Fault::Page)?;
        unsafe { Self::of(id)?.SetCategory(NLM_NETWORK_CATEGORY(category)) }.map_err(Fault::from)
    }
    fn aim(&self, want: &Value, now: &str) -> Res<String> {
        let (id, category) = now.split_once(' ').ok_or(Fault::Page)?;
        // A company's network is what the company says it is.
        if category == "2" {
            return Err(Fault::Refused);
        }
        match want {
            Value::Pick(n) => Ok(format!("{id} {n}")),
            _ => Err(Fault::Page),
        }
    }
    fn means(&self, state: &str) -> Option<Value> {
        match state.split_once(' ')?.1 {
            "0" => Some(Value::Pick(0)),
            "1" => Some(Value::Pick(1)),
            _ => None,
        }
    }
    fn allowed(&self, state: &str) -> bool {
        state
            .split_once(' ')
            .is_some_and(|(id, category)| matches!(category, "0" | "1") && Self::of(id).is_ok())
    }
}

/// Whether Windows counts the data of this connection. Only read: a normal
/// user has no call to change it.
pub struct Metered;
fn hint() -> Res<NL_NETWORK_CONNECTIVITY_HINT> {
    let mut hint = NL_NETWORK_CONNECTIVITY_HINT::default();
    unsafe { GetNetworkConnectivityHint(&mut hint) }.ok()?;
    Ok(hint)
}
pub fn online() -> Res<bool> {
    Ok(hint()?.ConnectivityLevel == NetworkConnectivityLevelHintInternetAccess)
}
impl Door for Metered {
    fn read(&self, _: Option<&Value>) -> Res<String> {
        let cost = hint()?.ConnectivityCost;
        Ok(bit(
            cost == NetworkConnectivityCostHintFixed || cost == NetworkConnectivityCostHintVariable
        ))
    }
    fn write(&self, _: &str) -> Res<()> {
        Err(Fault::Page)
    }
    fn aim(&self, _: &Value, _: &str) -> Res<String> {
        Err(Fault::Page)
    }
    fn means(&self, state: &str) -> Option<Value> {
        on(state)
    }
}

/// The proxy of the person's own connection, as documented: a number whose
/// bits say direct, by a server, by a script, and found by itself.
pub struct Proxy;
#[repr(C)]
#[derive(Default)]
struct PerConnection {
    option: u32,
    /// A number here. For other options a pointer or a time.
    value: u64,
}
#[repr(C)]
struct PerConnectionList {
    size: u32,
    connection: *const u16,
    count: u32,
    error: u32,
    options: *mut PerConnection,
}
impl Proxy {
    const SERVER: u64 = 2;
    const SCRIPT: u64 = 4;
    fn list(option: &mut PerConnection) -> PerConnectionList {
        PerConnectionList {
            size: size_of::<PerConnectionList>() as u32,
            connection: std::ptr::null(),
            count: 1,
            error: 0,
            options: option,
        }
    }
}
const PER_CONNECTION: u32 = 75;
impl Door for Proxy {
    fn read(&self, _: Option<&Value>) -> Res<String> {
        type Ask = unsafe extern "system" fn(
            *const core::ffi::c_void,
            u32,
            *mut PerConnectionList,
            *mut u32,
        ) -> i32;
        let ask: Ask =
            unsafe { std::mem::transmute(late(w!("wininet.dll"), s!("InternetQueryOptionW"))?) };
        // As the page shows it.
        const FLAGS_SHOWN: u32 = 10;
        let mut option = PerConnection {
            option: FLAGS_SHOWN,
            value: 0,
        };
        let mut list = Self::list(&mut option);
        let mut size = list.size;
        if unsafe { ask(std::ptr::null(), PER_CONNECTION, &mut list, &mut size) } == 0 {
            return Err(windows::core::Error::from_thread().into());
        }
        Ok((option.value as u32).to_string())
    }
    fn write(&self, state: &str) -> Res<()> {
        type Set = unsafe extern "system" fn(
            *const core::ffi::c_void,
            u32,
            *mut PerConnectionList,
            u32,
        ) -> i32;
        may()?;
        let set: Set =
            unsafe { std::mem::transmute(late(w!("wininet.dll"), s!("InternetSetOptionW"))?) };
        const FLAGS: u32 = 1;
        let mut option = PerConnection {
            option: FLAGS,
            value: state.parse().map_err(|_| Fault::Page)?,
        };
        let mut list = Self::list(&mut option);
        let (none, nothing) = (std::ptr::null(), std::ptr::null_mut());
        const CHANGED: u32 = 39;
        const AGAIN: u32 = 37;
        unsafe {
            let size = list.size;
            if set(none, PER_CONNECTION, &mut list, size) == 0 {
                return Err(windows::core::Error::from_thread().into());
            }
            set(none, CHANGED, nothing, 0);
            set(none, AGAIN, nothing, 0);
        }
        Ok(())
    }
    fn aim(&self, want: &Value, now: &str) -> Res<String> {
        let flags: u64 = now.parse().map_err(|_| Fault::Page)?;
        if self.means(now).as_ref() == Some(want) {
            return Ok(now.into());
        }
        const DIRECT: u64 = 1;
        let flags = match want {
            Value::On(true) => {
                const ADDRESS: &str = r"C\Internet Settings\ProxyServer";
                if reg::text(ADDRESS).is_none_or(|s| s.is_empty()) {
                    return Err(Fault::NotHere("the address of a proxy server"));
                }
                flags | Self::SERVER
            }
            Value::On(false) => flags & !(Self::SERVER | Self::SCRIPT),
            _ => return Err(Fault::Page),
        };
        Ok((flags | DIRECT).to_string())
    }
    fn means(&self, state: &str) -> Option<Value> {
        let flags: u64 = state.parse().ok()?;
        Some(Value::On(flags & (Self::SERVER | Self::SCRIPT) != 0))
    }
}

/// A Wi-Fi network this PC has been in before. New ones need their password
/// on the page, and looking around for networks would ask for the location.
pub struct Join;
type Handle = unsafe extern "system" fn(HANDLE, *const core::ffi::c_void) -> u32;
struct Wlan(HANDLE);
impl Drop for Wlan {
    fn drop(&mut self) {
        if let Ok(close) = late(w!("wlanapi.dll"), s!("WlanCloseHandle")) {
            unsafe { std::mem::transmute::<Raw, Handle>(close)(self.0, std::ptr::null()) };
        }
    }
}
/// A list that the Wi-Fi service made and wants back.
struct Given<T>(*mut T);
impl<T> Drop for Given<T> {
    fn drop(&mut self) {
        type Free = unsafe extern "system" fn(*const core::ffi::c_void);
        if let Ok(free) = late(w!("wlanapi.dll"), s!("WlanFreeMemory")) {
            unsafe { std::mem::transmute::<Raw, Free>(free)(self.0.cast()) }
        }
    }
}
impl Wlan {
    fn open() -> Res<Self> {
        type Open =
            unsafe extern "system" fn(u32, *const core::ffi::c_void, *mut u32, *mut HANDLE) -> u32;
        let (mut version, mut handle) = (0, HANDLE::default());
        let code = unsafe {
            let open: Open = std::mem::transmute(late(w!("wlanapi.dll"), s!("WlanOpenHandle"))?);
            open(2, std::ptr::null(), &mut version, &mut handle)
        };
        // The service does not run where there is no Wi-Fi.
        if code != 0 {
            return Err(Fault::NotHere("Wi-Fi"));
        }
        Ok(Self(handle))
    }
    /// The first adapter, and whether it is in a network.
    fn adapter(&self) -> Res<(GUID, bool)> {
        type Enum = unsafe extern "system" fn(
            HANDLE,
            *const core::ffi::c_void,
            *mut *mut WLAN_INTERFACE_INFO_LIST,
        ) -> u32;
        let mut list = std::ptr::null_mut();
        unsafe {
            let all: Enum = std::mem::transmute(late(w!("wlanapi.dll"), s!("WlanEnumInterfaces"))?);
            WIN32_ERROR(all(self.0, std::ptr::null(), &mut list)).ok()?;
            let list = Given(list);
            if list.0.is_null() || (*list.0).dwNumberOfItems == 0 {
                return Err(Fault::NotHere("Wi-Fi"));
            }
            let first = &(*list.0).InterfaceInfo[0];
            Ok((
                first.InterfaceGuid,
                first.isState == wlan_interface_state_connected,
            ))
        }
    }
    fn known(&self, adapter: &GUID) -> Res<Vec<String>> {
        type Known = unsafe extern "system" fn(
            HANDLE,
            *const GUID,
            *const core::ffi::c_void,
            *mut *mut WLAN_PROFILE_INFO_LIST,
        ) -> u32;
        let mut list = std::ptr::null_mut();
        unsafe {
            let known: Known =
                std::mem::transmute(late(w!("wlanapi.dll"), s!("WlanGetProfileList"))?);
            WIN32_ERROR(known(self.0, adapter, std::ptr::null(), &mut list)).ok()?;
            let list = Given(list);
            if list.0.is_null() {
                return Ok(vec![]);
            }
            // The list is as long as it says, not one as declared.
            let all = std::slice::from_raw_parts(
                (&raw const (*list.0).ProfileInfo).cast::<WLAN_PROFILE_INFO>(),
                (*list.0).dwNumberOfItems as usize,
            );
            Ok(all
                .iter()
                .map(|p| {
                    let end = p.strProfileName.iter().position(|c| *c == 0);
                    String::from_utf16_lossy(&p.strProfileName[..end.unwrap_or(256)])
                })
                .collect())
        }
    }
}
impl Door for Join {
    fn read(&self, _: Option<&Value>) -> Res<String> {
        let (adapter, connected) = Wlan::open()?.adapter()?;
        if !connected {
            return Ok(ABSENT.into());
        }
        network_name(&adapter)
    }
    fn write(&self, state: &str) -> Res<()> {
        may()?;
        if state == ABSENT {
            // Before it was in none. Leaving this one is not worth a door.
            return Err(Fault::Page);
        }
        type Connect = unsafe extern "system" fn(
            HANDLE,
            *const GUID,
            *const WLAN_CONNECTION_PARAMETERS,
            *const core::ffi::c_void,
        ) -> u32;
        let wlan = Wlan::open()?;
        let (adapter, _) = wlan.adapter()?;
        let name = HSTRING::from(state);
        let how = WLAN_CONNECTION_PARAMETERS {
            wlanConnectionMode: wlan_connection_mode_profile,
            strProfile: windows::core::PCWSTR(name.as_ptr()),
            dot11BssType: dot11_BSS_type_any,
            ..Default::default()
        };
        unsafe {
            let connect: Connect = std::mem::transmute(late(w!("wlanapi.dll"), s!("WlanConnect"))?);
            Ok(WIN32_ERROR(connect(wlan.0, &adapter, &how, std::ptr::null())).ok()?)
        }
    }
    fn aim(&self, want: &Value, _: &str) -> Res<String> {
        let Value::Name(said) = want else {
            return Err(Fault::Page);
        };
        let wlan = Wlan::open()?;
        let known = wlan.known(&wlan.adapter()?.0)?;
        apps::one_of(known, said)
    }
    fn means(&self, state: &str) -> Option<Value> {
        (state != ABSENT).then(|| Value::Name(state.into()))
    }
    fn fits(&self, want: &str, got: &str) -> bool {
        // Windows may add a number to a network it has seen twice.
        want == got
            || got
                .strip_prefix(want)
                .is_some_and(|r| r.trim().parse::<u8>().is_ok())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn only_addresses_for_an_adapter_of_this_pc_go_to_the_administrator() {
        let nobody = "{00000000-0000-0000-0000-000000000000}";
        assert!(!Dns.allowed(&format!("{nobody} - -")));
        let Some(mine) = adapters().into_iter().next() else {
            return;
        };
        let id = mine.id;
        for good in ["- -", "1.1.1.1,1.0.0.1 -", "10.0.0.1 2620:fe::fe"] {
            assert!(Dns.allowed(&format!("{id} {good}")), "{good}");
        }
        for bad in [
            "",
            "-",
            "1.1.1.1",
            "evil.example -",
            "1.1.1.1&calc -",
            "2620:fe::fe 1.1.1.1",
            "1.1.1.1 - -",
            "1.1.1.1,1.1.1.1,1.1.1.1,1.1.1.1,1.1.1.1 -",
        ] {
            assert!(!Dns.allowed(&format!("{id} {bad}")), "{bad}");
        }
        for n in 0..4 {
            let to = Dns.aim(&Value::Pick(n), &format!("{id} - -")).unwrap();
            assert!(Dns.allowed(&to), "{to}");
            assert_eq!(Dns.means(&to), Some(Value::Pick(n)));
        }
        // Servers of the person's own are none of the four, and kept.
        assert_eq!(Dns.means(&format!("{id} 10.0.0.1 -")), None);
    }
    /// Looked at on the PC the test runs on, whatever it is connected by.
    #[test]
    fn a_network_is_known_by_its_own_adapter() {
        let _own = com();
        let Ok(main) = main_adapter() else {
            return;
        };
        assert!(!main.name.is_empty());
        let state = Dns::of(&main.id).unwrap();
        assert_eq!(Dns.about(&state), Some(main.name));
        assert_eq!(Dns.read(None).unwrap(), state);
        // An adapter that is in no network has none, and not somebody else's.
        assert!(network(&GUID::from_u128(7)).is_err());
        let Ok(here) = network(&number(&main.id).unwrap()) else {
            return;
        };
        let name = unsafe { here.GetName() }.unwrap().to_string();
        assert_eq!(Profile.about(&Profile::state(&here).unwrap()), Some(name));
        // A cable is no Wi-Fi, whatever its network is called.
        if !adapters().iter().any(|a| a.wifi) {
            assert_eq!(wifi_name(), Ok(None));
        }
    }
    #[test]
    fn a_proxy_is_switched_and_the_rest_of_it_stays() {
        // Found by itself (8) and by a server (2), direct (1).
        assert_eq!(Proxy.means("11"), Some(Value::On(true)));
        assert_eq!(Proxy.aim(&Value::On(false), "11").unwrap(), "9");
        assert_eq!(Proxy.means("9"), Some(Value::On(false)));
        assert_eq!(Proxy.aim(&Value::On(false), "9").unwrap(), "9");
        // The two structures are as long as Windows' own.
        assert_eq!(size_of::<PerConnection>(), 16);
        assert_eq!(size_of::<PerConnectionList>(), 32);
    }
    #[test]
    fn a_network_that_was_numbered_is_the_same() {
        assert!(Join.fits("Home", "Home") && Join.fits("Home", "Home 2"));
        assert!(!Join.fits("Home", "Homer") && !Join.fits("Home", "Office"));
    }
    #[test]
    fn a_company_s_network_is_left_alone() {
        assert_eq!(Profile.aim(&Value::Pick(1), "07 2"), Err(Fault::Refused));
        assert_eq!(Profile.aim(&Value::Pick(1), "07 0").unwrap(), "07 1");
    }
}
