//! What a search lets through: by the kind of file, by date, by size, and where it looks.
use crate::date::Date;
use crate::files::Entry;
use crate::i18n::tr;
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Kin {
    Folder,
    Picture,
    Video,
    Music,
    Document,
    Program,
    Archive,
    Mail,
    Link,
}
impl Kin {
    pub const ALL: [Kin; 9] = [Kin::Folder, Kin::Picture, Kin::Video, Kin::Music, Kin::Document, Kin::Program, Kin::Archive, Kin::Mail, Kin::Link];
}
/// By the ending in small letters.
pub fn kin(ext: &str) -> Option<Kin> {
    Some(match ext {
        "png" | "jpg" | "jpeg" | "jfif" | "bmp" | "gif" | "tif" | "tiff" | "webp" | "heic" | "heif" | "avif" | "jxl" | "svg" | "psd" | "raw" | "cr2" | "cr3" | "nef" | "arw" | "dng" | "orf"
        | "rw2" | "raf" => Kin::Picture,
        "mp4" | "mkv" | "mov" | "avi" | "wmv" | "webm" | "m4v" | "mpg" | "mpeg" | "3gp" | "mts" | "m2ts" | "flv" => Kin::Video,
        "mp3" | "flac" | "wav" | "m4a" | "aac" | "ogg" | "opus" | "wma" | "aif" | "aiff" | "mid" | "midi" => Kin::Music,
        "pdf" | "doc" | "docx" | "docm" | "dotx" | "odt" | "rtf" | "txt" | "md" | "xls" | "xlsx" | "xlsm" | "ods" | "csv" | "ppt" | "pptx" | "odp" | "pages" | "numbers" | "epub" | "one" | "xps" => {
            Kin::Document
        }
        "exe" | "msi" | "msix" | "appx" | "bat" | "cmd" | "ps1" | "com" | "scr" => Kin::Program,
        "eml" | "msg" => Kin::Mail,
        "lnk" | "url" | "website" => Kin::Link,
        e if crate::files::packed(e) => Kin::Archive,
        _ => return None,
    })
}
pub fn of(e: &Entry) -> Option<Kin> {
    if e.folder {
        Some(Kin::Folder)
    } else {
        kin(&e.ext())
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum When {
    Today,
    Yesterday,
    Week,
    LastWeek,
    Month,
    LastMonth,
    Year,
    LastYear,
    /// Both of them included.
    Between(Date, Date),
}
impl When {
    pub const ALL: [When; 8] = [When::Today, When::Yesterday, When::Week, When::LastWeek, When::Month, When::LastMonth, When::Year, When::LastYear];
    /// As it is typed.
    pub fn word(self) -> &'static str {
        match self {
            When::Today => "today",
            When::Yesterday => "yesterday",
            When::Week => "thisweek",
            When::LastWeek => "lastweek",
            When::Month => "thismonth",
            When::LastMonth => "lastmonth",
            When::Year => "thisyear",
            When::LastYear => "lastyear",
            When::Between(..) => "",
        }
    }
    pub fn label(self) -> &'static str {
        match self {
            When::Today => tr("Today"),
            When::Yesterday => tr("Yesterday"),
            When::Week => tr("This week"),
            When::LastWeek => tr("Last week"),
            When::Month => tr("This month"),
            When::LastMonth => tr("Last month"),
            When::Year => tr("This year"),
            When::LastYear => tr("Last year"),
            When::Between(..) => "",
        }
    }
    /// The first day and the last one.
    pub fn days(self, today: Date, monday: bool) -> (Date, Date) {
        let week = today.week_start(monday);
        let month = Date::new(today.y, today.m, 1);
        let year = Date::new(today.y, 1, 1);
        match self {
            When::Today => (today, today),
            When::Yesterday => (today.add(-1), today.add(-1)),
            When::Week => (week, week.add(6)),
            When::LastWeek => (week.add(-7), week.add(-1)),
            When::Month => (month, month.add_months(1).add(-1)),
            When::LastMonth => (month.add_months(-1), month.add(-1)),
            When::Year => (year, Date::new(today.y, 12, 31)),
            When::LastYear => (Date::new(today.y - 1, 1, 1), year.add(-1)),
            When::Between(a, b) if a.days() > b.days() => (b, a),
            When::Between(a, b) => (a, b),
        }
    }
}

/// The sizes Windows has names for.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Big {
    Empty,
    Tiny,
    Small,
    Medium,
    Large,
    Huge,
    Giant,
}
impl Big {
    pub const ALL: [Big; 7] = [Big::Empty, Big::Tiny, Big::Small, Big::Medium, Big::Large, Big::Huge, Big::Giant];
    /// The least and the most.
    pub fn bytes(self) -> (i64, i64) {
        const KB: i64 = 1 << 10;
        const MB: i64 = 1 << 20;
        match self {
            Big::Empty => (0, 0),
            Big::Tiny => (1, 16 * KB),
            Big::Small => (16 * KB + 1, MB),
            Big::Medium => (MB + 1, 128 * MB),
            Big::Large => (128 * MB + 1, 1024 * MB),
            Big::Huge => (1024 * MB + 1, 4096 * MB),
            Big::Giant => (4096 * MB + 1, i64::MAX),
        }
    }
    pub fn word(self) -> &'static str {
        match self {
            Big::Empty => "empty",
            Big::Tiny => "tiny",
            Big::Small => "small",
            Big::Medium => "medium",
            Big::Large => "large",
            Big::Huge => "huge",
            Big::Giant => "gigantic",
        }
    }
    pub fn label(self) -> &'static str {
        match self {
            Big::Empty => tr("Empty"),
            Big::Tiny => tr("Tiny"),
            Big::Small => tr("Small"),
            Big::Medium => tr("Medium"),
            Big::Large => tr("Large"),
            Big::Huge => tr("Huge"),
            Big::Giant => tr("Gigantic"),
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Reach {
    /// The folder and everything in it.
    #[default]
    Below,
    Here,
    Everywhere,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Sieve {
    pub kin: Option<Kin>,
    pub when: Option<When>,
    pub big: Option<Big>,
    pub reach: Reach,
    /// Also what is written in files, and the names in archives.
    pub contents: bool,
    pub packed: bool,
}
impl Sieve {
    /// Does it say what to look for, even without a word?
    pub fn any(&self) -> bool {
        self.kin.is_some() || self.when.is_some() || self.big.is_some()
    }
    pub fn passes(&self, e: &Entry, today: Date, monday: bool) -> bool {
        let day = Date::of(e.modified).days();
        self.kin.is_none_or(|k| of(e) == Some(k))
            && self.big.is_none_or(|b| !e.folder && (b.bytes().0..=b.bytes().1).contains(&(e.size as i64)))
            && self.when.is_none_or(|w| {
                let (a, b) = w.days(today, monday);
                (a.days()..=b.days()).contains(&day)
            })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn what_goes_through() {
        // A Monday.
        let today = Date::new(2026, 12, 28);
        let e = |name: &str, d: Date, size: u64| Entry { name: name.into(), size, modified: d.at(60), ..Default::default() };
        let pic = e("a.JPG", today.add(-1), 5 << 20);
        let ok = |s: Sieve, e: &Entry| s.passes(e, today, true);
        let any = Sieve::default();
        assert!(ok(any, &pic) && !any.any());
        assert!(ok(Sieve { kin: Some(Kin::Picture), ..any }, &pic) && !ok(Sieve { kin: Some(Kin::Music), ..any }, &pic));
        assert!(ok(Sieve { big: Some(Big::Medium), ..any }, &pic) && !ok(Sieve { big: Some(Big::Small), ..any }, &pic));
        let when = |w| ok(Sieve { when: Some(w), ..any }, &pic);
        assert!(when(When::Yesterday) && when(When::LastWeek) && when(When::Month) && when(When::Year));
        assert!(!when(When::Today) && !when(When::Week) && !when(When::LastMonth) && !when(When::LastYear));
        assert!(when(When::Between(today, today.add(-5))), "either way round");
        let folder = Entry { folder: true, ..e("x.jpg", today, 0) };
        assert!(ok(Sieve { kin: Some(Kin::Folder), ..any }, &folder) && !ok(Sieve { kin: Some(Kin::Picture), ..any }, &folder));
        assert!(!ok(Sieve { big: Some(Big::Empty), ..any }, &folder));
    }
    #[test]
    fn around_new_year() {
        let d = |w: When| w.days(Date::new(2026, 1, 2), false);
        assert_eq!(d(When::LastMonth), (Date::new(2025, 12, 1), Date::new(2025, 12, 31)));
        assert_eq!(d(When::LastYear), (Date::new(2025, 1, 1), Date::new(2025, 12, 31)));
        assert_eq!(d(When::Month).1, Date::new(2026, 1, 31));
    }
}
