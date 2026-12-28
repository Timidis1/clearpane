//! Who is signed in to this computer.
use windows::core::*;
use windows::Win32::System::RemoteDesktop::*;
use windows::Win32::UI::WindowsAndMessaging::*;

#[derive(Clone, Debug, PartialEq, Default)]
pub struct Session {
    pub id: u32,
    pub user: String,
    pub active: bool,
    /// The one we are in.
    pub mine: bool,
}
pub fn all() -> Vec<Session> {
    let mut out = vec![];
    unsafe {
        let mut me = 0;
        let _ = ProcessIdToSessionId(std::process::id(), &mut me);
        let (mut level, mut v, mut n) = (1, std::ptr::null_mut(), 0);
        if WTSEnumerateSessionsExW(None, &mut level, 0, &mut v, &mut n).is_err() || v.is_null() {
            return out;
        }
        for s in std::slice::from_raw_parts(v, n as usize).iter().filter(|s| !s.pUserName.is_null()) {
            let user = s.pUserName.to_string().unwrap_or_default();
            if !user.is_empty() {
                out.push(Session { id: s.SessionId, user, active: s.State == WTSActive, mine: s.SessionId == me });
            }
        }
        let _ = WTSFreeMemoryExW(WTSTypeSessionInfoLevel1, v as _, n);
    }
    out.sort_by_key(|s| (!s.mine, s.user.to_lowercase()));
    out
}
/// The programs go on, only the screen is somebody else's.
pub fn leave(id: u32) -> bool {
    unsafe { WTSDisconnectSession(None, id, false) }.is_ok()
}
pub fn sign_out(id: u32) -> bool {
    unsafe { WTSLogoffSession(None, id, false) }.is_ok()
}
pub fn tell(id: u32, title: &str, text: &str) -> bool {
    let (t, m) = (HSTRING::from(title), HSTRING::from(text));
    let mut r = MESSAGEBOX_RESULT::default();
    unsafe { WTSSendMessageW(None, id, &t, t.len() as u32 * 2, &m, m.len() as u32 * 2, MB_OK | MB_ICONINFORMATION, 0, &mut r, false) }.is_ok()
}

#[cfg(test)]
mod tests {
    #[test]
    fn at_most_one_of_them_is_ours() {
        assert!(super::all().iter().filter(|s| s.mine).count() <= 1);
    }
}
