//! What the computer is made of: processor, memory, drives, network adapters and graphics cards. None of it changes while
//! somebody looks, so it is read once.
use crate::stats;
use crate::util::{reg_bytes, reg_text, reg_u32, text};
use std::collections::HashMap;
use std::ffi::c_void;
use windows::core::*;
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Dxgi::*;
use windows::Win32::NetworkManagement::IpHelper::*;
use windows::Win32::Networking::WinSock::*;
use windows::Win32::Storage::FileSystem::*;
use windows::Win32::System::Ioctl::*;
use windows::Win32::System::Registry::HKEY_LOCAL_MACHINE;
use windows::Win32::System::SystemInformation::*;
use windows::Win32::System::Threading::{IsProcessorFeaturePresent, PF_VIRT_FIRMWARE_ENABLED};
use windows::Win32::System::IO::DeviceIoControl;

#[derive(Clone, Debug, PartialEq, Default)]
pub struct Processor {
    pub name: String,
    /// What it was sold as, in MHz.
    pub base: u32,
    pub sockets: u32,
    pub cores: u32,
    pub logical: u32,
    /// `None` when Windows does not tell.
    pub virtualization: Option<bool>,
    /// In bytes.
    pub caches: [u64; 3],
}
#[derive(Clone, Debug, PartialEq, Default)]
pub struct Memory {
    /// Transfers per second, in millions.
    pub speed: u32,
    pub slots: u32,
    pub used: u32,
    pub form: &'static str,
    /// Kept by the hardware, in bytes.
    pub reserved: u64,
}
#[derive(Clone, Debug, PartialEq, Default)]
pub struct Disk {
    pub model: String,
    /// SSD (NVMe), HDD and so on.
    pub kind: String,
    pub size: u64,
    pub formatted: u64,
    pub system: bool,
    pub paging: bool,
}
#[derive(Clone, Debug, PartialEq, Default)]
pub struct Adapter {
    pub suffix: String,
    pub v4: Vec<String>,
    pub v6: Vec<String>,
    /// Name and strength of the Wi-Fi.
    pub wifi: Option<(String, u32)>,
}
#[derive(Clone, Debug, PartialEq, Default)]
pub struct Graphics {
    pub id: i64,
    pub name: String,
    pub own: u64,
    pub shared: u64,
    pub driver: String,
    pub date: String,
    /// Bus, device and function.
    pub place: Option<[u32; 3]>,
    /// The DirectX it can do.
    pub level: &'static str,
}
#[derive(Clone, Debug, PartialEq, Default)]
pub struct Machine {
    pub processor: Processor,
    pub memory: Memory,
    pub disks: HashMap<u32, Disk>,
    pub adapters: HashMap<u64, Adapter>,
    pub cards: Vec<Graphics>,
    /// How long the firmware took at the last start, in milliseconds.
    pub post: Option<u32>,
}
pub fn machine() -> Machine {
    Machine {
        processor: processor(),
        memory: memory(),
        disks: disks(),
        adapters: adapters(),
        cards: cards(),
        post: reg_u32(HKEY_LOCAL_MACHINE, r"SYSTEM\CurrentControlSet\Control\Session Manager\Power", "FwPOSTTime").filter(|t| *t > 0),
    }
}

fn processor() -> Processor {
    let mut p = Processor {
        name: crate::prefs::processor(),
        base: reg_u32(HKEY_LOCAL_MACHINE, r"HARDWARE\DESCRIPTION\System\CentralProcessor\0", "~MHz").unwrap_or(0),
        logical: std::thread::available_parallelism().map_or(1, |n| n.get() as u32),
        virtualization: Some(unsafe { IsProcessorFeaturePresent(PF_VIRT_FIRMWARE_ENABLED) }.as_bool()),
        ..Default::default()
    };
    unsafe {
        let mut n = 0;
        let _ = GetLogicalProcessorInformationEx(RelationAll, None, &mut n);
        let mut b = vec![0u64; n as usize / 8 + 1];
        if GetLogicalProcessorInformationEx(RelationAll, Some(b.as_mut_ptr() as _), &mut n).is_ok() {
            let (from, mut at) = (b.as_ptr() as *const u8, 0);
            while at < n as usize {
                let i = &*(from.add(at) as *const SYSTEM_LOGICAL_PROCESSOR_INFORMATION_EX);
                let kind = i.Relationship;
                if kind == RelationProcessorCore {
                    p.cores += 1;
                } else if kind == RelationProcessorPackage {
                    p.sockets += 1;
                } else if kind == RelationCache {
                    let c = &i.Anonymous.Cache;
                    if let Some(sum) = (c.Level as usize).checked_sub(1).and_then(|l| p.caches.get_mut(l)) {
                        *sum += c.CacheSize as u64;
                    }
                }
                at += (i.Size as usize).max(8);
            }
        }
    }
    // While Windows itself runs on top of a hypervisor the processor no longer says so.
    if p.virtualization == Some(false) && hypervisor() {
        p.virtualization = Some(true);
    }
    p
}
fn hypervisor() -> bool {
    #[cfg(target_arch = "x86_64")]
    return std::arch::x86_64::__cpuid(1).ecx >> 31 & 1 == 1;
    #[cfg(not(target_arch = "x86_64"))]
    false
}

fn memory() -> Memory {
    let mut m = Memory::default();
    unsafe {
        let mut there = 0u64;
        let mut s = MEMORYSTATUSEX { dwLength: size_of::<MEMORYSTATUSEX>() as u32, ..Default::default() };
        if GetPhysicallyInstalledSystemMemory(&mut there).is_ok() && GlobalMemoryStatusEx(&mut s).is_ok() {
            m.reserved = (there * 1024).saturating_sub(s.ullTotalPhys);
        }
        // What the firmware says about the parts.
        let which = FIRMWARE_TABLE_PROVIDER(u32::from_be_bytes(*b"RSMB"));
        let n = GetSystemFirmwareTable(which, 0, None);
        let mut b = vec![0u8; n as usize];
        if n > 8 && GetSystemFirmwareTable(which, 0, Some(&mut b)) == n {
            modules(&b[8..], &mut m);
        }
    }
    m
}
/// The entries about memory. Each has a fixed part, whose length it says, and then texts up to two zeros.
fn modules(mut b: &[u8], m: &mut Memory) {
    while b.len() >= 4 {
        let len = b[1] as usize;
        if len < 4 || len > b.len() {
            return;
        }
        let word = |at: usize| if at + 2 <= len { u16::from_le_bytes([b[at], b[at + 1]]) } else { 0 };
        if b[0] == 17 {
            m.slots += 1;
            if word(0x0C) != 0 {
                m.used += 1;
                m.speed = m.speed.max(match word(0x20) {
                    0 | 0xFFFF => word(0x15),
                    v => v,
                } as u32);
                m.form = match b.get(0x0E) {
                    Some(9) => "DIMM",
                    Some(13) => "SODIMM",
                    Some(11) => "Row of chips",
                    Some(16) => "Die",
                    _ => m.form,
                };
            }
        }
        let Some(end) = b[len..].windows(2).position(|w| w == [0, 0]) else { return };
        b = &b[len + end + 2..];
    }
}

fn device(path: &str) -> Option<HANDLE> {
    unsafe { CreateFileW(&HSTRING::from(path), 0, FILE_SHARE_READ | FILE_SHARE_WRITE, None, OPEN_EXISTING, Default::default(), None).ok() }
}
fn property(h: HANDLE, id: STORAGE_PROPERTY_ID) -> Vec<u64> {
    let q = STORAGE_PROPERTY_QUERY { PropertyId: id, ..Default::default() };
    let (mut b, mut n) = (vec![0u64; 256], 0);
    let r = unsafe { DeviceIoControl(h, IOCTL_STORAGE_QUERY_PROPERTY, Some(&q as *const _ as _), size_of_val(&q) as u32, Some(b.as_mut_ptr() as _), (b.len() * 8) as u32, Some(&mut n), None) };
    if r.is_err() || n < 12 {
        b.clear();
    }
    b
}
fn disks() -> HashMap<u32, Disk> {
    let mut out: HashMap<u32, Disk> = HashMap::new();
    let windows = std::env::var("SystemDrive").unwrap_or("C:".into()).to_uppercase();
    // Several texts, each with a zero behind it.
    let paging = reg_bytes(HKEY_LOCAL_MACHINE, r"SYSTEM\CurrentControlSet\Control\Session Manager\Memory Management", "ExistingPageFiles").unwrap_or_default();
    let paging = String::from_utf16_lossy(&paging.as_chunks::<2>().0.iter().map(|c| u16::from_le_bytes(*c)).collect::<Vec<_>>()).to_uppercase();
    for v in stats::disks() {
        let Some(n) = stats::drive(v.letter) else { continue };
        let d = out.entry(n).or_insert_with(|| disk(n));
        d.formatted += v.total;
        d.system |= windows.starts_with(v.letter);
        d.paging |= paging.contains(&format!("{}:", v.letter));
    }
    out
}
fn disk(n: u32) -> Disk {
    let mut d = Disk::default();
    let Some(h) = device(&format!(r"\\.\PhysicalDrive{n}")) else { return d };
    unsafe {
        let b = property(h, StorageDeviceProperty);
        let mut bus = "";
        if !b.is_empty() {
            let i = &*(b.as_ptr() as *const STORAGE_DEVICE_DESCRIPTOR);
            let all = std::slice::from_raw_parts(b.as_ptr() as *const u8, b.len() * 8);
            let at = i.ProductIdOffset as usize;
            if at > 0 && at < all.len() {
                d.model = String::from_utf8_lossy(all[at..].split(|c| *c == 0).next().unwrap_or_default()).trim().to_string();
            }
            bus = match i.BusType.0 {
                17 => "NVMe",
                11 | 3 => "SATA",
                7 => "USB",
                10 => "SAS",
                12 | 13 => "SD",
                _ => "",
            };
        }
        let b = property(h, StorageDeviceSeekPenaltyProperty);
        let turns = (!b.is_empty()).then(|| (*(b.as_ptr() as *const DEVICE_SEEK_PENALTY_DESCRIPTOR)).IncursSeekPenalty);
        d.kind = [turns.map_or("", |t| if t { "HDD" } else { "SSD" }), bus].into_iter().filter(|s| !s.is_empty()).collect::<Vec<_>>().join(", ");
        let (mut g, mut got) = (DISK_GEOMETRY_EX::default(), 0);
        if DeviceIoControl(h, IOCTL_DISK_GET_DRIVE_GEOMETRY_EX, None, 0, Some(&mut g as *mut _ as _), size_of_val(&g) as u32, Some(&mut got), None).is_ok() {
            d.size = g.DiskSize as u64;
        }
        let _ = CloseHandle(h);
    }
    d
}

fn adapters() -> HashMap<u64, Adapter> {
    let mut out = HashMap::new();
    let (mut b, mut n) = (vec![0u64; 4096], 4096 * 8);
    unsafe {
        let ask = |b: &mut Vec<u64>, n: &mut u32| GetAdaptersAddresses(AF_UNSPEC.0 as u32, Default::default(), None, Some(b.as_mut_ptr() as _), n);
        let mut r = ask(&mut b, &mut n);
        if r == ERROR_BUFFER_OVERFLOW.0 {
            b.resize(n as usize / 8 + 512, 0);
            n = (b.len() * 8) as u32;
            r = ask(&mut b, &mut n);
        }
        if r != 0 {
            return out;
        }
        let mut a = b.as_ptr() as *const IP_ADAPTER_ADDRESSES_LH;
        while let Some(i) = a.as_ref() {
            let mut x = Adapter { suffix: if i.DnsSuffix.is_null() { String::new() } else { i.DnsSuffix.to_string().unwrap_or_default() }, ..Default::default() };
            let mut u = i.FirstUnicastAddress;
            while let Some(v) = u.as_ref() {
                if let Some(s) = v.Address.lpSockaddr.as_ref() {
                    match s.sa_family {
                        AF_INET => x.v4.push(std::net::Ipv4Addr::from((*(v.Address.lpSockaddr as *const SOCKADDR_IN)).sin_addr.S_un.S_addr.to_ne_bytes()).to_string()),
                        AF_INET6 => x.v6.push(std::net::Ipv6Addr::from((*(v.Address.lpSockaddr as *const SOCKADDR_IN6)).sin6_addr.u.Byte).to_string()),
                        _ => {}
                    }
                }
                u = v.Next;
            }
            if i.IfType == 71 && !x.v4.is_empty() {
                x.wifi = crate::net::joined();
            }
            out.insert(i.Luid.Value, x);
            a = i.Next;
        }
    }
    out
}

fn luid(id: i64) -> LUID {
    LUID { LowPart: id as u32, HighPart: (id >> 32) as i32 }
}
fn cards() -> Vec<Graphics> {
    const CLASS: &str = r"SYSTEM\CurrentControlSet\Control\Class\{4d36e968-e325-11ce-bfc1-08002be10318}";
    let mut out = vec![];
    unsafe {
        let Ok(f) = CreateDXGIFactory1::<IDXGIFactory1>() else { return out };
        for a in (0..).map_while(|n| f.EnumAdapters1(n).ok()) {
            let Ok(d) = a.GetDesc1() else { continue };
            // One of them is Windows itself.
            if d.Flags & DXGI_ADAPTER_FLAG_SOFTWARE.0 as u32 != 0 {
                continue;
            }
            let (id, name) = ((d.AdapterLuid.HighPart as i64) << 32 | d.AdapterLuid.LowPart as i64, text(&d.Description));
            let key = (0..32).map(|n| format!(r"{CLASS}\{n:04}")).find(|k| reg_text(HKEY_LOCAL_MACHINE, k, "DriverDesc").is_some_and(|s| s == name));
            let of = |v| key.as_ref().and_then(|k| reg_text(HKEY_LOCAL_MACHINE, k, v)).unwrap_or_default();
            // 6: where it is plugged in.
            let place = Gate::open(id).and_then(|g| g.ask(6, [0u32; 3]));
            out.push(Graphics { id, name, own: d.DedicatedVideoMemory as u64, shared: d.SharedSystemMemory as u64, driver: of("DriverVersion"), date: of("DriverDate"), place, level: level(id, &a) });
        }
    }
    out
}

/// Trying it out takes a moment, and it never changes.
fn level(id: i64, a: &IDXGIAdapter1) -> &'static str {
    use windows::Win32::Graphics::Direct3D::*;
    use windows::Win32::Graphics::Direct3D11::*;
    static KNOWN: std::sync::Mutex<Vec<(i64, &str)>> = std::sync::Mutex::new(vec![]);
    let mut known = KNOWN.lock().unwrap_or_else(|e| e.into_inner());
    if let Some(k) = known.iter().find(|k| k.0 == id) {
        return k.1;
    }
    let mut l = D3D_FEATURE_LEVEL::default();
    let want = [D3D_FEATURE_LEVEL_12_1, D3D_FEATURE_LEVEL_12_0, D3D_FEATURE_LEVEL_11_1, D3D_FEATURE_LEVEL_11_0, D3D_FEATURE_LEVEL_10_0];
    let _ = unsafe { D3D11CreateDevice(a, D3D_DRIVER_TYPE_UNKNOWN, HMODULE::default(), Default::default(), Some(&want), D3D11_SDK_VERSION, None, Some(&mut l), None) };
    let name = match l {
        D3D_FEATURE_LEVEL_12_1 => "12 (FL 12.1)",
        D3D_FEATURE_LEVEL_12_0 => "12 (FL 12.0)",
        D3D_FEATURE_LEVEL_11_1 => "11.1",
        D3D_FEATURE_LEVEL_11_0 => "11",
        D3D_FEATURE_LEVEL_10_0 => "10",
        _ => "",
    };
    known.push((id, name));
    name
}

/// The door to the driver of a graphics card.
struct Gate(u32);
type Call = unsafe extern "system" fn(*mut c_void) -> i32;
fn gdi(name: PCSTR) -> Option<Call> {
    use windows::Win32::System::LibraryLoader::{GetProcAddress, LoadLibraryW};
    unsafe { GetProcAddress(LoadLibraryW(w!("gdi32.dll")).ok()?, name).map(|f| std::mem::transmute::<_, Call>(f)) }
}
/// Whether a card can keep its own list of what to do, and if so whether it does unless somebody says otherwise.
pub fn scheduling() -> Option<bool> {
    // 70: what came with that. Its bits: it can, it does, and it does by itself.
    const WDDM27: u32 = 70;
    let all = unsafe {
        let f = CreateDXGIFactory1::<IDXGIFactory1>().ok()?;
        (0..).map_while(|n| f.EnumAdapters1(n).ok()).filter_map(|a| a.GetDesc1().ok()).collect::<Vec<_>>()
    };
    let bits = |d: &DXGI_ADAPTER_DESC1| Gate::open((d.AdapterLuid.HighPart as i64) << 32 | d.AdapterLuid.LowPart as i64)?.ask(WDDM27, 0u32);
    all.iter().filter(|d| d.Flags & DXGI_ADAPTER_FLAG_SOFTWARE.0 as u32 == 0).filter_map(bits).find(|b| b & 1 != 0).map(|b| b & 4 != 0)
}
impl Gate {
    fn open(id: i64) -> Option<Gate> {
        #[repr(C)]
        struct Open {
            luid: LUID,
            handle: u32,
        }
        let mut o = Open { luid: luid(id), handle: 0 };
        (unsafe { gdi(s!("D3DKMTOpenAdapterFromLuid"))?(&mut o as *mut _ as _) } == 0).then_some(Gate(o.handle))
    }
    fn ask<T>(&self, what: u32, mut to: T) -> Option<T> {
        #[repr(C)]
        struct Query {
            handle: u32,
            what: u32,
            to: *mut c_void,
            size: u32,
        }
        let mut q = Query { handle: self.0, what, to: &mut to as *mut T as _, size: size_of::<T>() as u32 };
        (unsafe { gdi(s!("D3DKMTQueryAdapterInfo"))?(&mut q as *mut _ as _) } == 0).then_some(to)
    }
}
impl Drop for Gate {
    fn drop(&mut self) {
        if let Some(f) = gdi(s!("D3DKMTCloseAdapter")) {
            unsafe { f(&mut self.0 as *mut _ as _) };
        }
    }
}
/// How warm the graphics cards are.
#[derive(Default)]
pub(crate) struct Heat(HashMap<i64, Option<Gate>>);
impl Heat {
    pub fn of(&mut self, id: i64) -> Option<f32> {
        #[repr(C)]
        #[derive(Default)]
        struct Now {
            which: u32,
            _clocks: [u64; 5],
            _fan: u32,
            _power: u32,
            /// Tenths of a degree.
            heat: u32,
            _state: u8,
        }
        let g = self.0.entry(id).or_insert_with(|| Gate::open(id)).as_ref()?;
        // 62: what the driver measures.
        g.ask(62, Now::default()).map(|n| n.heat as f32 / 10.0).filter(|h| *h > 0.0 && *h < 200.0)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn memory_is_read_from_what_the_firmware_says() {
        let mut one = vec![17u8, 0x28, 0, 0];
        one.resize(0x28, 0);
        (one[0x0C], one[0x0E]) = (1, 9);
        one[0x15..0x17].copy_from_slice(&4800u16.to_le_bytes());
        one[0x20..0x22].copy_from_slice(&6000u16.to_le_bytes());
        let mut empty = vec![17u8, 0x28, 0, 0];
        empty.resize(0x28, 0);
        let mut b = vec![0u8, 5, 0, 0, 1, b'x', 0, 0];
        b.extend(one.iter().chain(b"A\0B\0\0"));
        b.extend(empty.iter().chain(&[0, 0]));
        // Cut off.
        b.extend([17, 0x28, 0]);
        let mut m = Memory::default();
        modules(&b, &mut m);
        assert_eq!((m.slots, m.used, m.speed, m.form), (2, 1, 6000, "DIMM"));
    }
    #[test]
    fn there_is_a_processor() {
        let p = processor();
        assert!(p.cores > 0 && p.sockets > 0 && p.logical >= p.cores, "{p:?}");
    }
    #[test]
    #[ignore]
    fn look() {
        let t = std::time::Instant::now();
        let m = machine();
        println!("{m:#?}\nafter {:?}", t.elapsed());
        let mut h = Heat::default();
        m.cards.iter().for_each(|c| println!("{} {:?}", c.name, h.of(c.id)));
    }
}
