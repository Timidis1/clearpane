//! A closer look into files: what is written in them, and what they say about themselves.
use crate::folder::item;
use crate::util::{take, to_local};
use smooth_core::date::countdown;
use smooth_core::files::{self, By};
use std::io::Read;
use std::os::windows::fs::MetadataExt;
use windows::core::*;
use windows::Win32::Foundation::PROPERTYKEY;
use windows::Win32::Storage::IndexServer::*;
use windows::Win32::System::Com::StructuredStorage::{PropVariantToFileTime, PropVariantToInt64, PROPVARIANT};
use windows::Win32::System::Variant::PSTF_UTC;
use windows::Win32::UI::Shell::PropertiesSystem::*;
use windows::Win32::UI::Shell::*;

/// Looking into one that is only in the cloud would fetch it.
const AWAY: u32 = 0x0040_0000 | 0x0004_0000 | 0x1000;
fn away(path: &str) -> bool {
    std::fs::metadata(path).is_ok_and(|m| m.file_attributes() & AWAY != 0)
}

/// Is every word of it written in the file?
pub fn says(path: &str, query: &str) -> bool {
    let words: Vec<String> = query.split_whitespace().map(|w| w.to_lowercase()).collect();
    !words.is_empty() && text(path).is_some_and(|t| words.iter().all(|w| t.contains(w.as_str())))
}
/// What is written in it, in small letters.
pub fn text(path: &str) -> Option<String> {
    const MOST: u64 = 8 << 20;
    if away(path) {
        return None;
    }
    let ext = files::last(path).rsplit_once('.').map(|(_, e)| e.to_lowercase()).unwrap_or_default();
    let text = if matches!(ext.as_str(), "pdf" | "doc" | "docx" | "docm" | "xls" | "xlsx" | "xlsm" | "ppt" | "pptx" | "odt" | "ods" | "odp" | "rtf" | "msg" | "one") {
        filtered(path, MOST as usize)
    } else {
        // Films and programs are found out by their first bytes.
        let read = || -> std::io::Result<Vec<u8>> {
            let mut f = std::fs::File::open(path)?;
            let mut b = vec![];
            f.by_ref().take(4096).read_to_end(&mut b)?;
            if files::words(&b).is_some() {
                f.take(MOST).read_to_end(&mut b)?;
            }
            Ok(b)
        };
        read().ok().and_then(|b| files::words(&b))
    };
    text.map(|t| t.to_lowercase())
}
/// The text of a document, the way the search of Windows gets at it.
fn filtered(path: &str, most: usize) -> Option<String> {
    unsafe {
        let mut p = std::ptr::null_mut();
        LoadIFilter(&HSTRING::from(path), None::<&IUnknown>, &mut p).ok()?;
        let f = IFilter::from_raw(p);
        let mut flags = 0;
        let how = IFILTER_INIT_CANON_PARAGRAPHS.0 | IFILTER_INIT_CANON_SPACES.0 | IFILTER_INIT_APPLY_INDEX_ATTRIBUTES.0;
        if f.Init(how as u32, &[], &mut flags) != 0 {
            return None;
        }
        let mut out = String::new();
        let mut chunk = STAT_CHUNK::default();
        let mut b = [0u16; 4096];
        // Broken documents may go on forever without saying anything.
        for _ in 0..200_000 {
            match f.GetChunk(&mut chunk) {
                0 => {}
                FILTER_E_EMBEDDING_UNAVAILABLE_I | FILTER_E_LINK_UNAVAILABLE_I => continue,
                _ => break,
            }
            if chunk.flags.0 & CHUNK_TEXT.0 == 0 {
                continue;
            }
            // Pieces of one sentence stay together.
            if chunk.breakType != CHUNK_NO_BREAK {
                out.push(' ');
            }
            loop {
                let mut n = b.len() as u32 - 1;
                if f.GetText(&mut n, PWSTR(b.as_mut_ptr())) < 0 {
                    break;
                }
                out.push_str(&String::from_utf16_lossy(&b[..(n as usize).min(b.len())]));
                if out.len() > most {
                    return Some(out);
                }
            }
        }
        Some(out)
    }
}
const FILTER_E_EMBEDDING_UNAVAILABLE_I: i32 = 0x8004_1707_u32 as i32;
const FILTER_E_LINK_UNAVAILABLE_I: i32 = 0x8004_1708_u32 as i32;

/// The name Windows has for it, and one for films if they have another.
fn names(by: By) -> [PCWSTR; 2] {
    let one = match by {
        By::Taken => return [w!("System.Photo.DateTaken"), w!("System.Media.DateEncoded")],
        By::Length => w!("System.Media.Duration"),
        By::Title => w!("System.Title"),
        By::Artist => w!("System.Music.Artist"),
        By::Album => w!("System.Music.AlbumTitle"),
        By::Track => w!("System.Music.TrackNumber"),
        By::Author => w!("System.Author"),
        By::Tags => w!("System.Keywords"),
        By::Rating => w!("System.Rating"),
        By::Version => w!("System.FileVersion"),
        By::Company => w!("System.Company"),
        _ => PCWSTR::null(),
    };
    [one, PCWSTR::null()]
}
/// The shape of a picture, and what else was asked for.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Look {
    pub ratio: f32,
    pub facts: Vec<(By, String, i64)>,
}
/// On a thread like those that have windows.
pub fn look(path: &str, wanted: &[By]) -> Look {
    let mut l = Look::default();
    if away(path) {
        return l;
    }
    let Ok(i) = item(path).and_then(|i| i.cast::<IShellItem2>()) else { return l };
    let value = |name: PCWSTR| -> Option<(PROPVARIANT, IPropertyDescription)> {
        unsafe {
            let mut p = std::ptr::null_mut();
            PSGetPropertyDescriptionByName(name, &IPropertyDescription::IID, &mut p).ok()?;
            let d = IPropertyDescription::from_raw(p);
            let mut key = PROPERTYKEY::default();
            d.GetPropertyKey(&mut key).ok()?;
            let v = i.GetProperty(&key).ok()?;
            (!v.is_empty()).then_some((v, d))
        }
    };
    let number = |name: PCWSTR| value(name).and_then(|v| unsafe { PropVariantToInt64(&v.0) }.ok()).filter(|n| *n > 0);
    for by in wanted {
        if *by == By::Dimensions {
            let one = |a, b| Some((number(a)?, number(b)?));
            let Some((mut w, mut h)) = one(w!("System.Image.HorizontalSize"), w!("System.Image.VerticalSize")).or_else(|| one(w!("System.Video.FrameWidth"), w!("System.Video.FrameHeight"))) else {
                continue;
            };
            l.facts.push((*by, format!("{w} \u{d7} {h}"), w * h));
            // Held upright: the picture itself lies on its side.
            let turned = number(w!("System.Photo.Orientation")).is_some_and(|n| (5..=8).contains(&n)) || number(w!("System.Video.Orientation")).is_some_and(|n| n == 90 || n == 270);
            if turned {
                std::mem::swap(&mut w, &mut h);
            }
            l.ratio = w as f32 / h as f32;
            continue;
        }
        let Some((v, d)) = names(*by).into_iter().filter(|n| !n.is_null()).find_map(&value) else { continue };
        let fact = match by {
            By::Taken => unsafe { PropVariantToFileTime(&v, PSTF_UTC) }.ok().map(|t| {
                let at = to_local((((t.dwHighDateTime as i64) << 32 | t.dwLowDateTime as i64) - 116_444_736_000_000_000) / 10_000_000);
                (String::new(), at)
            }),
            By::Length => unsafe { PropVariantToInt64(&v) }.ok().map(|n| (countdown((n + 5_000_000) / 10_000_000), n)),
            _ => unsafe { d.FormatForDisplay(&v, PDFF_DEFAULT) }.ok().map(|s| {
                let s: String = take(s).chars().filter(|c| !matches!(c, '\u{200e}' | '\u{200f}')).collect();
                let n = if matches!(by, By::Track | By::Rating) { unsafe { PropVariantToInt64(&v) }.unwrap_or(0) } else { 0 };
                (s, n)
            }),
        };
        if let Some((s, n)) = fact.filter(|f| !f.0.trim().is_empty() || *by == By::Taken) {
            l.facts.push((*by, s, n));
        }
    }
    l
}

#[cfg(test)]
mod tests {
    use super::*;
    fn alone<T: Send + 'static>(f: impl FnOnce() -> T + Send + 'static) -> T {
        let (tell, told) = std::sync::mpsc::channel();
        crate::fileop::alone(move || drop(tell.send(f())));
        told.recv().unwrap()
    }
    #[test]
    fn what_is_written_in_a_file() {
        let dir = std::env::temp_dir().join(format!("clearpane-says-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let p = |n: &str| dir.join(n).to_string_lossy().into_owned();
        std::fs::write(p("a.txt"), format!("{} The Lake in the evening", "x ".repeat(9000))).unwrap();
        std::fs::write(p("b.bin"), b"\0\0lake\0").unwrap();
        std::fs::write(p("c.rtf"), r"{\rtf1\ansi {\b A la}ke at night\par}").unwrap();
        assert!(says(&p("a.txt"), "evening LAKE") && !says(&p("a.txt"), "lake morning") && !says(&p("a.txt"), " "));
        assert!(!says(&p("b.bin"), "lake") && !says(&p("none.txt"), "lake"));
        // Not every Windows can read these, but none may stumble over them.
        let rtf = p("c.rtf");
        let _ = alone(move || says(&rtf, "lake"));
        let _ = std::fs::remove_dir_all(&dir);
    }
    #[test]
    fn a_closer_look_at_a_picture() {
        let dir = std::env::temp_dir().join(format!("clearpane-look-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let p = dir.join("a.bmp").to_string_lossy().into_owned();
        let mut b = b"BM\x4e\0\0\0\0\0\0\0\x36\0\0\0\x28\0\0\0\x04\0\0\0\x02\0\0\0\x01\0\x18\0".to_vec();
        b.resize(54 + 24, 0);
        std::fs::write(&p, b).unwrap();
        let exe = format!(r"{}\explorer.exe", std::env::var("SystemRoot").unwrap());
        let (bmp, exe) = alone(move || (look(&p, &[By::Dimensions, By::Taken, By::Length]), look(&exe, &[By::Version, By::Company])));
        let _ = std::fs::remove_dir_all(&dir);
        assert_eq!((bmp.ratio, bmp.facts), (2.0, vec![(By::Dimensions, "4 \u{d7} 2".to_string(), 8)]));
        assert_eq!(exe.facts.len(), 2, "{exe:?}");
    }
}
