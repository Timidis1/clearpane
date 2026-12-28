//! What takes up room on the disk, and what of it can go.
use crate::util::take;
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime};
use windows::Win32::UI::Shell::*;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Downloads,
    Documents,
    Pictures,
    Videos,
    Music,
    Desktop,
}
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Space {
    /// The folders of the user and what is in them, the largest first.
    pub folders: Vec<(Kind, String, u64)>,
    pub temp: u64,
    /// In the recycle bins of all disks.
    pub bin: u64,
}
/// Younger ones may still be needed by whoever wrote them.
const OLD: Duration = Duration::from_secs(7 * 24 * 3600);

/// Every file below, without following links: what is behind them is somewhere else.
fn walk(dir: &Path, each: &mut impl FnMut(&Path, &std::fs::Metadata)) {
    let mut left = vec![dir.to_path_buf()];
    while let Some(d) = left.pop() {
        for f in std::fs::read_dir(d).into_iter().flatten().flatten() {
            let Ok(m) = f.metadata() else { continue };
            use std::os::windows::fs::MetadataExt;
            const LINK: u32 = 0x400;
            // Kept online: it takes no room here.
            const AWAY: u32 = 0x40_1000;
            if m.is_dir() {
                if m.file_attributes() & LINK == 0 {
                    left.push(f.path());
                }
            } else if m.file_attributes() & AWAY == 0 {
                each(&f.path(), &m);
            }
        }
    }
}
fn old(m: &std::fs::Metadata, now: SystemTime) -> bool {
    let age = |t: std::io::Result<SystemTime>| t.ok().and_then(|t| now.duration_since(t).ok()).is_some_and(|d| d > OLD);
    age(m.modified()) && age(m.created())
}
fn temp() -> Option<PathBuf> {
    // Only the usual place: somebody may have set the variable to a folder with other things in it.
    let p = PathBuf::from(std::env::var_os("LOCALAPPDATA")?).join("Temp");
    p.is_dir().then_some(p)
}
fn size(dir: &Path) -> u64 {
    let mut n = 0;
    walk(dir, &mut |_, m| n += m.len());
    n
}
fn bin() -> u64 {
    let mut i = SHQUERYRBINFO { cbSize: size_of::<SHQUERYRBINFO>() as u32, ..Default::default() };
    unsafe { SHQueryRecycleBinW(None, &mut i) }.map_or(0, |_| i.i64Size.max(0) as u64)
}
/// Reads through all of it, so it takes a while.
pub fn look() -> Space {
    use windows::Win32::System::Threading::*;
    // Whatever else the computer is doing comes first.
    let calm = |how| unsafe { SetThreadPriority(GetCurrentThread(), how) };
    let _ = calm(THREAD_MODE_BACKGROUND_BEGIN);
    let s = measure();
    let _ = calm(THREAD_MODE_BACKGROUND_END);
    s
}
fn measure() -> Space {
    let folders = [
        (Kind::Downloads, FOLDERID_Downloads),
        (Kind::Documents, FOLDERID_Documents),
        (Kind::Pictures, FOLDERID_Pictures),
        (Kind::Videos, FOLDERID_Videos),
        (Kind::Music, FOLDERID_Music),
        (Kind::Desktop, FOLDERID_Desktop),
    ];
    let mut folders: Vec<_> = folders
        .into_iter()
        .filter_map(|(k, id)| {
            let p = unsafe { SHGetKnownFolderPath(&id, KF_FLAG_DEFAULT, None) }.ok().map(take).filter(|p| !p.is_empty())?;
            let n = size(Path::new(&p));
            Some((k, p, n))
        })
        .collect();
    folders.sort_by_key(|f| std::cmp::Reverse(f.2));
    let mut old_ones = 0;
    if let Some(t) = temp() {
        let now = SystemTime::now();
        walk(&t, &mut |_, m| old_ones += if old(m, now) { m.len() } else { 0 });
    }
    Space { folders, temp: old_ones, bin: bin() }
}
/// Files that programs left behind more than a week ago. What is in use stays.
pub fn clean_temp() -> bool {
    let Some(t) = temp() else { return false };
    let now = SystemTime::now();
    walk(&t, &mut |p, m| {
        if old(m, now) {
            let _ = std::fs::remove_file(p);
        }
    });
    true
}
pub fn empty_bin() -> bool {
    // Asked already. An empty one answers with an error.
    bin() == 0 || unsafe { SHEmptyRecycleBinW(None, None, SHERB_NOCONFIRMATION | SHERB_NOPROGRESSUI | SHERB_NOSOUND) }.is_ok()
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn sizes_are_added_up_and_young_files_are_not_old() {
        let d = std::env::temp_dir().join(format!("clearpane-space-{}", std::process::id()));
        std::fs::create_dir_all(d.join("a")).unwrap();
        std::fs::write(d.join("1"), [0; 10]).unwrap();
        std::fs::write(d.join("a").join("2"), [0; 32]).unwrap();
        assert_eq!(size(&d), 42);
        let m = std::fs::metadata(d.join("1")).unwrap();
        assert!(!old(&m, SystemTime::now()) && old(&m, SystemTime::now() + 2 * OLD));
        std::fs::remove_dir_all(&d).unwrap();
    }
}
