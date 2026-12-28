//! The services of Windows: what they are, and starting and stopping them.
use std::time::{Duration, Instant};
use windows::core::*;
use windows::Win32::Foundation::ERROR_SERVICE_ALREADY_RUNNING;
use windows::Win32::System::Services::*;

#[derive(Clone, Debug, PartialEq, Default)]
pub struct Service {
    pub name: String,
    pub title: String,
    pub pid: u32,
    pub state: State,
    /// The processes of Windows that many share have names.
    pub group: String,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default, PartialOrd, Ord)]
pub enum State {
    Running,
    /// On its way to something else.
    Busy,
    Paused,
    #[default]
    Stopped,
}
fn state(s: SERVICE_STATUS_CURRENT_STATE) -> State {
    match s {
        SERVICE_RUNNING => State::Running,
        SERVICE_STOPPED => State::Stopped,
        SERVICE_PAUSED => State::Paused,
        _ => State::Busy,
    }
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Turn {
    Start,
    Stop,
    Restart,
}

struct Open(SC_HANDLE);
impl Drop for Open {
    fn drop(&mut self) {
        unsafe {
            let _ = CloseServiceHandle(self.0);
        }
    }
}
fn manager(may: u32) -> Option<Open> {
    unsafe { OpenSCManagerW(None, None, may) }.ok().map(Open)
}
impl Open {
    fn service(&self, name: &str, may: u32) -> Option<Open> {
        unsafe { OpenServiceW(self.0, &HSTRING::from(name), may) }.ok().map(Open)
    }
    fn state(&self) -> Option<State> {
        let mut s = SERVICE_STATUS::default();
        unsafe { QueryServiceStatus(self.0, &mut s) }.ok()?;
        Some(state(s.dwCurrentState))
    }
    /// They may take a while.
    fn wait(&self, to: State) -> bool {
        let t = Instant::now();
        while t.elapsed() < Duration::from_secs(25) {
            if self.state() == Some(to) {
                return true;
            }
            std::thread::sleep(Duration::from_millis(150));
        }
        false
    }
    fn stop(&self) -> bool {
        let mut s = SERVICE_STATUS::default();
        self.state() == Some(State::Stopped) || unsafe { ControlService(self.0, SERVICE_CONTROL_STOP, &mut s) }.is_ok() && self.wait(State::Stopped)
    }
    fn start(&self) -> bool {
        let r = unsafe { StartServiceW(self.0, None) };
        (r.is_ok() || r.is_err_and(|e| e.code() == ERROR_SERVICE_ALREADY_RUNNING.to_hresult())) && self.wait(State::Running)
    }
    /// Those that run and cannot do without it.
    fn need_it(&self) -> Vec<String> {
        let (mut n, mut count) = (0, 0);
        unsafe {
            let _ = EnumDependentServicesW(self.0, SERVICE_ACTIVE, None, 0, &mut n, &mut count);
            let mut b = vec![0u64; n as usize / 8 + 1];
            if n == 0 || EnumDependentServicesW(self.0, SERVICE_ACTIVE, Some(b.as_mut_ptr() as _), n, &mut n, &mut count).is_err() {
                return vec![];
            }
            std::slice::from_raw_parts(b.as_ptr() as *const ENUM_SERVICE_STATUSW, count as usize).iter().map(|s| s.lpServiceName.to_string().unwrap_or_default()).collect()
        }
    }
    /// `svchost.exe -k netsvcs -p`: the word after the k.
    fn group(&self) -> String {
        let mut n = 0;
        unsafe {
            let _ = QueryServiceConfigW(self.0, None, 0, &mut n);
            let mut b = vec![0u64; n as usize / 8 + 1];
            if n == 0 || QueryServiceConfigW(self.0, Some(b.as_mut_ptr() as _), n, &mut n).is_err() {
                return String::new();
            }
            let c = &*(b.as_ptr() as *const QUERY_SERVICE_CONFIGW);
            group(&c.lpBinaryPathName.to_string().unwrap_or_default())
        }
    }
}
fn group(command: &str) -> String {
    let mut it = command.split_whitespace().skip_while(|w| !w.eq_ignore_ascii_case("-k"));
    it.nth(1).unwrap_or_default().to_string()
}

pub fn all() -> Vec<Service> {
    let mut out = vec![];
    let Some(m) = manager(SC_MANAGER_CONNECT | SC_MANAGER_ENUMERATE_SERVICE) else { return out };
    unsafe {
        let (mut n, mut count) = (0, 0);
        let _ = EnumServicesStatusExW(m.0, SC_ENUM_PROCESS_INFO, SERVICE_WIN32, SERVICE_STATE_ALL, None, &mut n, &mut count, None, None);
        // Some may have come in the meantime.
        let mut b = vec![0u64; n as usize / 8 + 512];
        let bytes = std::slice::from_raw_parts_mut(b.as_mut_ptr() as *mut u8, b.len() * 8);
        if EnumServicesStatusExW(m.0, SC_ENUM_PROCESS_INFO, SERVICE_WIN32, SERVICE_STATE_ALL, Some(bytes), &mut n, &mut count, None, None).is_err() {
            return out;
        }
        for s in std::slice::from_raw_parts(b.as_ptr() as *const ENUM_SERVICE_STATUS_PROCESSW, count as usize) {
            let (name, title) = (s.lpServiceName.to_string().unwrap_or_default(), s.lpDisplayName.to_string().unwrap_or_default());
            let p = &s.ServiceStatusProcess;
            out.push(Service { title: if title.is_empty() { name.clone() } else { title }, name, pid: p.dwProcessId, state: state(p.dwCurrentState), group: String::new() });
        }
    }
    out.sort_by_key(|s| s.name.to_lowercase());
    out
}
/// The groups never change, and asking for each takes a while.
pub fn groups(v: &[Service]) -> Vec<String> {
    let Some(m) = manager(SC_MANAGER_CONNECT) else { return vec![] };
    v.iter().map(|s| m.service(&s.name, SERVICE_QUERY_CONFIG).map_or(String::new(), |s| s.group())).collect()
}

/// Only an administrator may do that to most of them. What needs a service ends before it, and comes back with it.
pub fn turn(name: &str, how: Turn) -> bool {
    let Some(m) = manager(SC_MANAGER_CONNECT) else { return false };
    let may = SERVICE_QUERY_STATUS | SERVICE_ENUMERATE_DEPENDENTS | if how == Turn::Stop { 0 } else { SERVICE_START } | if how == Turn::Start { 0 } else { SERVICE_STOP };
    let Some(s) = m.service(name, may) else { return false };
    if how == Turn::Start {
        return s.start();
    }
    let others: Vec<Open> = s.need_it().iter().filter_map(|n| m.service(n, SERVICE_QUERY_STATUS | SERVICE_STOP | SERVICE_START)).collect();
    // Every one of them, whatever comes of the first.
    let failed = others.iter().filter(|o| !o.stop()).count();
    let done = failed == 0 && s.stop();
    if how == Turn::Stop {
        return done;
    }
    // Whatever went wrong, nothing that ran stays behind.
    let back = s.start();
    others.iter().rev().fold(back, |a, o| o.start() && a) && done
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn there_are_services_and_some_run() {
        let v = all();
        assert!(v.len() > 20 && v.iter().any(|s| s.state == State::Running && s.pid != 0) && v.iter().any(|s| s.state == State::Stopped));
        let g = groups(&v);
        assert!(g.len() == v.len() && g.iter().any(|g| g == "netsvcs"));
        assert!(!turn("there is none like this", Turn::Start));
    }
    #[test]
    fn the_group_is_the_word_after_the_k() {
        assert_eq!(group(r"C:\Windows\system32\svchost.exe -k netsvcs -p"), "netsvcs");
        assert_eq!((group(r"C:\a\b.exe"), group("x -k")), (String::new(), String::new()));
    }
}
