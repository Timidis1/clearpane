//! One running program: what is known about it, and what can be changed while it runs.
use crate::util::process_path;
use std::collections::HashMap;
use std::ffi::c_void;
use windows::core::*;
use windows::Win32::Foundation::*;
use windows::Win32::Security::*;
use windows::Win32::System::RemoteDesktop::*;
use windows::Win32::System::SystemInformation::*;
use windows::Win32::System::Threading::*;

/// From the least to the most important, as Windows orders them.
pub const RANKS: [PROCESS_CREATION_FLAGS; 6] = [IDLE_PRIORITY_CLASS, BELOW_NORMAL_PRIORITY_CLASS, NORMAL_PRIORITY_CLASS, ABOVE_NORMAL_PRIORITY_CLASS, HIGH_PRIORITY_CLASS, REALTIME_PRIORITY_CLASS];

#[derive(Clone, Debug, PartialEq, Default)]
pub struct About {
    pub pid: u32,
    pub command: String,
    /// x64, x86 or ARM64.
    pub built: &'static str,
    /// It may do everything; `None` when Windows does not tell.
    pub admin: Option<bool>,
    /// Its place in [`RANKS`].
    pub rank: Option<usize>,
    /// The processors it may use, and those there are, a bit for each.
    pub cores: Option<(u64, u64)>,
    /// Old programs may believe they write where they must not. `None`: not for this one.
    pub pretend: Option<bool>,
    pub publisher: String,
    pub version: String,
}

struct Open(HANDLE);
impl Open {
    fn new(pid: u32, may: PROCESS_ACCESS_RIGHTS) -> Option<Open> {
        unsafe { OpenProcess(may, false, pid) }.ok().map(Open)
    }
    /// Only if it is still the one that was meant.
    fn same(pid: u32, created: i64, may: PROCESS_ACCESS_RIGHTS) -> Option<Open> {
        Open::new(pid, may | PROCESS_QUERY_LIMITED_INFORMATION).filter(|p| born(p.0) == Some(created))
    }
}
impl Drop for Open {
    fn drop(&mut self) {
        unsafe {
            let _ = CloseHandle(self.0);
        }
    }
}
fn born(p: HANDLE) -> Option<i64> {
    let (mut a, mut b, mut c, mut d) = Default::default();
    unsafe { GetProcessTimes(p, &mut a, &mut b, &mut c, &mut d) }.ok()?;
    Some((a.dwHighDateTime as i64) << 32 | a.dwLowDateTime as i64)
}

fn made_for(p: HANDLE) -> &'static str {
    let (mut of, mut here) = Default::default();
    if unsafe { IsWow64Process2(p, &mut of, Some(&mut here)) }.is_err() {
        return "";
    }
    match if of == IMAGE_FILE_MACHINE_UNKNOWN { here } else { of } {
        IMAGE_FILE_MACHINE_AMD64 => "x64",
        IMAGE_FILE_MACHINE_I386 => "x86",
        IMAGE_FILE_MACHINE_ARM64 => "ARM64",
        _ => "",
    }
}
pub(crate) fn built(pid: u32) -> &'static str {
    Open::new(pid, PROCESS_QUERY_LIMITED_INFORMATION).map_or("", |p| made_for(p.0))
}
pub fn about(pid: u32) -> About {
    let mut a = About { pid, ..Default::default() };
    let Some(p) = Open::new(pid, PROCESS_QUERY_LIMITED_INFORMATION) else { return a };
    unsafe {
        a.command = command(p.0).unwrap_or_default();
        a.built = made_for(p.0);
        let r = GetPriorityClass(p.0);
        a.rank = RANKS.iter().position(|x| x.0 == r);
        let (mut mine, mut all) = (0, 0);
        a.cores = GetProcessAffinityMask(p.0, &mut mine, &mut all).is_ok().then_some((mine as u64, all as u64));
        let mut t = HANDLE::default();
        if OpenProcessToken(p.0, TOKEN_QUERY, &mut t).is_ok() {
            a.admin = flag(t, TokenElevation);
            a.pretend = flag(t, TokenVirtualizationAllowed).filter(|on| *on).and_then(|_| flag(t, TokenVirtualizationEnabled));
            let _ = CloseHandle(t);
        }
    }
    if let Some(exe) = process_path(pid) {
        a.publisher = crate::wins::says(&exe, "CompanyName").unwrap_or_default();
        a.version = crate::wins::says(&exe, "FileVersion").unwrap_or_default();
    }
    a
}
unsafe fn flag(t: HANDLE, what: TOKEN_INFORMATION_CLASS) -> Option<bool> {
    let (mut v, mut n) = (0u32, 0);
    unsafe { GetTokenInformation(t, what, Some(&mut v as *mut _ as _), 4, &mut n) }.ok().map(|_| v != 0)
}
/// What it was started with.
fn command(p: HANDLE) -> Option<String> {
    use windows::Win32::System::LibraryLoader::{GetModuleHandleW, GetProcAddress};
    type Ask = unsafe extern "system" fn(HANDLE, u32, *mut c_void, u32, *mut u32) -> i32;
    unsafe {
        let call = GetProcAddress(GetModuleHandleW(w!("ntdll.dll")).ok()?, s!("NtQueryInformationProcess")).map(|f| std::mem::transmute::<_, Ask>(f))?;
        let (mut b, mut n) = (vec![0u64; 8200], 0);
        // 60: a text, and its letters behind it.
        (call(p, 60, b.as_mut_ptr() as _, (b.len() * 8) as u32, &mut n) == 0).then_some(())?;
        let s = &*(b.as_ptr() as *const UNICODE_STRING);
        (!s.Buffer.is_null()).then(|| String::from_utf16_lossy(std::slice::from_raw_parts(s.Buffer.0, s.Length as usize / 2)).trim().to_string())
    }
}

pub(crate) fn is_eco(p: HANDLE) -> bool {
    let mut s = PROCESS_POWER_THROTTLING_STATE { Version: 1, ..Default::default() };
    let ok = unsafe { GetProcessInformation(p, ProcessPowerThrottling, &mut s as *mut _ as _, size_of_val(&s) as u32) }.is_ok();
    // Windows shows the leaf only for those that also stand at the end of the line.
    ok && s.StateMask & 1 != 0 && unsafe { GetPriorityClass(p) } == IDLE_PRIORITY_CLASS.0
}

/// A change to programs that run. Each is meant by its number and by when it was started.
#[derive(Clone, Debug, PartialEq)]
pub enum Change {
    End,
    /// Place in [`RANKS`].
    Rank(usize),
    /// A bit for each processor.
    Cores(u64),
    Eco(bool),
    Pretend(bool),
}
pub type Who = Vec<(u32, i64)>;

/// Whether it was done for all of them.
pub fn change(who: &Who, c: &Change) -> bool {
    // All of them have to be tried, whatever comes of the first.
    let failed = who.iter().filter(|(pid, created)| !one(*pid, *created, c)).count();
    failed == 0
}
fn one(pid: u32, created: i64, c: &Change) -> bool {
    if let Change::Pretend(on) = c {
        return pretend(pid, created, *on);
    }
    if *c == Change::End {
        // Gone already is as good.
        let Some(_p) = Open::same(pid, created, PROCESS_QUERY_LIMITED_INFORMATION) else { return process_path(pid).is_none() };
        return crate::tasks::end(&[pid]) == crate::tasks::End::Done;
    }
    let Some(p) = Open::same(pid, created, PROCESS_SET_INFORMATION) else { return false };
    unsafe {
        match c {
            Change::Rank(n) => RANKS.get(*n).is_some_and(|r| {
                // Without the right to it Windows gives a little less and says nothing.
                SetPriorityClass(p.0, *r).is_ok() && GetPriorityClass(p.0) == r.0
            }),
            Change::Cores(m) => *m != 0 && SetProcessAffinityMask(p.0, *m as usize).is_ok(),
            Change::Eco(on) => {
                let s = PROCESS_POWER_THROTTLING_STATE { Version: 1, ControlMask: *on as u32, StateMask: *on as u32 };
                SetPriorityClass(p.0, if *on { IDLE_PRIORITY_CLASS } else { NORMAL_PRIORITY_CLASS }).is_ok()
                    && SetProcessInformation(p.0, ProcessPowerThrottling, &s as *const _ as _, size_of_val(&s) as u32).is_ok()
            }
            Change::End | Change::Pretend(_) => false,
        }
    }
}
fn pretend(pid: u32, created: i64, on: bool) -> bool {
    let Some(p) = Open::same(pid, created, PROCESS_QUERY_LIMITED_INFORMATION) else { return false };
    unsafe {
        let mut t = HANDLE::default();
        if OpenProcessToken(p.0, TOKEN_ADJUST_DEFAULT, &mut t).is_err() {
            return false;
        }
        let v = on as u32;
        let ok = SetTokenInformation(t, TokenVirtualizationEnabled, &v as *const _ as _, 4).is_ok();
        let _ = CloseHandle(t);
        ok
    }
}

/// Everything the program has in memory, written to a file for whoever looks for a mistake in it.
pub fn dump(pid: u32) -> Option<String> {
    use std::os::windows::io::AsRawHandle;
    use windows::Win32::System::Diagnostics::Debug::*;
    let p = Open::new(pid, PROCESS_QUERY_INFORMATION | PROCESS_VM_READ | PROCESS_DUP_HANDLE)?;
    let name = process_path(pid).map(|e| crate::util::file_stem(&e)).unwrap_or_default();
    let to = std::env::temp_dir().join(format!("{name} ({pid}).dmp"));
    let f = std::fs::File::create(&to).ok()?;
    let how = MiniDumpWithFullMemory | MiniDumpWithHandleData | MiniDumpWithUnloadedModules | MiniDumpWithFullMemoryInfo | MiniDumpWithThreadInfo;
    let ok = unsafe { MiniDumpWriteDump(p.0, pid, HANDLE(f.as_raw_handle()), how, None, None, None) }.is_ok();
    drop(f);
    if !ok {
        let _ = std::fs::remove_file(&to);
    }
    ok.then(|| to.to_string_lossy().into_owned())
}

/// What a program that does not answer is waiting for: other processes, by their numbers. Whether they wait for each
/// other, so that nothing will ever happen, comes second.
pub fn waits_for(pid: u32) -> (Vec<u32>, bool) {
    use windows::Win32::System::Diagnostics::Debug::*;
    use windows::Win32::System::Diagnostics::ToolHelp::*;
    let (mut out, mut stuck) = (vec![], false);
    unsafe {
        let s = OpenThreadWaitChainSession(Default::default(), None);
        if s.is_null() {
            return (out, stuck);
        }
        if let Ok(all) = CreateToolhelp32Snapshot(TH32CS_SNAPTHREAD, 0) {
            let mut e = THREADENTRY32 { dwSize: size_of::<THREADENTRY32>() as u32, ..Default::default() };
            let mut more = Thread32First(all, &mut e).is_ok();
            while more {
                if e.th32OwnerProcessID == pid {
                    let mut v = [WAITCHAIN_NODE_INFO::default(); WCT_MAX_NODE_COUNT as usize];
                    let (mut n, mut round) = (v.len() as u32, BOOL(0));
                    if GetThreadWaitChain(
                        s,
                        None,
                        WAIT_CHAIN_THREAD_OPTIONS(WCT_OUT_OF_PROC_FLAG.0 | WCT_OUT_OF_PROC_CS_FLAG.0 | WCT_OUT_OF_PROC_COM_FLAG.0),
                        e.th32ThreadID,
                        &mut n,
                        v.as_mut_ptr(),
                        &mut round,
                    )
                    .is_ok()
                    {
                        stuck |= round.as_bool();
                        for i in v.iter().take(n as usize).filter(|i| i.ObjectType == WctThreadType) {
                            let to = i.Anonymous.ThreadObject.ProcessId;
                            if to != pid && to != 0 && !out.contains(&to) {
                                out.push(to);
                            }
                        }
                    }
                }
                more = Thread32Next(all, &mut e).is_ok();
            }
            let _ = CloseHandle(all);
        }
        CloseThreadWaitChainSession(s);
    }
    (out, stuck)
}

/// Whose process it is, for all of them.
pub fn owners() -> HashMap<u32, String> {
    let (mut out, mut names): (HashMap<u32, String>, HashMap<String, String>) = Default::default();
    unsafe {
        let (mut v, mut n) = (std::ptr::null_mut(), 0);
        if WTSEnumerateProcessesW(None, 0, 1, &mut v, &mut n).is_err() || v.is_null() {
            return out;
        }
        for i in std::slice::from_raw_parts(v, n as usize).iter().filter(|i| !i.pUserSid.is_invalid()) {
            let len = GetLengthSid(i.pUserSid) as usize;
            let key = std::slice::from_raw_parts(i.pUserSid.0 as *const u8, len).iter().map(|b| format!("{b:02x}")).collect();
            out.insert(i.ProcessId, names.entry(key).or_insert_with(|| account(i.pUserSid)).clone());
        }
        WTSFreeMemory(v as _);
    }
    out.retain(|_, n| !n.is_empty());
    out
}
unsafe fn account(sid: PSID) -> String {
    let (mut a, mut b) = ([0u16; 256], [0u16; 256]);
    let (mut n, mut m, mut kind) = (256, 256, Default::default());
    let ok = unsafe { LookupAccountSidW(None, sid, Some(PWSTR(a.as_mut_ptr())), &mut n, Some(PWSTR(b.as_mut_ptr())), &mut m, &mut kind) }.is_ok();
    if ok {
        crate::util::text(&a)
    } else {
        String::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::os::windows::process::CommandExt;
    use std::process::{Child, Command, Stdio};
    fn some() -> Child {
        Command::new("ping.exe").args(["-n", "30", "127.0.0.1"]).creation_flags(CREATE_NO_WINDOW.0).stdout(Stdio::null()).spawn().unwrap()
    }
    fn when(pid: u32) -> i64 {
        born(Open::new(pid, PROCESS_QUERY_LIMITED_INFORMATION).unwrap().0).unwrap()
    }
    #[test]
    fn a_program_can_be_changed_while_it_runs() {
        let mut c = some();
        let who = vec![(c.id(), when(c.id()))];
        let a = about(c.id());
        assert!(a.command.contains("127.0.0.1") && !a.built.is_empty() && a.rank.is_some() && !a.publisher.is_empty(), "{a:?}");
        assert!(change(&who, &Change::Rank(1)) && about(c.id()).rank == Some(1));
        assert!(change(&who, &Change::Cores(1)) && about(c.id()).cores.unwrap().0 == 1);
        assert!(!change(&who, &Change::Cores(0)) && !change(&who, &Change::Rank(9)));
        let eco = || is_eco(Open::new(c.id(), PROCESS_QUERY_LIMITED_INFORMATION).unwrap().0);
        assert!(change(&who, &Change::Eco(true)) && eco());
        assert!(change(&who, &Change::Eco(false)) && !eco());
        // The same number, but somebody else.
        let other = vec![(c.id(), 1)];
        assert!(!change(&other, &Change::Rank(2)) && !change(&other, &Change::End) && c.try_wait().unwrap().is_none());
        assert!(change(&who, &Change::End));
        assert!(!c.wait().unwrap().success());
    }
    #[test]
    fn processes_belong_to_somebody() {
        let v = owners();
        assert!(v.len() > 5 && v.get(&std::process::id()).is_some_and(|n| !n.is_empty()));
    }
    #[test]
    fn nobody_waits_for_us() {
        assert!(!waits_for(std::process::id()).1);
    }
}
