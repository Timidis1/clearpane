//! Smirr, a program of its own that lets it rain and snow on the screen. The bar can have a button for its panel.
use crate::{util, wins};
use std::path::Path;
use windows::core::w;
use windows::Win32::Foundation::{HWND, LPARAM, POINT, WPARAM};
use windows::Win32::System::Registry::HKEY_CURRENT_USER;
use windows::Win32::UI::WindowsAndMessaging::{AllowSetForegroundWindow, FindWindowW, GetCursorPos, PostMessageW, WM_APP};

/// What Smirr listens to: open the panel beside this point of the screen, or close it.
const BUTTON: u32 = WM_APP + 3;

/// The second name is what it was called before its first release.
fn window() -> Option<HWND> {
    unsafe { FindWindowW(w!("SmirrPanel"), None).or_else(|_| FindWindowW(w!("CozyPanel"), None)).ok() }
}
/// Where it is, from what it starts with Windows to look for updates: `"C:\\...\\Smirr.exe" --watch`.
fn noted() -> Option<String> {
    let run = util::reg_bytes(HKEY_CURRENT_USER, r"Software\Microsoft\Windows\CurrentVersion\Run", "Smirr")?;
    let wide: Vec<u16> = run.as_chunks::<2>().0.iter().map(|b| u16::from_le_bytes(*b)).collect();
    program(&String::from_utf16_lossy(&wide)).filter(|p| Path::new(p).is_file()).map(Into::into)
}
fn program(line: &str) -> Option<&str> {
    line.strip_prefix('"')?.split_once('"').map(|(p, _)| p).filter(|p| !p.is_empty())
}
/// Where the program is, if it is on this computer. `path`: where it was the last time.
pub fn find(path: &str) -> Option<String> {
    let runs = window().and_then(|h| util::process_path(wins::pid(h)));
    runs.or_else(|| Some(path).filter(|p| Path::new(p).is_file()).map(String::from)).or_else(noted)
}
/// Opens the panel, and starts the program for that if need be. `path`: where it was the last time. Where it is now, or
/// nothing if there is none.
pub fn panel(path: &str) -> Option<String> {
    // Smirr takes a moment, and the mouse moves on.
    let mut at = POINT::default();
    let _ = unsafe { GetCursorPos(&mut at) };
    let Some(h) = window() else {
        // Started like that it opens the panel by itself.
        let how = format!("--button --at={},{}", at.x, at.y);
        let path = find(path)?;
        return util::run(&path, &how, false).then_some(path);
    };
    let pid = wins::pid(h);
    unsafe {
        let _ = AllowSetForegroundWindow(pid);
        PostMessageW(Some(h), BUTTON, WPARAM(at.x as usize), LPARAM(at.y as isize)).ok()?;
    }
    Some(util::process_path(pid).unwrap_or_else(|| path.into()))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn the_program_is_read_from_its_line() {
        assert_eq!(program("\"D:\\My apps\\Smirr.exe\" --watch\0"), Some("D:\\My apps\\Smirr.exe"));
        assert_eq!((program(""), program("\"\""), program("Smirr.exe --watch")), (None, None, None));
    }
}
