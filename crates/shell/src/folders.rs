//! Folders open in the file manager instead of File Explorer. Windows asks the registry what opens a folder. The
//! answer belongs to the current user, and is only changed while the shell runs. Win+E is one of the keys of the shell.
use smooth_platform::util;
use windows::core::Result;
use windows::Win32::System::Registry::HKEY_CURRENT_USER as USER;

const CLASSES: &str = r"Software\Classes";
/// Beside every value of ours stands what was there before: `=` and the old text, or nothing.
const BEFORE: &str = "Clearpane.before.";

/// Key, name and text of everything there is to say. The commands come first, so that there is never a verb without one.
fn answers(exe: &str) -> [(&'static str, &'static str, String); 4] {
    let open = format!("\"{exe}\" --files \"%1\"");
    [(r"Directory\shell\open\command", "", open.clone()), (r"Drive\shell\open\command", "", open), (r"Directory\shell", "", "open".into()), (r"Drive\shell", "", "open".into())]
}
fn take_in(root: &str, exe: &str) -> Result<()> {
    for (key, name, text) in answers(exe) {
        let (key, before) = (format!(r"{root}\{key}"), format!("{BEFORE}{name}"));
        let now = util::reg_text(USER, &key, name);
        let ours = util::reg_text(USER, &key, &before).is_some();
        if ours && now.as_ref() == Some(&text) {
            continue;
        }
        // An older copy of ours may have been somewhere else. That is nothing to go back to.
        if !ours {
            util::reg_set_text(USER, &key, &before, &now.map_or(String::new(), |t| format!("={t}")))?;
        }
        util::reg_set_text(USER, &key, name, &text)?;
    }
    Ok(())
}
fn give_back_in(root: &str) {
    for (key, name, _) in answers("").iter().rev() {
        let (path, before) = (format!(r"{root}\{key}"), format!("{BEFORE}{name}"));
        let Some(was) = util::reg_text(USER, &path, &before) else { continue };
        let back = match was.strip_prefix('=') {
            Some(t) => util::reg_set_text(USER, &path, name, t).is_ok(),
            None => {
                util::reg_delete(USER, &path, name);
                true
            }
        };
        if back {
            util::reg_delete(USER, &path, &before);
        }
        // Keys that only we needed go too.
        let mut left = Some(*key);
        while let Some(k) = left.filter(|k| util::reg_delete_empty(USER, &format!(r"{root}\{k}"))) {
            left = k.rsplit_once('\\').map(|k| k.0);
        }
    }
}

pub fn take() -> Result<()> {
    take_in(CLASSES, &std::env::current_exe().unwrap_or_default().to_string_lossy())
}
pub fn give_back() {
    give_back_in(CLASSES);
}
/// Open the file manager: at home, or with a file selected.
pub fn open(path: &str) -> bool {
    let exe = std::env::current_exe().unwrap_or_default();
    util::run(&exe.to_string_lossy(), &if path.is_empty() { "--files".into() } else { format!("--files \"{path}\"") }, false)
}

/// Our window instead of one in which a program asks for a file.
pub fn choose(theirs: isize) -> Option<std::process::Child> {
    std::process::Command::new(std::env::current_exe().ok()?).arg("--choose").arg(theirs.to_string()).spawn().ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn everything_is_as_it_was_afterwards() {
        let root = format!(r"Software\Clearpane-test-{}", std::process::id());
        let at = |k: &str| format!(r"{root}\{k}");
        let text = |k: &str, n: &str| util::reg_text(USER, &at(k), n);
        // Another program has put itself into the menu of folders, and somebody opens drives with a program of their own.
        util::reg_set_text(USER, &at(r"Directory\shell\Other\command"), "", "other.exe").unwrap();
        util::reg_set_text(USER, &at(r"Drive\shell"), "", "mine").unwrap();
        for exe in [r"C:\Old place\clearpane.exe", r"C:\New place\clearpane.exe"] {
            take_in(&root, exe).unwrap();
            take_in(&root, exe).unwrap();
            assert_eq!(text(r"Directory\shell\open\command", "").unwrap(), format!("\"{exe}\" --files \"%1\""));
            assert_eq!(text(r"Drive\shell", "").unwrap(), "open");
        }
        give_back_in(&root);
        give_back_in(&root);
        assert_eq!(util::reg_keys(USER, &root), ["Directory", "Drive"]);
        assert_eq!(util::reg_keys(USER, &at(r"Directory\shell")), ["Other"]);
        assert_eq!(util::reg_keys(USER, &at(r"Drive\shell")), [""; 0]);
        assert_eq!((text(r"Directory\shell", ""), text(r"Drive\shell", "").as_deref()), (None, Some("mine")));
        assert_eq!(text(r"Drive\shell", "Clearpane.before."), None);
        util::reg_delete_tree(USER, &root);
    }
}
