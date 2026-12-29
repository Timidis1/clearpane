//! Every process with what it uses, and how busy each part of the computer is. Read only while somebody looks.
use crate::stats::{self, Stats};
use crate::util::process_path;
use smooth_core::procs::Proc;
use std::collections::HashMap;
use std::ffi::c_void;
use std::sync::OnceLock;
use std::time::Instant;
use windows::core::*;
use windows::Win32::Foundation::*;
use windows::Win32::NetworkManagement::IpHelper::*;
use windows::Win32::System::Ioctl::*;
use windows::Win32::System::LibraryLoader::{GetModuleHandleW, GetProcAddress};
use windows::Win32::System::Performance::*;
use windows::Win32::System::ProcessStatus::*;
use windows::Win32::System::SystemInformation::GetTickCount64;
use windows::Win32::System::Threading::*;

/// One physical drive.
#[derive(Clone, Debug, PartialEq, Default)]
pub struct Drive {
    pub letters: String,
    /// 0–1.
    pub busy: f32,
    /// Bytes per second.
    pub read: f64,
    pub write: f64,
    /// Which one it is for Windows.
    pub number: u32,
    /// How long it takes to answer, in milliseconds.
    pub answer: f64,
}
/// One way into the network.
#[derive(Clone, Debug, PartialEq, Default)]
pub struct Line {
    pub id: u64,
    pub name: String,
    /// The device.
    pub of: String,
    pub wifi: bool,
    /// Bytes per second.
    pub down: f64,
    pub up: f64,
    /// Bits per second at best.
    pub speed: u64,
}
/// One graphics card. `id` is what Windows calls it until the next start.
#[derive(Clone, Debug, PartialEq, Default)]
pub struct Card {
    pub id: i64,
    pub busy: f32,
    /// Its parts that do different work, by the name Windows has for them.
    pub parts: Vec<(String, f32)>,
    pub own: u64,
    pub shared: u64,
    /// Degrees Celsius.
    pub heat: Option<f32>,
}
/// What the memory is used for, in bytes.
#[derive(Clone, Copy, Debug, PartialEq, Default)]
pub struct Ram {
    pub packed: u64,
    pub changed: u64,
    pub standby: u64,
    pub free: u64,
    pub paged: u64,
    pub fixed: u64,
}
#[derive(Clone, Debug, PartialEq, Default)]
pub struct Load {
    pub stats: Stats,
    pub drives: Vec<Drive>,
    /// 0–1; `None` when Windows does not tell.
    pub gpu: Option<f32>,
    pub cards: Vec<Card>,
    pub lines: Vec<Line>,
    /// Each logical processor: all of its work, and that of Windows itself.
    pub cores: Vec<(f32, f32)>,
    /// How fast the processor runs, where 1 is what it was sold as.
    pub speed: f32,
    pub ram: Ram,
    pub processes: u32,
    pub threads: u32,
    pub handles: u32,
    /// Promised to programs, and how much there is to promise.
    pub committed: (u64, u64),
    pub cached: u64,
    /// Seconds since the computer was started.
    pub up_time: u64,
}

/// What Windows tells about a process, all of them at once and without asking for rights. The part that is used has
/// been the same since Windows Vista; the names are those of its documentation.
#[repr(C)]
struct Entry {
    next: u32,
    threads: u32,
    private: i64,
    _faults: [u32; 2],
    _cycles: u64,
    created: i64,
    user: i64,
    kernel: i64,
    image: UNICODE_STRING,
    _priority: i32,
    pid: usize,
    parent: usize,
    handles: u32,
    session: u32,
    _key: usize,
    _sizes: [usize; 2],
    _page_faults: u32,
    _memory: [usize; 9],
    _counts: [i64; 3],
    read: i64,
    written: i64,
    _other: i64,
}
/// The part about a thread that says what it waits for. They follow right after their process.
#[repr(C)]
struct Thread {
    _a: [u64; 8],
    _b: u32,
    state: u32,
    reason: u32,
    _c: u32,
}
type Query = unsafe extern "system" fn(u32, *mut c_void, u32, *mut u32) -> i32;

fn query() -> Option<Query> {
    static CALL: OnceLock<Option<Query>> = OnceLock::new();
    let find = || unsafe { GetProcAddress(GetModuleHandleW(w!("ntdll.dll")).ok()?, s!("NtQuerySystemInformation")).map(|f| std::mem::transmute::<_, Query>(f)) };
    *CALL.get_or_init(find)
}
/// 8-byte words, as the entries want to begin at such a place.
fn all(buf: &mut Vec<u64>) -> bool {
    let Some(call) = query() else { return false };
    if buf.is_empty() {
        buf.resize(1 << 16, 0);
    }
    for _ in 0..8 {
        let mut n = 0;
        // 5: all processes.
        match unsafe { call(5, buf.as_mut_ptr() as _, (buf.len() * 8) as u32, &mut n) } {
            0 => return true,
            // Too small. More may have been started when we ask again.
            r if r as u32 == 0xC000_0004 => buf.resize(n as usize / 8 + (8 << 10), 0),
            _ => return false,
        }
    }
    false
}

/// Counters Windows keeps for whoever asks. Some of them may be missing.
struct Counters {
    query: PDH_HQUERY,
    parts: Option<PDH_HCOUNTER>,
    own: Option<PDH_HCOUNTER>,
    shared: Option<PDH_HCOUNTER>,
    speed: Option<PDH_HCOUNTER>,
    changed: Option<PDH_HCOUNTER>,
    free: Option<PDH_HCOUNTER>,
    standby: [Option<PDH_HCOUNTER>; 3],
}
impl Counters {
    fn new() -> Option<Counters> {
        unsafe {
            let mut query = Default::default();
            (PdhOpenQueryW(None, 0, &mut query) == 0).then_some(())?;
            let add = |name: PCWSTR| {
                let mut c = Default::default();
                (PdhAddEnglishCounterW(query, name, 0, &mut c) == 0).then_some(c)
            };
            let c = Counters {
                query,
                parts: add(w!(r"\GPU Engine(*)\Utilization Percentage")),
                own: add(w!(r"\GPU Adapter Memory(*)\Dedicated Usage")),
                shared: add(w!(r"\GPU Adapter Memory(*)\Shared Usage")),
                speed: add(w!(r"\Processor Information(_Total)\% Processor Performance")),
                changed: add(w!(r"\Memory\Modified Page List Bytes")),
                free: add(w!(r"\Memory\Free & Zero Page List Bytes")),
                standby: [w!(r"\Memory\Standby Cache Core Bytes"), w!(r"\Memory\Standby Cache Normal Priority Bytes"), w!(r"\Memory\Standby Cache Reserve Bytes")].map(add),
            };
            // The first reading has nothing to compare with.
            PdhCollectQueryData(query);
            Some(c)
        }
    }
    fn values(&self, c: Option<PDH_HCOUNTER>, buf: &mut Vec<u64>) -> Vec<(String, f64)> {
        const MORE: u32 = 0x8000_07D2;
        /// A processor can be faster than it was sold as.
        const NO_CAP: u32 = 0x8000;
        let Some(c) = c else { return vec![] };
        unsafe {
            let (mut size, mut n) = ((buf.len() * 8) as u32, 0);
            let mut to = |b: &mut Vec<u64>, size: &mut u32| PdhGetFormattedCounterArrayW(c, PDH_FMT(PDH_FMT_DOUBLE.0 | NO_CAP), size, &mut n, (!b.is_empty()).then_some(b.as_mut_ptr() as _));
            let mut r = to(buf, &mut size);
            if r == MORE {
                buf.resize(size as usize / 8 + 512, 0);
                size = (buf.len() * 8) as u32;
                r = to(buf, &mut size);
            }
            if r != 0 || buf.is_empty() {
                return vec![];
            }
            let items = std::slice::from_raw_parts(buf.as_ptr() as *const PDH_FMT_COUNTERVALUE_ITEM_W, n as usize);
            items.iter().filter(|i| i.FmtValue.CStatus <= 1).map(|i| (i.szName.to_string().unwrap_or_default(), i.FmtValue.Anonymous.doubleValue)).collect()
        }
    }
    fn one(&self, c: Option<PDH_HCOUNTER>, buf: &mut Vec<u64>) -> f64 {
        self.values(c, buf).first().map_or(0.0, |v| v.1)
    }
}
impl Drop for Counters {
    fn drop(&mut self) {
        unsafe { PdhCloseQuery(self.query) };
    }
}
/// `0x00000000_0x0000C5F1_…` as one number.
fn card_of(s: &str) -> i64 {
    let mut it = s.split('_').map(|p| i64::from_str_radix(p.trim_start_matches("0x"), 16).unwrap_or(0));
    it.next().unwrap_or(0) << 32 | it.next().unwrap_or(0)
}
/// Names like `pid_1234_luid_0x0_0xC5F1_phys_0_eng_3_engtype_VideoDecode`. A card has many parts that work side by
/// side, so what counts is the busiest of them.
fn engines(v: &[(String, f64)]) -> (Vec<Card>, HashMap<u32, f32>) {
    let (mut parts, mut by): (HashMap<&str, f64>, HashMap<u32, f32>) = Default::default();
    for (name, value) in v {
        let Some((pid, part)) = name.strip_prefix("pid_").and_then(|n| n.split_once('_')) else { continue };
        *parts.entry(part).or_default() += value;
        if let Ok(pid) = pid.parse() {
            let p = by.entry(pid).or_default();
            *p = p.max((*value / 100.0).clamp(0.0, 1.0) as f32);
        }
    }
    let mut cards: Vec<Card> = vec![];
    for (part, value) in parts {
        let (id, kind) = (card_of(part.trim_start_matches("luid_")), part.rsplit_once("engtype_").map_or("", |p| p.1));
        let value = (value / 100.0).clamp(0.0, 1.0) as f32;
        let n = cards.iter().position(|c| c.id == id).unwrap_or_else(|| {
            cards.push(Card { id, ..Default::default() });
            cards.len() - 1
        });
        let c = &mut cards[n];
        c.busy = c.busy.max(value);
        match c.parts.iter_mut().find(|p| p.0 == kind) {
            Some(p) => p.1 = p.1.max(value),
            None => c.parts.push((kind.to_string(), value)),
        }
    }
    cards.sort_by_key(|c| c.id);
    cards.iter_mut().for_each(|c| c.parts.sort_by(|a, b| a.0.cmp(&b.0)));
    (cards, by)
}

/// All its work and that of Windows itself, for each logical processor, since the last time.
fn cores(was: &mut Vec<[i64; 3]>) -> Vec<(f32, f32)> {
    let Some(call) = query() else { return vec![] };
    // Idle, kernel with idle, user, and three we do not need.
    let mut b = vec![[0i64; 6]; 256];
    let mut n = 0;
    if unsafe { call(8, b.as_mut_ptr() as _, (b.len() * 48) as u32, &mut n) } != 0 {
        return vec![];
    }
    let now: Vec<[i64; 3]> = b[..n as usize / 48].iter().map(|b| [b[0], b[1], b[2]]).collect();
    let out = if was.len() == now.len() {
        let part = |(w, n): (&[i64; 3], &[i64; 3])| {
            let (idle, kernel, user) = (n[0] - w[0], n[1] - w[1], n[2] - w[2]);
            let all = (kernel + user).max(1) as f32;
            ((1.0 - idle as f32 / all).clamp(0.0, 1.0), ((kernel - idle) as f32 / all).clamp(0.0, 1.0))
        };
        was.iter().zip(&now).map(part).collect()
    } else {
        vec![]
    };
    *was = now;
    out
}

/// What a process has received and sent, and whether it was told to go easy. Not everybody lets us know.
fn quiet(pid: u32) -> Option<(u64, bool)> {
    type Ask = unsafe extern "system" fn(HANDLE, u32, *mut c_void, u32, *mut u32) -> i32;
    static CALL: OnceLock<Option<Ask>> = OnceLock::new();
    let find = || unsafe { GetProcAddress(GetModuleHandleW(w!("ntdll.dll")).ok()?, s!("NtQueryInformationProcess")).map(|f| std::mem::transmute::<_, Ask>(f)) };
    let call = (*CALL.get_or_init(find))?;
    unsafe {
        let p = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid).ok()?;
        let mut moved = [0u64; 2];
        // 114: bytes over the network.
        let known = call(p, 114, moved.as_mut_ptr() as _, 16, std::ptr::null_mut()) == 0;
        let eco = crate::program::is_eco(p);
        let _ = CloseHandle(p);
        Some((if known { moved[0] + moved[1] } else { 0 }, eco))
    }
}

#[derive(Default)]
struct Was {
    created: i64,
    used: i64,
    moved: i64,
    net: u64,
    exe: String,
    built: &'static str,
}
#[derive(Default)]
pub struct Sampler {
    stats: stats::Sampler,
    was: HashMap<u32, Was>,
    drives: HashMap<u32, DISK_PERFORMANCE>,
    at: Option<Instant>,
    counters: Option<Option<Counters>>,
    cores: Vec<[i64; 3]>,
    lines: HashMap<u64, (u64, u64)>,
    heat: Option<crate::machine::Heat>,
    buf: Vec<u64>,
    pdh: Vec<u64>,
}
impl Sampler {
    pub fn read(&mut self) -> (Load, Vec<Proc>) {
        let now = Instant::now();
        let time = self.at.replace(now).map_or(0.0, |t| (now - t).as_secs_f64());
        let mut l = Load { stats: self.stats.sample(&crate::stats::Ask { disks: true, disk_activity: true, ..Default::default() }), up_time: unsafe { GetTickCount64() } / 1000, ..Default::default() };
        let mut p = PERFORMANCE_INFORMATION { cb: size_of::<PERFORMANCE_INFORMATION>() as u32, ..Default::default() };
        if unsafe { GetPerformanceInfo(&mut p, p.cb) }.is_ok() {
            let page = p.PageSize as u64;
            l.committed = (p.CommitTotal as u64 * page, p.CommitLimit as u64 * page);
            l.cached = p.SystemCache as u64 * page;
            (l.processes, l.threads, l.handles) = (p.ProcessCount, p.ThreadCount, p.HandleCount);
        }
        l.drives = self.drives(time);
        l.lines = self.lines(time);
        l.cores = cores(&mut self.cores);
        let mut by = HashMap::new();
        if let Some(c) = self.counters.get_or_insert_with(Counters::new) {
            unsafe { PdhCollectQueryData(c.query) };
            let b = &mut self.pdh;
            (l.cards, by) = engines(&c.values(c.parts, b));
            for (which, shared) in [(c.own, false), (c.shared, true)] {
                for (name, v) in c.values(which, b) {
                    if let Some(card) = l.cards.iter_mut().find(|c| c.id == card_of(name.trim_start_matches("luid_"))) {
                        *(if shared { &mut card.shared } else { &mut card.own }) = v as u64;
                    }
                }
            }
            l.gpu = c.parts.map(|_| l.cards.iter().map(|c| c.busy).fold(0.0, f32::max));
            l.speed = (c.one(c.speed, b) / 100.0) as f32;
            l.ram.changed = c.one(c.changed, b) as u64;
            l.ram.free = c.one(c.free, b) as u64;
            l.ram.standby = c.standby.iter().map(|s| c.one(*s, b) as u64).sum();
        }
        let heat = self.heat.get_or_insert_with(Default::default);
        l.cards.iter_mut().for_each(|c| c.heat = heat.of(c.id));
        let (all, packed) = self.processes(time, &by);
        l.ram.packed = packed;
        (l.ram.paged, l.ram.fixed) = (p.KernelPaged as u64 * p.PageSize as u64, p.KernelNonpaged as u64 * p.PageSize as u64);
        (l, all)
    }

    /// The real ones that are connected.
    fn lines(&mut self, time: f64) -> Vec<Line> {
        let mut out = vec![];
        let mut seen = HashMap::new();
        unsafe {
            let mut t = std::ptr::null_mut();
            if GetIfTable2(&mut t).is_err() || t.is_null() {
                return out;
            }
            let rows = std::slice::from_raw_parts((*t).Table.as_ptr(), (*t).NumEntries as usize);
            for r in rows.iter().filter(|r| r.InterfaceAndOperStatusFlags._bitfield & 1 != 0 && r.OperStatus.0 == 1 && matches!(r.Type, 6 | 71 | 243 | 244)) {
                let id = r.InterfaceLuid.Value;
                let (down, up) = self.lines.get(&id).filter(|_| time > 0.0).map_or((0.0, 0.0), |w| (r.InOctets.saturating_sub(w.0) as f64 / time, r.OutOctets.saturating_sub(w.1) as f64 / time));
                seen.insert(id, (r.InOctets, r.OutOctets));
                out.push(Line { id, name: crate::util::text(&r.Alias), of: crate::util::text(&r.Description), wifi: r.Type == 71, down, up, speed: r.ReceiveLinkSpeed.max(r.TransmitLinkSpeed) });
            }
            FreeMibTable(t as _);
        }
        self.lines = seen;
        out
    }

    fn drives(&mut self, time: f64) -> Vec<Drive> {
        let mut out: Vec<(u32, Drive)> = vec![];
        for letter in stats::fixed() {
            let Some(n) = stats::drive(letter) else { continue };
            match out.iter_mut().find(|d| d.0 == n) {
                Some(d) => d.1.letters += &format!(" {letter}:"),
                None => out.push((n, Drive { letters: format!("{letter}:"), number: n, ..Default::default() })),
            }
        }
        out.sort_by_key(|d| d.0);
        let mut seen = HashMap::new();
        for (n, d) in &mut out {
            let Some(now) = stats::performance(*n) else { continue };
            if let Some(was) = self.drives.get(n).filter(|_| time > 0.0) {
                d.busy = stats::busy((was.IdleTime, was.QueryTime), (now.IdleTime, now.QueryTime));
                d.read = (now.BytesRead - was.BytesRead).max(0) as f64 / time;
                d.write = (now.BytesWritten - was.BytesWritten).max(0) as f64 / time;
                let count = now.ReadCount.wrapping_sub(was.ReadCount) + now.WriteCount.wrapping_sub(was.WriteCount);
                d.answer = (now.ReadTime - was.ReadTime + now.WriteTime - was.WriteTime).max(0) as f64 / 1e4 / count.max(1) as f64;
            }
            seen.insert(*n, now);
        }
        self.drives = seen;
        out.into_iter().map(|d| d.1).collect()
    }

    fn processes(&mut self, time: f64, gpu: &HashMap<u32, f32>) -> (Vec<Proc>, u64) {
        let (mut out, mut packed) = (vec![], 0);
        if !all(&mut self.buf) {
            return (out, 0);
        }
        // Hundreds of nanoseconds, on all processors together.
        let whole = time * 1e7 * std::thread::available_parallelism().map_or(1, |n| n.get()) as f64;
        let mut seen = HashMap::with_capacity(self.was.len());
        let mut at = self.buf.as_ptr() as *const u8;
        loop {
            // SAFETY: Windows has filled the buffer with entries, each of which says where the next one is.
            let e = unsafe { &*(at as *const Entry) };
            let pid = e.pid as u32;
            // 0 is the time in which nothing happens.
            if pid != 0 {
                let (used, moved) = (e.user + e.kernel, e.read + e.written);
                // Numbers are given again to others.
                let was = self.was.remove(&pid).filter(|w| w.created == e.created);
                let image = unsafe { String::from_utf16_lossy(std::slice::from_raw_parts(e.image.Buffer.0, if e.image.Buffer.is_null() { 0 } else { e.image.Length as usize / 2 })) };
                if e.pid > 4 && image == "Memory Compression" {
                    packed = e._memory[1] as u64;
                }
                // SAFETY: as many as the entry says, right behind it.
                let threads = unsafe { std::slice::from_raw_parts((e as *const Entry).add(1) as *const Thread, e.threads as usize) };
                // Waiting, because it was stopped.
                let asleep = !threads.is_empty() && threads.iter().all(|t| t.state == 5 && t.reason == 5);
                let (net, eco) = quiet(pid).unwrap_or_default();
                let sent = was.as_ref().filter(|_| time > 0.0).map_or(0.0, |w| net.saturating_sub(w.net) as f64 / time);
                let (cpu, disk) = match &was {
                    Some(w) if time > 0.0 => (((used - w.used) as f64 / whole).clamp(0.0, 1.0) as f32, (moved - w.moved).max(0) as f64 / time),
                    _ => (0.0, 0.0),
                };
                let (exe, built) = was.map_or_else(|| (process_path(pid).unwrap_or_default(), crate::program::built(pid)), |w| (w.exe, w.built));
                out.push(Proc {
                    pid,
                    image,
                    exe: exe.clone(),
                    cpu,
                    memory: e.private.max(0) as u64,
                    disk,
                    gpu: gpu.get(&pid).copied().unwrap_or(0.0),
                    net: sent,
                    parent: e.parent as u32,
                    session: e.session,
                    threads: e.threads,
                    handles: e.handles,
                    created: e.created,
                    asleep,
                    eco,
                    hung: false,
                    built,
                });
                seen.insert(pid, Was { created: e.created, used, moved, net, exe, built });
            }
            if e.next == 0 {
                break;
            }
            at = unsafe { at.add(e.next as usize) };
        }
        self.was = seen;
        (out, packed)
    }
}

/// What came of ending a program.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum End {
    Done,
    /// Windows does not let us.
    Refused,
    /// The computer would stop with it.
    Needed,
}
/// End some processes at once. Nothing happens if Windows cannot do without one of them.
pub fn end(pids: &[u32]) -> End {
    let needed = |pid: u32| unsafe {
        let Ok(p) = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid) else { return false };
        let mut on = BOOL(0);
        let _ = IsProcessCritical(p, &mut on);
        let _ = CloseHandle(p);
        on.as_bool()
    };
    if pids.iter().any(|p| *p <= 4 || crate::wins::is_shell(*p) || needed(*p)) {
        return End::Needed;
    }
    // One may take others with it, so what counts is whether they are gone.
    let there = |pid: u32| unsafe {
        OpenProcess(PROCESS_SYNCHRONIZE, false, pid).is_ok_and(|p| {
            let on = WaitForSingleObject(p, 300) == WAIT_TIMEOUT;
            let _ = CloseHandle(p);
            on
        })
    };
    let failed: Vec<u32> = pids.iter().copied().filter(|p| !crate::wins::end(*p)).collect();
    if failed.into_iter().any(|p| there(p) || process_path(p).is_some()) {
        End::Refused
    } else {
        End::Done
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn we_are_in_the_list_and_use_something() {
        let mut s = Sampler::default();
        s.read();
        let t = Instant::now();
        while t.elapsed().as_millis() < 200 {
            std::hint::black_box((0..1000).sum::<u64>());
        }
        let (l, v) = s.read();
        let me = v.iter().find(|p| p.pid == std::process::id()).unwrap();
        assert!(me.exe.to_lowercase().ends_with(".exe") && me.exe.ends_with(&me.image), "{me:?}");
        assert!(me.cpu > 0.0 && me.cpu < 0.9 && me.memory > 100 << 10 && me.memory < 4 << 30, "{me:?}");
        assert!(l.processes as usize > 10 && v.len() > 10 && l.threads > l.processes && l.committed.0 < l.committed.1);
        assert!(me.threads > 0 && me.created > 0 && !me.asleep && me.parent != 0 && l.cores.len() == std::thread::available_parallelism().unwrap().get(), "{me:?} {}", l.cores.len());
        let sum: f32 = v.iter().map(|p| p.cpu).sum();
        assert!(sum < 1.2, "{sum}");
    }
    #[test]
    #[ignore]
    fn look() {
        let mut s = Sampler::default();
        for _ in 0..5 {
            let (l, v) = s.read();
            let n = l.cores.len().max(1) as f32;
            println!(
                "whole {:.3} cores {:.3} kernel {:.3} programs {:.3}",
                l.stats.cpu,
                l.cores.iter().map(|c| c.0).sum::<f32>() / n,
                l.cores.iter().map(|c| c.1).sum::<f32>() / n,
                v.iter().map(|p| p.cpu).sum::<f32>()
            );
            std::thread::sleep(std::time::Duration::from_secs(1));
        }
    }
    #[test]
    fn the_busiest_part_of_the_card_counts() {
        let v = [("pid_10_luid_0_eng_0_engtype_3D", 30.0), ("pid_11_luid_0_eng_0_engtype_3D", 20.0), ("pid_10_luid_0_eng_1_engtype_Copy", 40.0), ("odd", 99.0)];
        let (cards, by) = engines(&v.map(|v| (v.0.to_string(), v.1)));
        assert_eq!((cards.len(), cards[0].busy, by[&10], by[&11]), (1, 0.5, 0.4, 0.2));
        assert_eq!(cards[0].parts, [("3D".to_string(), 0.5), ("Copy".to_string(), 0.4)]);
        assert_eq!(card_of("0x00000001_0x0000C5F1_phys_0"), 0x1_0000_C5F1);
    }
    #[test]
    fn a_program_is_ended_and_the_desktop_is_not() {
        use std::os::windows::process::CommandExt;
        let mut c = std::process::Command::new("ping.exe").args(["-n", "30", "127.0.0.1"]).creation_flags(CREATE_NO_WINDOW.0).stdout(std::process::Stdio::null()).spawn().unwrap();
        assert_eq!(end(&[c.id()]), End::Done);
        assert!(!c.wait().unwrap().success());
        assert_eq!(end(&[4]), End::Needed);
    }
}
