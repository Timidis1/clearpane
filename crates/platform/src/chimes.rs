//! The sounds Windows makes: one for each occasion, whole sets of them, and what happens to everything else during a call.
use crate::util::{reg_delete_tree, reg_keys, reg_set_text, reg_set_u32, reg_text, reg_u32, text};
use windows::core::*;
use windows::Win32::Media::Audio::{PlaySoundW, SND_ASYNC, SND_FILENAME, SND_NODEFAULT};
use windows::Win32::System::Environment::ExpandEnvironmentStringsW;
use windows::Win32::System::Registry::*;
use windows::Win32::UI::Shell::SHLoadIndirectString;

const NAMES: &str = r"AppEvents\Schemes\Names";
const APPS: &str = r"AppEvents\Schemes\Apps";
const SCHEMES: &str = r"AppEvents\Schemes";
const LABELS: &str = r"AppEvents\EventLabels";
const CALLS: &str = r"Software\Microsoft\Multimedia\Audio";
const BOOT: &str = r"SOFTWARE\Microsoft\Windows\CurrentVersion\Authentication\LogonUI\BootAnimation";
const EDITION: &str = r"SOFTWARE\Microsoft\Windows\CurrentVersion\EditionOverrides";
/// The set without any sound, and the one Windows comes with. Neither can be deleted.
pub const SILENT: &str = ".None";
pub const USUAL: &str = ".Default";

#[derive(Clone, Debug, PartialEq, Default)]
pub struct Chime {
    pub app: String,
    pub app_name: String,
    pub key: String,
    pub name: String,
    /// Empty for none.
    pub file: String,
}
#[derive(Clone, Debug, PartialEq, Default)]
pub struct Chimes {
    /// Key and name.
    pub sets: Vec<(String, String)>,
    /// The one in use. Not one of them once a sound of it has been changed.
    pub set: String,
    pub all: Vec<Chime>,
    /// What Windows has to choose from.
    pub files: Vec<String>,
    pub startup: bool,
    /// What happens to other sounds in a call: 0 nothing is heard, 1 a fifth is left, 2 half, 3 all of it.
    pub in_calls: u32,
}

/// Names stand in a program, in all its languages.
fn say(s: &str) -> String {
    if !s.starts_with('@') {
        return s.into();
    }
    let mut b = [0u16; 512];
    match unsafe { SHLoadIndirectString(&HSTRING::from(s), &mut b, None) } {
        Ok(()) => text(&b),
        Err(_) => String::new(),
    }
}
fn expand(s: &str) -> String {
    let mut b = vec![0u16; 1024];
    let n = unsafe { ExpandEnvironmentStringsW(&HSTRING::from(s), Some(&mut b)) } as usize;
    if n == 0 || n > b.len() {
        s.into()
    } else {
        text(&b)
    }
}
fn read(path: &str) -> String {
    reg_text(HKEY_CURRENT_USER, path, "").unwrap_or_default()
}
fn named(path: &str) -> Option<String> {
    let shown = reg_text(HKEY_CURRENT_USER, path, "DispFileName").map(|s| say(&s)).filter(|s| !s.is_empty());
    shown.or_else(|| reg_text(HKEY_CURRENT_USER, path, "").map(|s| say(&s))).filter(|s| !s.is_empty())
}
pub fn chimes() -> Chimes {
    let mut out = Chimes { set: read(SCHEMES), in_calls: reg_u32(HKEY_CURRENT_USER, CALLS, "UserDuckingPreference").unwrap_or(1).min(3), ..Default::default() };
    for key in reg_keys(HKEY_CURRENT_USER, NAMES) {
        let name = named(&format!(r"{NAMES}\{key}")).unwrap_or_else(|| key.clone());
        out.sets.push((key, name));
    }
    out.sets.sort_by_key(|s| (s.0 != USUAL, s.0 != SILENT, s.1.to_lowercase()));
    for app in reg_keys(HKEY_CURRENT_USER, APPS) {
        let at = format!(r"{APPS}\{app}");
        let app_name = named(&at).unwrap_or_else(|| app.clone());
        for key in reg_keys(HKEY_CURRENT_USER, &at) {
            // Without a name Windows does not show it either.
            let Some(name) = named(&format!(r"{LABELS}\{key}")) else { continue };
            let file = expand(&read(&format!(r"{at}\{key}\.Current")));
            out.all.push(Chime { app: app.clone(), app_name: app_name.clone(), key, name, file });
        }
    }
    out.all.sort_by_key(|c| (c.app != USUAL, c.app_name.to_lowercase(), c.name.to_lowercase()));
    let dir = expand(r"%SystemRoot%\Media");
    if let Ok(d) = std::fs::read_dir(dir) {
        out.files = d.flatten().map(|f| f.path().to_string_lossy().into_owned()).filter(|f| f.to_lowercase().ends_with(".wav")).collect();
        out.files.sort_by_key(|f| f.to_lowercase());
    }
    let off = |path, name| reg_u32(HKEY_LOCAL_MACHINE, path, name);
    out.startup = off(EDITION, "UserSetting_DisableStartupSound").or_else(|| off(BOOT, "DisableStartupSound")).unwrap_or(0) == 0;
    out
}
fn good(key: &str) -> bool {
    !key.is_empty() && !key.contains(['\\', '/'])
}
/// Every place where a sound of this set is written down.
fn places() -> Vec<String> {
    let of = |app: String| reg_keys(HKEY_CURRENT_USER, &format!(r"{APPS}\{app}")).into_iter().map(move |key| format!(r"{APPS}\{app}\{key}"));
    reg_keys(HKEY_CURRENT_USER, APPS).into_iter().flat_map(of).collect()
}
fn copy(from: &str, to: &str) -> bool {
    places().iter().all(|p| reg_set_text(HKEY_CURRENT_USER, &format!(r"{p}\{to}"), "", &read(&format!(r"{p}\{from}"))).is_ok())
}
/// Use this set.
pub fn choose(set: &str) -> bool {
    good(set) && reg_keys(HKEY_CURRENT_USER, NAMES).iter().any(|k| k == set) && copy(set, ".Current") && reg_set_text(HKEY_CURRENT_USER, SCHEMES, "", set).is_ok()
}
/// Another sound for one occasion, or none.
pub fn change(app: &str, key: &str, file: &str) -> bool {
    good(app) && good(key) && reg_set_text(HKEY_CURRENT_USER, &format!(r"{APPS}\{app}\{key}\.Current"), "", file).is_ok() && reg_set_text(HKEY_CURRENT_USER, SCHEMES, "", ".Current").is_ok()
}
/// Keep the sounds as they are now under a name of their own.
pub fn save(name: &str) -> bool {
    let name = name.trim();
    let sets = reg_keys(HKEY_CURRENT_USER, NAMES);
    // One of that name is written over, as Windows does, except for its own.
    let same = sets.iter().find(|k| named(&format!(r"{NAMES}\{k}")).is_some_and(|n| n.eq_ignore_ascii_case(name))).cloned();
    let Some(key) = same.or_else(|| (0..1000).map(|n| format!("Clearpane{n}")).find(|k| !sets.contains(k))) else { return false };
    if name.is_empty() || name.starts_with('@') || key == USUAL || key == SILENT {
        return false;
    }
    copy(".Current", &key) && reg_set_text(HKEY_CURRENT_USER, &format!(r"{NAMES}\{key}"), "", name).is_ok() && reg_set_text(HKEY_CURRENT_USER, SCHEMES, "", &key).is_ok()
}
/// Forget a set. What is heard stays as it is.
pub fn delete(set: &str) -> bool {
    if !good(set) || [USUAL, SILENT, ".Current"].contains(&set) || !reg_keys(HKEY_CURRENT_USER, NAMES).iter().any(|k| k == set) {
        return false;
    }
    reg_delete_tree(HKEY_CURRENT_USER, &format!(r"{NAMES}\{set}"));
    places().iter().for_each(|p| reg_delete_tree(HKEY_CURRENT_USER, &format!(r"{p}\{set}")));
    read(SCHEMES) != set || reg_set_text(HKEY_CURRENT_USER, SCHEMES, "", ".Current").is_ok()
}
pub fn set_startup(on: bool) -> bool {
    let off = !on as u32;
    reg_set_u32(HKEY_LOCAL_MACHINE, EDITION, "UserSetting_DisableStartupSound", off).is_ok() && reg_set_u32(HKEY_LOCAL_MACHINE, BOOT, "DisableStartupSound", off).is_ok()
}
pub fn set_in_calls(how: u32) -> bool {
    how <= 3 && reg_set_u32(HKEY_CURRENT_USER, CALLS, "UserDuckingPreference", how).is_ok()
}
pub fn play(file: &str) -> bool {
    unsafe { PlaySoundW(&HSTRING::from(file), None, SND_FILENAME | SND_ASYNC | SND_NODEFAULT).as_bool() }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn the_sets_of_windows_stay() {
        assert!(!delete(USUAL) && !delete(SILENT) && !delete(".Current") && !delete("") && !delete(r"a\b"));
        assert!(!choose("There is no such set") && !save("  ") && !set_in_calls(4));
    }
    #[test]
    #[ignore = "asks this computer"]
    fn look() {
        let c = chimes();
        println!("{:?} set {:?} startup {} calls {} files {}", c.sets, c.set, c.startup, c.in_calls, c.files.len());
        for x in &c.all {
            println!("{} | {} | {}", x.app_name, x.name, x.file);
        }
    }
}
