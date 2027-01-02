//! What only an administrator may change. The program starts itself once more for it, Windows asks the user, and that copy
//! does one thing from this list and ends.
use crate::dials::Dial;
use crate::prefs;
use crate::program::{self, Change, Who};
use crate::services::{self, Turn};
use crate::util::{reg_delete, reg_set_text, reg_set_u32};
use windows::core::*;
use windows::Win32::Foundation::*;
use windows::Win32::System::Registry::*;
use windows::Win32::System::SystemInformation::{ComputerNamePhysicalDnsHostname, GetSystemDirectoryW, SetComputerNameExW};
use windows::Win32::System::Threading::*;
use windows::Win32::UI::Shell::*;
use windows::Win32::UI::WindowsAndMessaging::SW_HIDE;

/// The option it is started with.
pub const OPTION: &str = "--as-admin";

#[derive(Clone, Debug, PartialEq)]
pub enum Task {
    InstallUpdates,
    /// Days; 0 to go on.
    PauseUpdates(u32),
    AutoTime(bool),
    AutoZone(bool),
    SetClock,
    Rename(String),
    Dial(Dial, u32),
    /// By what Windows calls it.
    Camera(String, bool),
    /// A program that starts for everybody, by its key.
    Start(String, bool),
    /// By its name.
    Service(String, Turn),
    /// Programs we may not touch ourselves.
    Program(Who, Change),
}
impl Task {
    fn args(&self) -> [String; 2] {
        let two = |a: &str, b: String| [a.to_string(), b];
        match self {
            Task::InstallUpdates => two("install-updates", "1".into()),
            Task::PauseUpdates(d) => two("pause-updates", d.to_string()),
            Task::AutoTime(on) => two("auto-time", (*on as u8).to_string()),
            Task::AutoZone(on) => two("auto-zone", (*on as u8).to_string()),
            Task::SetClock => two("set-clock", "1".into()),
            Task::Rename(n) => two("rename", n.clone()),
            Task::Dial(d, v) => two("dial", format!("{}:{v}", d.word())),
            Task::Camera(id, on) => two(if *on { "camera" } else { "no-camera" }, id.bytes().map(|b| format!("{b:02x}")).collect()),
            Task::Service(n, how) => {
                let what = match how {
                    Turn::Start => "service-start",
                    Turn::Stop => "service-stop",
                    Turn::Restart => "service-restart",
                };
                two(what, n.bytes().map(|b| format!("{b:02x}")).collect())
            }
            Task::Program(who, c) => {
                let who: Vec<String> = who.iter().map(|(pid, at)| format!("{pid}.{at}")).collect();
                let (what, v) = match c {
                    Change::End => ("program-end", 0),
                    Change::Rank(n) => ("program-rank", *n as u64),
                    Change::Cores(m) => ("program-cores", *m),
                    Change::Eco(on) => ("program-eco", *on as u64),
                    Change::Pretend(on) => ("program-pretend", *on as u64),
                };
                two(what, format!("{v}:{}", who.join(",")))
            }
            Task::Start(k, on) => two(if *on { "start" } else { "no-start" }, k.clone()),
        }
    }
    /// Whoever starts the program could write anything there.
    pub fn read(what: &str, value: &str) -> Option<Task> {
        let on = || matches!(value, "0" | "1").then_some(value == "1");
        Some(match what {
            "install-updates" => Task::InstallUpdates,
            "pause-updates" => Task::PauseUpdates(value.parse().ok().filter(|d| *d <= 35)?),
            "auto-time" => Task::AutoTime(on()?),
            "auto-zone" => Task::AutoZone(on()?),
            "set-clock" => Task::SetClock,
            "rename" => Task::Rename(value.to_string()).checked()?,
            "dial" => {
                let (d, v) = value.split_once(':')?;
                Task::Dial(Dial::from_word(d)?, v.parse().ok()?).checked()?
            }
            "start" | "no-start" => Task::Start(value.to_string(), what == "start").checked()?,
            "camera" | "no-camera" => Task::Camera(plain(value)?, what == "camera"),
            "service-start" => Task::Service(plain(value)?, Turn::Start),
            "service-stop" => Task::Service(plain(value)?, Turn::Stop),
            "service-restart" => Task::Service(plain(value)?, Turn::Restart),
            w if w.starts_with("program-") => {
                let (v, who) = value.split_once(':')?;
                let v: u64 = v.parse().ok()?;
                let who = who.split(',').map(|w| w.split_once('.').and_then(|(p, a)| Some((p.parse().ok()?, a.parse().ok()?)))).collect::<Option<Who>>()?;
                let c = match (&w[8..], v) {
                    ("end", 0) => Change::End,
                    ("rank", n) if n < program::RANKS.len() as u64 => Change::Rank(n as usize),
                    ("cores", m) if m != 0 => Change::Cores(m),
                    ("eco", 0 | 1) => Change::Eco(v == 1),
                    ("pretend", 0 | 1) => Change::Pretend(v == 1),
                    _ => return None,
                };
                Task::Program(who, c)
            }
            _ => return None,
        })
    }
    fn checked(self) -> Option<Task> {
        match &self {
            Task::Rename(n) if !good_name(n) => None,
            Task::Dial(d, v) if !d.shared() || !d.fits(*v) => None,
            Task::Start(k, _) if k.is_empty() || !k.bytes().all(|b| b.is_ascii_hexdigit()) => None,
            _ => Some(self),
        }
    }
    /// In the copy that may.
    pub fn work(&self) -> bool {
        match self {
            Task::InstallUpdates => crate::updates::install().is_ok(),
            Task::PauseUpdates(days) => pause(*days),
            Task::AutoTime(on) => {
                let done = reg_set_text(HKEY_LOCAL_MACHINE, r"SYSTEM\CurrentControlSet\Services\W32Time\Parameters", "Type", if *on { "NTP" } else { "NoSync" }).is_ok();
                // The service may not run, and finds it when it does.
                tool("w32tm.exe", "/config /update");
                done
            }
            Task::AutoZone(on) => reg_set_u32(HKEY_LOCAL_MACHINE, r"SYSTEM\CurrentControlSet\Services\tzautoupdate", "Start", if *on { 3 } else { 4 }).is_ok(),
            Task::SetClock => {
                tool("net.exe", "start w32time");
                tool("w32tm.exe", "/resync /force")
            }
            // Only one of those that are there already.
            Task::Start(k, on) => prefs::starters().iter().find(|s| s.shared && s.key() == *k).is_some_and(|s| prefs::let_start(s, *on)),
            // Only one of those that are there.
            Task::Service(n, how) => services::all().iter().any(|s| s.name == *n) && services::turn(n, *how),
            // Only one of those that are there.
            Task::Camera(id, on) => crate::cameras::cameras().iter().any(|c| c.id == *id) && tool("pnputil.exe", &format!("{} {id}", if *on { "/enable-device" } else { "/disable-device" })),
            Task::Dial(d, v) => d.set(*v),
            Task::Program(who, c) => program::change(who, c),
            Task::Rename(n) => good_name(n) && unsafe { SetComputerNameExW(ComputerNamePhysicalDnsHostname, &HSTRING::from(n)) }.is_ok(),
        }
    }
    /// Asks for the rights and waits for the end. False if the user says no. Not for the thread of an interface.
    pub fn ask(&self) -> bool {
        let [what, value] = self.args();
        let exe = std::env::current_exe().unwrap_or_default();
        let (exe, args) = (HSTRING::from(exe.as_os_str()), HSTRING::from(format!("{OPTION} {what} {value}")));
        let mut i = SHELLEXECUTEINFOW {
            cbSize: size_of::<SHELLEXECUTEINFOW>() as u32,
            fMask: SEE_MASK_NOCLOSEPROCESS | SEE_MASK_NOASYNC,
            lpVerb: w!("runas"),
            lpFile: PCWSTR(exe.as_ptr()),
            lpParameters: PCWSTR(args.as_ptr()),
            nShow: SW_HIDE.0,
            ..Default::default()
        };
        unsafe {
            if ShellExecuteExW(&mut i).is_err() || i.hProcess.is_invalid() {
                return false;
            }
            WaitForSingleObject(i.hProcess, INFINITE);
            let mut code = 1;
            let _ = GetExitCodeProcess(i.hProcess, &mut code);
            let _ = CloseHandle(i.hProcess);
            code == 0
        }
    }
}
/// Letters written as numbers, so that nothing in them can be taken for something else.
fn plain(hex: &str) -> Option<String> {
    let b = hex.as_bytes();
    if b.is_empty() || !b.len().is_multiple_of(2) || !b.iter().all(|b| b.is_ascii_hexdigit()) {
        return None;
    }
    String::from_utf8(b.chunks(2).map(|c| u8::from_str_radix(std::str::from_utf8(c).unwrap_or("0"), 16).unwrap_or(0)).collect()).ok()
}
/// What Windows takes as the name of a computer: letters, digits and hyphens, but not only digits.
pub fn good_name(n: &str) -> bool {
    (1..=15).contains(&n.len()) && n.chars().all(|c| c.is_ascii_alphanumeric() || c == '-') && !n.starts_with('-') && !n.ends_with('-') && !n.chars().all(|c| c.is_ascii_digit())
}
fn pause(days: u32) -> bool {
    use crate::updates::{stamp, UX};
    let names = ["PauseFeatureUpdatesStartTime", "PauseQualityUpdatesStartTime", "PauseUpdatesStartTime", "PauseFeatureUpdatesEndTime", "PauseQualityUpdatesEndTime", "PauseUpdatesExpiryTime"];
    if days == 0 {
        names.iter().for_each(|n| reg_delete(HKEY_LOCAL_MACHINE, UX, n));
        return true;
    }
    let now = crate::util::now();
    let (from, to) = (stamp(now), stamp(now + days as i64 * 86400));
    names.iter().enumerate().all(|(i, n)| reg_set_text(HKEY_LOCAL_MACHINE, UX, n, if i < 3 { &from } else { &to }).is_ok())
}
/// One of the programs of Windows, by its whole path: this runs with all rights.
fn tool(exe: &str, args: &str) -> bool {
    use std::os::windows::process::CommandExt;
    // Not from the environment, which any program of the user can change.
    let mut b = [0u16; 260];
    let n = unsafe { GetSystemDirectoryW(Some(&mut b)) } as usize;
    if n == 0 || n > b.len() {
        return false;
    }
    let dir = std::path::PathBuf::from(String::from_utf16_lossy(&b[..n]));
    std::process::Command::new(dir.join(exe)).args(args.split(' ')).creation_flags(CREATE_NO_WINDOW.0).status().is_ok_and(|s| s.success())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn only_what_is_on_the_list_is_done() {
        for t in [
            Task::InstallUpdates,
            Task::PauseUpdates(0),
            Task::PauseUpdates(35),
            Task::AutoTime(true),
            Task::AutoZone(false),
            Task::SetClock,
            Task::Rename("LAKE-2".into()),
            Task::Dial(Dial::Scheduler, 1),
            Task::Camera(r"USB\VID_1&MI_00\6&2".into(), false),
            Task::Start("52756e2f61".into(), false),
            Task::Service("Some Service".into(), Turn::Restart),
            Task::Program(vec![(12, 133_000_000_000_000_000), (7, 5)], Change::Rank(4)),
            Task::Program(vec![(12, 1)], Change::Cores(u64::MAX)),
            Task::Program(vec![(12, 1)], Change::End),
        ] {
            let [a, b] = t.args();
            assert_eq!(Task::read(&a, &b), Some(t));
        }
        for (a, b) in [
            ("pause-updates", "36"),
            ("pause-updates", "x"),
            ("auto-time", "2"),
            ("dial", "scheduler:2"),
            ("dial", "hover:1"),
            ("dial", "x:1"),
            ("camera", "x y"),
            ("rename", "a b"),
            ("rename", "a & calc"),
            ("rename", ""),
            ("start", ""),
            ("start", "a b"),
            ("no-start", "../x"),
            ("format", "c:"),
            ("service-stop", "zz"),
            ("service-stop", ""),
            ("program-end", "0:"),
            ("program-end", "0:12"),
            ("program-rank", "6:12.1"),
            ("program-cores", "0:12.1"),
            ("", ""),
        ] {
            assert_eq!(Task::read(a, b), None, "{a} {b}");
        }
    }
    #[test]
    fn a_computer_has_a_proper_name() {
        assert!(good_name("LAKE") && good_name("my-pc-2") && good_name("A"));
        assert!(["-a", "a-", "123", "", "sixteen-letters-", "ä", "a_b"].iter().all(|n| !good_name(n)));
    }
}
