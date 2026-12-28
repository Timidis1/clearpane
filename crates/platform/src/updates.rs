//! Windows Update, through its own interface for programs. Looking is free to everybody; installing takes an administrator.
use windows::core::*;
use windows::Win32::Foundation::*;
use windows::Win32::System::Com::*;
use windows::Win32::System::Registry::HKEY_LOCAL_MACHINE;
use windows::Win32::System::UpdateAgent::*;
use windows::Win32::System::Variant::VARIANT;

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Updates {
    /// What waits to be installed.
    pub waiting: Vec<String>,
    /// The newest first: when, what, and whether it worked.
    pub done: Vec<(i64, String, bool)>,
    /// When Windows last looked for some, in seconds since 1970.
    pub looked: Option<i64>,
    pub restart: bool,
    /// Until when nothing is installed.
    pub paused: Option<String>,
}
const WANTED: &str = "IsInstalled=0 and IsHidden=0 and Type='Software'";
pub const UX: &str = r"SOFTWARE\Microsoft\WindowsUpdate\UX\Settings";

/// Days between 1899-12-30, where these dates begin, and 1970.
fn seconds(date: f64) -> i64 {
    ((date - 25569.0) * 86400.0).round() as i64
}
fn search(session: &IUpdateSession, online: bool) -> Result<IUpdateCollection> {
    unsafe {
        let s = session.CreateUpdateSearcher()?;
        s.SetOnline(online.into())?;
        s.Search(&BSTR::from(WANTED))?.Updates()
    }
}
/// `online`: ask Microsoft, instead of what Windows remembers. Takes seconds or minutes, so not for the thread of an interface.
pub fn look(online: bool) -> Result<Updates> {
    unsafe {
        let session: IUpdateSession = CoCreateInstance(&UpdateSession, None, CLSCTX_INPROC_SERVER)?;
        let list = search(&session, online)?;
        let waiting = (0..list.Count()?).filter_map(|i| Some(list.get_Item(i).ok()?.Title().ok()?.to_string())).collect();
        let s = session.CreateUpdateSearcher()?;
        let mut done = vec![];
        let n = s.GetTotalHistoryCount().unwrap_or(0).min(40);
        if n > 0 {
            let h = s.QueryHistory(0, n)?;
            for i in 0..h.Count()? {
                let e = h.get_Item(i)?;
                let title = e.Title()?.to_string();
                // Every day there is one for Defender; the last one says enough.
                let kind = title.split(" (").next().unwrap_or_default().to_string();
                if title.is_empty() || done.iter().any(|d: &(i64, String, bool)| d.1.starts_with(&kind)) {
                    continue;
                }
                done.push((seconds(e.Date()?), title, worked(e.ResultCode()?)));
            }
        }
        let looked =
            CoCreateInstance::<_, IAutomaticUpdates2>(&AutomaticUpdates, None, CLSCTX_INPROC_SERVER).and_then(|a| a.Results()?.LastSearchSuccessDate()).ok().and_then(|v| date(&v)).map(seconds);
        let restart = CoCreateInstance::<_, ISystemInformation>(&SystemInformation, None, CLSCTX_INPROC_SERVER).and_then(|i| i.RebootRequired()).is_ok_and(|b| b.as_bool());
        let paused = crate::util::reg_text(HKEY_LOCAL_MACHINE, UX, "PauseUpdatesExpiryTime").filter(|p| p.as_str() > now().as_str());
        Ok(Updates { waiting, done, looked, restart, paused })
    }
}
/// Now, written the way Windows writes until when it pauses.
pub fn now() -> String {
    stamp(crate::util::now())
}
pub fn stamp(at: i64) -> String {
    let d = smooth_core::date::Date::from_days(at.div_euclid(86400));
    let s = at.rem_euclid(86400);
    format!("{:04}-{:02}-{:02}T{:02}:{:02}:{:02}Z", d.y, d.m, d.d, s / 3600, s / 60 % 60, s % 60)
}
fn date(v: &VARIANT) -> Option<f64> {
    use windows::Win32::System::Variant::VT_DATE;
    unsafe {
        let v = &v.Anonymous.Anonymous;
        (v.vt == VT_DATE).then(|| v.Anonymous.date)
    }
}
fn worked(c: OperationResultCode) -> bool {
    c == orcSucceeded || c == orcSucceededWithErrors
}
/// Fetches and installs all that wait. Only works for an administrator.
pub fn install() -> Result<()> {
    unsafe {
        let session: IUpdateSession = CoCreateInstance(&UpdateSession, None, CLSCTX_INPROC_SERVER)?;
        let list = search(&session, true)?;
        for i in 0..list.Count()? {
            let u = list.get_Item(i)?;
            if !u.EulaAccepted()?.as_bool() {
                u.AcceptEula()?;
            }
        }
        if list.Count()? == 0 {
            return Ok(());
        }
        let d = session.CreateUpdateDownloader()?;
        d.SetUpdates(&list)?;
        d.Download()?;
        let i = session.CreateUpdateInstaller()?;
        i.SetUpdates(&list)?;
        let r = i.Install()?;
        if worked(r.ResultCode()?) {
            Ok(())
        } else {
            Err(E_FAIL.into())
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn dates_are_written_as_windows_does() {
        assert_eq!((stamp(0).as_str(), stamp(1_798_428_508).as_str()), ("1970-01-01T00:00:00Z", "2026-12-28T03:28:28Z"));
        assert_eq!(seconds(25569.5), 43200);
        assert!(stamp(1_700_000_000) < stamp(1_800_000_000));
    }
    #[test]
    #[ignore = "asks the real Windows Update of this computer, which takes a while"]
    fn windows_says_what_waits() {
        unsafe {
            let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
        }
        let u = look(false).unwrap();
        println!("{u:#?}");
        assert!(u.looked.is_some());
    }
}
