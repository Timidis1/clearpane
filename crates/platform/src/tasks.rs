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
use windows::Win32::Graphics::Dxgi::*;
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
}
#[derive(Clone, Debug, PartialEq, Default)]
pub struct Load {
    pub stats: Stats,
    pub drives: Vec<Drive>,
    /// 0–1; `None` when Windows does not tell.
    pub gpu: Option<f32>,
    pub gpu_memory: u64,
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
    _parent: usize,
    handles: u32,
    _session: u32,
    _key: usize,
    _sizes: [usize; 2],
    _page_faults: u32,
    _memory: [usize; 9],
    _counts: [i64; 3],
    read: i64,
    written: i64,
    _other: i64,
}
type Query = unsafe extern "system" fn(u32, *mut c_void, u32, *mut u32) -> i32;

/// 8-byte words, as the entries want to begin at such a place.
fn all(buf: &mut Vec<u64>) -> bool {
    static CALL: OnceLock<Option<Query>> = OnceLock::new();
    let find = || unsafe { GetProcAddress(GetModuleHandleW(w!("ntdll.dll")).ok()?, s!("NtQuerySystemInformation")).map(|f| std::mem::transmute::<_, Query>(f)) };
    let Some(call) = *CALL.get_or_init(find) else { return false };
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

/// What the graphics card is doing, by its parts and by process.
struct Gpu {
    query: PDH_HQUERY,
    engines: PDH_HCOUNTER,
    memory: PDH_HCOUNTER,
}
impl Gpu {
    fn new() -> Option<Gpu> {
        unsafe {
            let mut g = Gpu { query: Default::default(), engines: Default::default(), memory: Default::default() };
            (PdhOpenQueryW(None, 0, &mut g.query) == 0).then_some(())?;
            let a = PdhAddEnglishCounterW(g.query, w!(r"\GPU Engine(*)\Utilization Percentage"), 0, &mut g.engines);
            let b = PdhAddEnglishCounterW(g.query, w!(r"\GPU Adapter Memory(*)\Dedicated Usage"), 0, &mut g.memory);
            // The first reading has nothing to compare with.
            (a == 0 && b == 0 && PdhCollectQueryData(g.query) == 0).then_some(g)
        }
    }
    fn values(&self, c: PDH_HCOUNTER, buf: &mut Vec<u64>) -> Vec<(String, f64)> {
        const MORE: u32 = 0x8000_07D2;
        unsafe {
            let (mut size, mut n) = ((buf.len() * 8) as u32, 0);
            let mut to = |b: &mut Vec<u64>, size: &mut u32| PdhGetFormattedCounterArrayW(c, PDH_FMT_DOUBLE, size, &mut n, (!b.is_empty()).then_some(b.as_mut_ptr() as _));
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
    /// The whole, its memory in use, and the part of each process.
    fn read(&self, buf: &mut Vec<u64>) -> (f32, u64, HashMap<u32, f32>) {
        if unsafe { PdhCollectQueryData(self.query) } != 0 {
            return Default::default();
        }
        let (whole, by) = engines(&self.values(self.engines, buf));
        let memory = self.values(self.memory, buf).iter().map(|v| v.1 as u64).max().unwrap_or(0);
        (whole, memory, by)
    }
}
impl Drop for Gpu {
    fn drop(&mut self) {
        unsafe { PdhCloseQuery(self.query) };
    }
}
/// Names like `pid_1234_luid_0x0_0xC5F1_phys_0_eng_3_engtype_VideoDecode`. A card has many parts that work side by
/// side, so what counts is the busiest of them.
fn engines(v: &[(String, f64)]) -> (f32, HashMap<u32, f32>) {
    let (mut parts, mut by): (HashMap<&str, f64>, HashMap<u32, f32>) = Default::default();
    for (name, value) in v {
        let Some((pid, part)) = name.strip_prefix("pid_").and_then(|n| n.split_once('_')) else { continue };
        *parts.entry(part).or_default() += value;
        if let Ok(pid) = pid.parse() {
            let p = by.entry(pid).or_default();
            *p = p.max((*value / 100.0).clamp(0.0, 1.0) as f32);
        }
    }
    ((parts.into_values().fold(0.0, f64::max) / 100.0).clamp(0.0, 1.0) as f32, by)
}

#[derive(Default)]
struct Was {
    created: i64,
    used: i64,
    moved: i64,
    exe: String,
}
#[derive(Default)]
pub struct Sampler {
    stats: stats::Sampler,
    was: HashMap<u32, Was>,
    drives: HashMap<u32, DISK_PERFORMANCE>,
    at: Option<Instant>,
    gpu: Option<Option<Gpu>>,
    buf: Vec<u64>,
    pdh: Vec<u64>,
}
impl Sampler {
    pub fn read(&mut self) -> (Load, Vec<Proc>) {
        let now = Instant::now();
        let time = self.at.replace(now).map_or(0.0, |t| (now - t).as_secs_f64());
        let mut l = Load { stats: self.stats.sample(true, true), up_time: unsafe { GetTickCount64() } / 1000, ..Default::default() };
        let mut p = PERFORMANCE_INFORMATION { cb: size_of::<PERFORMANCE_INFORMATION>() as u32, ..Default::default() };
        if unsafe { GetPerformanceInfo(&mut p, p.cb) }.is_ok() {
            let page = p.PageSize as u64;
            l.committed = (p.CommitTotal as u64 * page, p.CommitLimit as u64 * page);
            l.cached = p.SystemCache as u64 * page;
            (l.processes, l.threads, l.handles) = (p.ProcessCount, p.ThreadCount, p.HandleCount);
        }
        l.drives = self.drives(time);
        let gpu = self.gpu.get_or_insert_with(Gpu::new);
        let mut by = HashMap::new();
        if let Some(g) = gpu {
            let (whole, memory, of) = g.read(&mut self.pdh);
            (l.gpu, l.gpu_memory, by) = (Some(whole), memory, of);
        }
        (l, self.processes(time, &by))
    }

    fn drives(&mut self, time: f64) -> Vec<Drive> {
        let mut out: Vec<(u32, Drive)> = vec![];
        for letter in stats::fixed() {
            let Some(n) = stats::drive(letter) else { continue };
            match out.iter_mut().find(|d| d.0 == n) {
                Some(d) => d.1.letters += &format!(" {letter}:"),
                None => out.push((n, Drive { letters: format!("{letter}:"), ..Default::default() })),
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
            }
            seen.insert(*n, now);
        }
        self.drives = seen;
        out.into_iter().map(|d| d.1).collect()
    }

    fn processes(&mut self, time: f64, gpu: &HashMap<u32, f32>) -> Vec<Proc> {
        let mut out = vec![];
        if !all(&mut self.buf) {
            return out;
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
                let (cpu, disk) = match &was {
                    Some(w) if time > 0.0 => (((used - w.used) as f64 / whole).clamp(0.0, 1.0) as f32, (moved - w.moved).max(0) as f64 / time),
                    _ => (0.0, 0.0),
                };
                let exe = was.map_or_else(|| process_path(pid).unwrap_or_default(), |w| w.exe);
                out.push(Proc { pid, image, exe: exe.clone(), cpu, memory: e.private.max(0) as u64, disk, gpu: gpu.get(&pid).copied().unwrap_or(0.0) });
                seen.insert(pid, Was { created: e.created, used, moved, exe });
            }
            if e.next == 0 {
                break;
            }
            at = unsafe { at.add(e.next as usize) };
        }
        self.was = seen;
        out
    }
}

/// The names of the graphics cards and their memory.
pub fn cards() -> Vec<(String, u64)> {
    unsafe {
        let Ok(f) = CreateDXGIFactory1::<IDXGIFactory1>() else { return vec![] };
        let all = (0..).map_while(|n| f.EnumAdapters1(n).ok()).filter_map(|a| a.GetDesc1().ok());
        // One of them is Windows itself.
        all.filter(|d| d.Flags & DXGI_ADAPTER_FLAG_SOFTWARE.0 as u32 == 0).map(|d| (crate::util::text(&d.Description), d.DedicatedVideoMemory as u64)).collect()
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
        let sum: f32 = v.iter().map(|p| p.cpu).sum();
        assert!(sum < 1.2, "{sum}");
    }
    #[test]
    fn the_busiest_part_of_the_card_counts() {
        let v = [("pid_10_luid_0_eng_0_engtype_3D", 30.0), ("pid_11_luid_0_eng_0_engtype_3D", 20.0), ("pid_10_luid_0_eng_1_engtype_Copy", 40.0), ("odd", 99.0)];
        let (whole, by) = engines(&v.map(|v| (v.0.to_string(), v.1)));
        assert_eq!((whole, by[&10], by[&11]), (0.5, 0.4, 0.2));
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
