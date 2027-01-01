//! What Windows knows about a file: the lines of its own details pane, in its own words, and the beginning of a text.
use crate::folder::item;
use crate::util::take;
use windows::core::*;
use windows::Win32::Foundation::PROPERTYKEY;
use windows::Win32::UI::Shell::PropertiesSystem::*;
use windows::Win32::UI::Shell::*;

#[derive(Clone, Debug, Default, PartialEq)]
pub struct About {
    /// What it is called, and what it is.
    pub facts: Vec<(String, String)>,
    pub text: Option<String>,
}

/// System.PropList.PreviewDetails
const LINES: PROPERTYKEY = PROPERTYKEY { fmtid: GUID::from_u128(0xC9944A21_A406_48FE_8225_AEC7E24C211B), pid: 8 };
/// Said elsewhere, or of no use here.
const NOT: [&str; 8] = [
    "System.ItemNameDisplay",
    "System.ItemTypeText",
    "System.OfflineAvailability",
    "System.OfflineStatus",
    "System.SharedWith",
    "System.ComputerName",
    "System.StorageProviderState",
    "System.ThumbnailCacheId",
];

pub fn about(path: &str) -> About {
    About { facts: facts(path).unwrap_or_default(), text: beginning(path, 6000) }
}
fn facts(path: &str) -> Result<Vec<(String, String)>> {
    let mut v = vec![];
    unsafe {
        let i: IShellItem2 = item(path)?.cast()?;
        let list: IPropertyDescriptionList = i.GetPropertyDescriptionList(&LINES)?;
        let store: IPropertyStore = i.GetPropertyStore(GPS_BESTEFFORT)?;
        for n in 0..list.GetCount()? {
            let d: IPropertyDescription = list.GetAt(n)?;
            let mut key = PROPERTYKEY::default();
            d.GetPropertyKey(&mut key)?;
            if d.GetCanonicalName().map(take).is_ok_and(|c| NOT.contains(&c.as_str())) {
                continue;
            }
            let Ok(value) = store.GetValue(&key) else { continue };
            if value.is_empty() {
                continue;
            }
            let Ok(shown) = d.FormatForDisplay(&value, PDFF_DEFAULT) else { continue };
            // Dates are wrapped in marks for the direction of the writing.
            let shown: String = take(shown).chars().filter(|c| !matches!(c, '\u{200e}' | '\u{200f}')).collect();
            if let (Ok(name), false) = (d.GetDisplayName().map(take), shown.trim().is_empty()) {
                v.push((name, shown));
            }
        }
    }
    Ok(v)
}
/// Looking into one that is only in the cloud would fetch it.
pub(crate) fn here(path: &str) -> bool {
    use std::os::windows::fs::MetadataExt;
    const AWAY: u32 = 0x0040_0000 | 0x0004_0000 | 0x1000;
    std::fs::metadata(path).is_ok_and(|m| m.is_file() && m.file_attributes() & AWAY == 0)
}
/// Only of files that are here, and that could be text.
pub(crate) fn beginning(path: &str, most: u64) -> Option<String> {
    use std::io::Read;
    if !here(path) {
        return None;
    }
    let mut b = vec![];
    std::fs::File::open(path).ok()?.take(most).read_to_end(&mut b).ok()?;
    smooth_core::files::words(&b)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn what_windows_says_about_a_file() {
        let (tell, told) = std::sync::mpsc::channel();
        crate::fileop::alone(move || {
            let win = std::env::var("SystemRoot").unwrap();
            let _ = tell.send((about(&format!(r"{win}\win.ini")), about(&format!(r"{win}\explorer.exe"))));
        });
        let (ini, exe) = told.recv().unwrap();
        assert!(ini.facts.len() >= 2 && ini.text.is_some_and(|t| t.contains('[')), "{:?}", ini.facts);
        assert!(exe.facts.len() >= 2 && exe.text.is_none());
    }
}
