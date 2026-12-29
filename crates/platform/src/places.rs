//! Places that only the shell of Windows knows: what is pinned and was used last, the disks, the network, and the inside of archives.
use crate::fileop;
use crate::folder::{self, item, Habits};
use crate::util::{take, to_local};
use smooth_core::files::{self, Entry};
use smooth_core::i18n::tr;
use windows::core::*;
use windows::Win32::Foundation::{PROPERTYKEY, WIN32_ERROR};
use windows::Win32::NetworkManagement::WNet::{WNetCancelConnection2W, WNetConnectionDialog, WNetDisconnectDialog, CONNECT_UPDATE_PROFILE};
use windows::Win32::Storage::EnhancedStorage::{PKEY_DateModified, PKEY_ItemTypeText, PKEY_Size};
use windows::Win32::Storage::FileSystem::{GetDiskFreeSpaceExW, GetDriveTypeW};
use windows::Win32::System::SystemServices::{SFGAO_FILESYSTEM, SFGAO_FOLDER, SFGAO_STREAM};
use windows::Win32::UI::Shell::*;

/// Without `shell:` a program that is made for Windows 11 is told that there is no such place.
pub(crate) const QUICK: &str = "shell:::{679F85CB-0220-4080-B29B-5540CC05AAB6}";
/// System.Home.IsPinned
const PINNED: PROPERTYKEY = PROPERTYKEY { fmtid: GUID::from_u128(0x30C8EEF4_A832_41E2_AB32_E3C3CA28FD29), pid: 4 };

pub(crate) fn children(dir: &IShellItem) -> Result<Vec<IShellItem>> {
    let mut v = vec![];
    unsafe {
        let all: IEnumShellItems = dir.BindToHandler(None, &BHID_EnumItems)?;
        loop {
            let (mut one, mut n) = ([None], 0);
            if all.Next(&mut one, Some(&mut n)).is_err() || n == 0 {
                return Ok(v);
            }
            v.extend(one[0].take());
        }
    }
}
fn path(i: &IShellItem) -> Option<String> {
    unsafe { i.GetDisplayName(SIGDN_FILESYSPATH) }.ok().map(take)
}
fn pinned(i: &IShellItem) -> bool {
    unsafe { i.cast::<IShellItem2>().and_then(|i| i.GetBool(&PINNED)) }.is_ok_and(|b| b.as_bool())
}
/// On another computer. Asking for something there may take half a minute if it is off.
fn far(path: &str) -> bool {
    path.starts_with(r"\\") || unsafe { GetDriveTypeW(&HSTRING::from(path.get(..3).unwrap_or(path))) } == 4
}

/// The folders that are pinned.
pub(crate) fn pins() -> Vec<String> {
    let all = item(QUICK).and_then(|q| children(&q)).unwrap_or_default();
    all.iter().filter(|i| pinned(i)).filter_map(path).filter(|p| far(p) || std::path::Path::new(p).is_dir()).collect()
}
/// The start page: what is pinned, and then what was used last.
pub fn home() -> Result<Vec<Entry>> {
    let mut v = vec![];
    for i in children(&item(QUICK)?)? {
        let Some(p) = path(&i) else { continue };
        let on = pinned(&i);
        let found = if far(&p) { on.then(|| Entry { name: files::last(&p).into(), path: p.clone(), folder: true, ..Default::default() }) } else { folder::one(&p) };
        let Some(mut e) = found else { continue };
        e.group = tr(if on { "Pinned" } else { "Recent" }).into();
        e.note = files::parent(&p).map_or(String::new(), |up| if files::parent(&up).is_none() { up } else { files::last(&up).into() });
        v.push(e);
    }
    // Folders and files may take turns; what is under one heading belongs together.
    v.sort_by_key(|e| (e.group != tr("Pinned"), !e.folder));
    Ok(v)
}
pub fn pin(path: &str, on: bool) -> Result<()> {
    if on {
        return fileop::invoke(&fileop::menu_of(&[path.to_string()])?, s!("pintohome"), 0);
    }
    for i in children(&item(QUICK)?)? {
        if pinned(&i) && self::path(&i).is_some_and(|p| files::same(&p, path)) {
            let id = unsafe { SHGetIDListFromObject(&i)? };
            return fileop::invoke(&fileop::menu_for(vec![id])?, s!("unpinfromhome"), 0);
        }
    }
    Ok(())
}

fn kind(i: &IShellItem) -> String {
    unsafe { i.cast::<IShellItem2>().and_then(|i| i.GetString(&PKEY_ItemTypeText)) }.map(take).unwrap_or_default()
}
/// The disks with what is free on them, and whatever else is plugged in, such as a phone.
pub fn pc() -> Result<Vec<Entry>> {
    let mut v: Vec<Entry> = folder::disks()
        .into_iter()
        .map(|d| {
            let (mut free, mut total) = (0u64, 0u64);
            let known = unsafe { GetDiskFreeSpaceExW(&HSTRING::from(d.as_str()), Some(&mut free), Some(&mut total), None) }.is_ok() && total > 0;
            Entry { name: folder::title(&d), kind: item(&d).map(|i| kind(&i)).unwrap_or_default(), path: d, folder: true, special: true, space: known.then_some((free, total)), ..Default::default() }
        })
        .collect();
    for i in item(files::PC).and_then(|p| children(&p)).unwrap_or_default() {
        unsafe {
            // Folders such as Music are also listed here.
            if i.GetAttributes(SFGAO_FILESYSTEM).is_ok_and(|a| a.contains(SFGAO_FILESYSTEM)) {
                continue;
            }
            if let (Ok(name), Ok(p)) = (i.GetDisplayName(SIGDN_NORMALDISPLAY), i.GetDisplayName(SIGDN_DESKTOPABSOLUTEPARSING)) {
                v.push(Entry { name: take(name), path: take(p), kind: kind(&i), special: true, ..Default::default() });
            }
        }
    }
    Ok(v)
}
pub fn net() -> Result<Vec<Entry>> {
    let mut v = inside(files::NET)?;
    v.iter_mut().for_each(|e| (e.special, e.size) = (true, 0));
    Ok(v)
}

/// Does this need the shell, because the file system does not know it as a folder?
pub(crate) fn by_shell(dir: &str) -> bool {
    dir.starts_with("::") || dir.strip_prefix(r"\\").is_some_and(|s| !s.trim_end_matches('\\').contains('\\')) || archive(dir)
}
/// An archive, or something in one.
pub fn archive(path: &str) -> bool {
    let mut here = Some(path.to_string());
    while let Some(p) = here {
        if files::last(&p).rsplit_once('.').is_some_and(|(_, e)| files::packed(&e.to_lowercase())) && std::path::Path::new(&p).is_file() {
            return true;
        }
        here = files::parent(&p);
    }
    false
}
pub(crate) fn inside(dir: &str) -> Result<Vec<Entry>> {
    let mut v = vec![];
    for i in children(&item(dir)?)? {
        unsafe {
            let two: IShellItem2 = i.cast()?;
            let kind = i.GetAttributes(SFGAO_FOLDER | SFGAO_STREAM).unwrap_or_default();
            let Ok(path) = i.GetDisplayName(SIGDN_DESKTOPABSOLUTEPARSING).map(take) else { continue };
            let when = two.GetFileTime(&PKEY_DateModified).map_or(0, |t| (((t.dwHighDateTime as i64) << 32 | t.dwLowDateTime as i64) - 116_444_736_000_000_000) / 10_000_000);
            let folder = kind.contains(SFGAO_FOLDER) && !kind.contains(SFGAO_STREAM) && !path.starts_with("::") || files::NET == dir && path.starts_with(r"\\");
            // In an archive the path has the ending even when Windows hides it.
            let name = if path.starts_with("::") || files::NET == dir { i.GetDisplayName(SIGDN_NORMALDISPLAY).map(take)? } else { files::last(&path).into() };
            v.push(Entry { name, folder, size: two.GetUInt64(&PKEY_Size).unwrap_or(0), modified: if when > 0 { to_local(when) } else { 0 }, path, ..Default::default() });
        }
    }
    Ok(v)
}

/// The folders in a folder, in order: path and name.
pub fn below(dir: &str, habits: Habits) -> Vec<(String, String)> {
    let mut v = folder::list(dir).unwrap_or_default();
    v.retain(|e| e.folder && habits.shows(e));
    folder::dress(&mut v, true);
    files::sort(&mut v, files::By::Name, false);
    v.into_iter().map(|e| (e.path.clone(), e.label().to_string())).collect()
}

/// One setting for everything in Windows, so its own windows follow at once.
pub fn set_habits(was: Habits, now: Habits) {
    let mut s = SHELLSTATEA::default();
    // In the order of the fields: fShowAllObjects, fShowExtensions, fShowSuperHidden, and in the second half fAutoCheckSelect.
    let all = [
        (SSF_SHOWALLOBJECTS, 1, 0, was.hidden != now.hidden, now.hidden),
        (SSF_SHOWEXTENSIONS, 1 << 1, 0, was.endings != now.endings, now.endings),
        (SSF_SHOWSUPERHIDDEN, 1 << 15, 0, was.system != now.system, now.system),
        (SSF_AUTOCHECKSELECT, 0, 1 << 3, was.boxes != now.boxes, now.boxes),
    ];
    let mut mask = SSF_MASK(0);
    for (what, one, two, changed, on) in all {
        if changed {
            mask |= what;
            if on {
                s._bitfield1 |= one;
                s._bitfield2 |= two;
            }
        }
    }
    if mask != SSF_MASK(0) {
        unsafe { SHGetSetSettings(Some(&mut s), mask, true) };
    }
    if was.compact != now.compact {
        folder::set_compact(now.compact);
    }
}

const DISK: u32 = 1;
fn answer(r: WIN32_ERROR) -> Result<()> {
    // Whoever cancels gets -1.
    if r.0 == 0 || r.0 == u32::MAX {
        Ok(())
    } else {
        Err(Error::from_hresult(r.to_hresult()))
    }
}
/// The window of Windows that gives a folder on another computer a letter, or takes it away.
pub fn map_drive(owner: isize) -> Result<()> {
    answer(unsafe { WNetConnectionDialog(crate::util::hwnd(owner), DISK) })
}
pub fn unmap_drive(owner: isize) -> Result<()> {
    answer(unsafe { WNetDisconnectDialog(Some(crate::util::hwnd(owner)), DISK) })
}
/// Take away one letter. Files that are open there keep it.
pub fn unmap(disk: &str) -> Result<()> {
    answer(unsafe { WNetCancelConnection2W(&HSTRING::from(disk.trim_end_matches('\\')), CONNECT_UPDATE_PROFILE, false) })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fileop::{carry_out, Job};

    #[test]
    fn packed_and_unpacked_again() {
        let (tell, told) = std::sync::mpsc::channel();
        fileop::alone(move || {
            let dir = std::env::temp_dir().canonicalize().unwrap().join(format!("clearpane-zip-{}", std::process::id()));
            std::fs::create_dir_all(dir.join("in/sub")).unwrap();
            std::fs::write(dir.join("in/gr\u{fc}n \u{17e}.txt"), "hello").unwrap();
            std::fs::write(dir.join("in/sub/b.txt"), "b").unwrap();
            let p = |s: &str| dir.join(s).to_string_lossy().trim_start_matches(r"\\?\").replace('/', "\\");
            std::fs::write(dir.join("in/sub/much.txt"), "much of the same ".repeat(60_000)).unwrap();
            std::fs::write(dir.join("in/sub/noise.bin"), (0..700_000u32).map(|n| (n.wrapping_mul(2_654_435_761) >> 13) as u8).collect::<Vec<_>>()).unwrap();
            let mut last = 0.0;
            let packed = crate::pack::pack(&[p("in/gr\u{fc}n \u{17e}.txt"), p("in/sub")], &p("t.zip"), |n| {
                last = n;
                true
            });
            let stopped = crate::pack::pack(&[p("in/sub")], &p("no.zip"), |_| false).is_err() && std::fs::read_dir(&dir).unwrap().count() == 2;
            let size = std::fs::metadata(dir.join("t.zip")).unwrap().len();
            assert!(packed.is_ok() && stopped && last == 1.0 && size < 750_000, "{packed:?} {stopped} {last} {size}");
            let mut seen: Vec<_> = folder::list(&p("t.zip")).unwrap().into_iter().map(|e| (e.name, e.folder, e.size)).collect();
            seen.sort();
            let deep: Vec<_> = folder::list(&p("t.zip/sub")).unwrap().into_iter().map(|e| (e.name, e.path)).collect();
            let out = carry_out(&Job::Unzip(p("t.zip"), p("out")), 0);
            for f in ["much.txt", "noise.bin"] {
                assert!(std::fs::read(dir.join("in/sub").join(f)).unwrap() == std::fs::read(dir.join("out/sub").join(f)).unwrap(), "{f}");
            }
            let text = (std::fs::read_to_string(dir.join("out/gr\u{fc}n \u{17e}.txt")), std::fs::read_to_string(dir.join("out/sub/b.txt")));
            let r = (out, seen, deep, text.0.ok(), text.1.ok(), p(""));
            let _ = std::fs::remove_dir_all(&dir);
            let _ = tell.send(r);
        });
        let (out, seen, deep, a, b, dir) = told.recv().unwrap();
        assert_eq!(out.error, None);
        assert_eq!(seen, [("gr\u{fc}n \u{17e}.txt".to_string(), false, 5), ("sub".into(), true, 0)]);
        assert_eq!((deep.len(), &deep[0]), (3, &("b.txt".to_string(), format!("{dir}t.zip\\sub\\b.txt"))));
        assert_eq!((a.as_deref(), b.as_deref()), (Some("hello"), Some("b")));
    }
    #[test]
    fn the_disks_say_what_is_free() {
        let (tell, told) = std::sync::mpsc::channel();
        fileop::alone(move || drop(tell.send(pc())));
        let v = told.recv().unwrap().unwrap();
        let c = v.iter().find(|e| e.path == "C:\\").unwrap();
        assert!(c.space.is_some_and(|(free, all)| free > 0 && free < all));
        assert!(by_shell(r"\\nas") && !by_shell(r"\\nas\films") && !by_shell("C:\\"));
    }
}
