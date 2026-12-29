//! What can be typed into a search beside plain words, the way Windows writes it: `kind:picture size:>10MB (cat OR dog) -old`.
use crate::date::Date;
use crate::files::{self, By, Entry};
use crate::i18n::{month, tr};
use crate::sieve::{self, Kin, Sieve, When};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Key {
    Name,
    Ext,
    Kind,
    Type,
    Size,
    Date,
    Created,
    Accessed,
    /// The folder it is in, and all of the path.
    Folder,
    Path,
    Content,
    Width,
    Height,
    /// What only a look into the file tells.
    Of(By),
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum How {
    Has,
    Is,
    Starts,
    Ends,
}
#[derive(Clone, Debug, PartialEq)]
pub enum Ask {
    All(Vec<Ask>),
    Any(Vec<Ask>),
    Not(Box<Ask>),
    /// In the name, or in the file if files are read.
    Word(String),
    Text(Key, How, String),
    /// Numbers, or days since 1970. Both ends belong to it.
    Span(Key, i64, i64),
    Kin(Kin),
}
/// What a typed date depends on.
#[derive(Clone, Copy, Debug)]
pub struct Clock {
    pub today: Date,
    pub monday: bool,
    /// Whether the month or the day comes first. A year in front always speaks for itself.
    pub month_first: bool,
}
/// What is asked about a file. The two that take long are only called when nothing else decides.
pub struct Subject<'a> {
    pub e: &'a Entry,
    pub contents: bool,
    pub fact: &'a dyn Fn(By) -> Option<(String, i64)>,
    /// In small letters.
    pub text: &'a dyn Fn() -> Option<std::rc::Rc<str>>,
}

const KEYS: &[(Key, &[&str], &[&str])] = &[
    (Key::Name, &["name", "filename", "itemname", "itemnamedisplay"], &["Name"]),
    (Key::Ext, &["ext", "extension", "fileext", "fileextension"], &[]),
    (Key::Kind, &["kind", "is", "isa"], &[]),
    (Key::Type, &["type", "itemtype", "itemtypetext"], &["Type"]),
    (Key::Size, &["size", "filesize"], &["Size"]),
    (Key::Date, &["date", "modified", "datemodified", "datechanged"], &["Date", "Date modified"]),
    (Key::Created, &["created", "datecreated"], &["Date created"]),
    (Key::Accessed, &["accessed", "dateaccessed", "opened", "dateopened"], &["Date opened"]),
    (Key::Folder, &["folder", "in", "foldername", "itemfoldernamedisplay"], &[]),
    (Key::Path, &["path", "under", "folderpath", "directory", "itempathdisplay", "itemfolderpathdisplay"], &[]),
    (Key::Content, &["content", "contents", "search.contents"], &[]),
    (Key::Width, &["width", "framewidth", "horizontalsize", "image.horizontalsize", "video.framewidth"], &[]),
    (Key::Height, &["height", "frameheight", "verticalsize", "image.verticalsize", "video.frameheight"], &[]),
    (Key::Of(By::Taken), &["taken", "datetaken", "photo.datetaken"], &["Date taken"]),
    (Key::Of(By::Dimensions), &["dimensions", "image.dimensions"], &["Dimensions"]),
    (Key::Of(By::Length), &["length", "duration", "media.duration"], &["Length"]),
    (Key::Of(By::Title), &["title"], &["Title"]),
    (Key::Of(By::Artist), &["artist", "artists", "music.artist"], &["Artists"]),
    (Key::Of(By::Album), &["album", "music.albumtitle"], &["Album"]),
    (Key::Of(By::Track), &["track", "tracknumber", "#", "music.tracknumber"], &["Track"]),
    (Key::Of(By::Author), &["author", "authors", "by"], &["Authors"]),
    (Key::Of(By::Tags), &["tag", "tags", "keyword", "keywords"], &["Tags"]),
    (Key::Of(By::Rating), &["rating", "stars"], &["Rating"]),
    (Key::Of(By::Version), &["version", "fileversion"], &["File version"]),
    (Key::Of(By::Company), &["company"], &["Company"]),
];
const KINDS: &[(Kin, &[&str], &str)] = &[
    (Kin::Folder, &["folder", "folders", "directory"], "Folders"),
    (Kin::Picture, &["picture", "pictures", "pics", "pic", "image", "images", "photo", "photos"], "Pictures"),
    (Kin::Video, &["video", "videos", "movie", "movies", "film", "films"], "Videos"),
    (Kin::Music, &["music", "song", "songs", "audio"], "Music"),
    (Kin::Document, &["document", "documents", "doc", "docs"], "Documents"),
    (Kin::Program, &["program", "programs", "app", "apps"], "Programs"),
    (Kin::Archive, &["archive", "archives", "zip"], "Archives"),
    (Kin::Mail, &["email", "emails", "e-mail", "mail"], "Emails"),
    (Kin::Link, &["link", "links", "shortcut", "shortcuts"], "Links"),
];
fn squeezed(s: &str) -> String {
    s.to_lowercase().chars().filter(|c| !c.is_whitespace()).collect()
}
/// By what it is called in the language of the screen, or in English, as in every Windows.
fn key(s: &str) -> Option<Key> {
    let s = squeezed(s);
    let s = s.strip_prefix("system.").unwrap_or(&s);
    KEYS.iter().find(|k| k.1.contains(&s)).or_else(|| KEYS.iter().find(|k| k.2.iter().any(|t| squeezed(tr(t)) == s))).map(|k| k.0)
}
pub fn kin(s: &str) -> Option<Kin> {
    let s = squeezed(s);
    let whole = KINDS.iter().find(|k| k.1.contains(&s.as_str()) || squeezed(tr(k.2)) == s);
    // Half typed.
    whole.or_else(|| KINDS.iter().find(|k| s.len() > 1 && k.1.iter().any(|n| n.starts_with(&s)))).map(|k| k.0)
}
/// The English word for it.
pub fn kin_word(k: Kin) -> &'static str {
    KINDS.iter().find(|x| x.0 == k).map_or("", |x| x.1[0])
}

/// What is typed for it.
pub fn word_of(k: Key) -> &'static str {
    KEYS.iter().find(|x| x.0 == k).map_or("", |x| x.1[0])
}

impl Key {
    fn dated(self) -> bool {
        matches!(self, Key::Date | Key::Created | Key::Accessed | Key::Of(By::Taken))
    }
    fn counted(self) -> bool {
        self.dated() || matches!(self, Key::Size | Key::Width | Key::Height | Key::Of(By::Length | By::Track | By::Rating))
    }
}

/// Nothing if there are only plain words in it.
pub fn parse(q: &str, clock: Clock) -> Option<Ask> {
    let mut p = Parser { s: q.chars().collect(), i: 0, clock, special: false };
    let ask = p.any();
    if !p.special {
        return None;
    }
    // Brackets alone belong to names, as in "Photo (1)".
    Some(ask.sorted())
}

struct Parser {
    s: Vec<char>,
    i: usize,
    clock: Clock,
    special: bool,
}
impl Parser {
    fn space(&mut self) {
        while self.s.get(self.i).is_some_and(|c| c.is_whitespace()) {
            self.i += 1;
        }
    }
    /// Up to a space or the end of a group.
    fn peek_run(&self) -> String {
        let mut open = 0;
        self.s[self.i.min(self.s.len())..]
            .iter()
            .take_while(|c| {
                open += (**c == '(') as i32 - (**c == ')') as i32;
                !c.is_whitespace() && open >= 0
            })
            .collect()
    }
    fn word(&mut self, w: &str) -> bool {
        self.space();
        let is = self.peek_run() == w;
        if is {
            self.i += w.len();
        }
        is
    }
    fn any(&mut self) -> Ask {
        let mut v = vec![self.all()];
        while self.word("OR") {
            self.special = true;
            v.push(self.all());
        }
        if v.len() == 1 {
            v.remove(0)
        } else {
            // Nothing after it yet.
            v.retain(|a| *a != Ask::All(vec![]));
            Ask::Any(v)
        }
    }
    fn all(&mut self) -> Ask {
        let mut v = vec![];
        loop {
            self.space();
            match self.s.get(self.i) {
                None | Some(')') => break,
                _ if self.peek_run() == "OR" => break,
                _ => {}
            }
            if self.word("AND") {
                self.special = true;
                continue;
            }
            v.push(self.one());
        }
        if v.len() == 1 {
            v.remove(0)
        } else {
            Ask::All(v)
        }
    }
    fn one(&mut self) -> Ask {
        let minus = self.s[self.i] == '-' && self.s.get(self.i + 1).is_some_and(|c| !c.is_whitespace() && *c != '-');
        if minus || self.word("NOT") {
            self.i += minus as usize;
            self.special = true;
            self.space();
            return match self.s.get(self.i) {
                None | Some(')') => Ask::All(vec![]),
                _ => match self.one() {
                    Ask::All(v) if v.is_empty() => Ask::All(v),
                    a => Ask::Not(Box::new(a)),
                },
            };
        }
        match self.s[self.i] {
            '"' => {
                self.special = true;
                let t = self.quoted();
                if t.is_empty() {
                    Ask::All(vec![])
                } else {
                    Ask::Word(t)
                }
            }
            '(' => {
                self.i += 1;
                let a = self.any();
                self.i += (self.s.get(self.i) == Some(&')')) as usize;
                a
            }
            _ => self.keyed().unwrap_or_else(|| {
                let r = self.peek_run();
                self.i += r.chars().count().max(1);
                Ask::Word(r)
            }),
        }
    }
    fn quoted(&mut self) -> String {
        self.i += 1;
        let t: String = self.s[self.i..].iter().take_while(|c| **c != '"').collect();
        self.i = (self.i + t.chars().count() + 1).min(self.s.len());
        t.trim().to_string()
    }
    fn keyed(&mut self) -> Option<Ask> {
        let r = self.peek_run();
        let n = r.chars().take_while(|c| !matches!(c, ':' | '<' | '>' | '=' | '"' | '(')).count();
        let sign = r.chars().nth(n).filter(|c| matches!(c, ':' | '<' | '>' | '='))?;
        let k = key(&r.chars().take(n).collect::<String>())?;
        self.special = true;
        self.i += n + (sign == ':') as usize;
        Some(self.value(k))
    }
    /// What comes after the colon.
    fn value(&mut self, k: Key) -> Ask {
        self.space();
        let rest: String = self.s[self.i.min(self.s.len())..].iter().take(2).collect();
        let op = ["<>", ">=", "<=", "~<", "~>", "~=", "~!", ">", "<", "="].into_iter().find(|o| rest.starts_with(o)).unwrap_or("");
        self.i += op.len();
        self.space();
        let one = match self.s.get(self.i) {
            None | Some(')') => return Ask::All(vec![]),
            Some('(') => {
                self.i += 1;
                let mut v = vec![];
                let (mut either, mut not) = (false, false);
                loop {
                    self.space();
                    match self.s.get(self.i) {
                        None => break,
                        Some(')') => {
                            self.i += 1;
                            break;
                        }
                        _ => {}
                    }
                    if self.word("OR") {
                        either = true;
                    } else if self.word("NOT") {
                        not = true;
                    } else if !self.word("AND") {
                        let a = self.value(k);
                        v.push(if std::mem::take(&mut not) { Ask::Not(Box::new(a)) } else { a });
                    }
                }
                if either {
                    Ask::Any(v)
                } else {
                    Ask::All(v)
                }
            }
            Some('"') => {
                let t = self.quoted();
                self.test(k, op, &t, true)
            }
            _ => {
                let mut t = self.peek_run();
                self.i += t.chars().count();
                self.more_words(k, &mut t);
                self.test(k, op, &t, false)
            }
        };
        if matches!(op, "<>" | "~!") {
            Ask::Not(Box::new(one))
        } else {
            one
        }
    }
    /// "last week" and "10 MB" are one value, even without quotes.
    fn more_words(&mut self, k: Key, t: &mut String) {
        let at = self.i;
        self.space();
        let next = self.peek_run();
        let low = t.to_lowercase();
        let number = low.ends_with(|c: char| c.is_ascii_digit());
        let joins = if k.dated() {
            let both = format!("{t} {next}");
            !next.is_empty() && !number && days(&both, self.clock).is_some()
        } else {
            number
                && match k {
                    Key::Size => unit(&next).is_some(),
                    Key::Of(By::Length) => seconds(&next).is_some(),
                    Key::Of(By::Rating) => matches!(next.to_lowercase().as_str(), "star" | "stars"),
                    _ => false,
                }
        };
        if joins {
            self.i += next.chars().count();
            t.push(' ');
            t.push_str(&next);
        } else {
            self.i = at;
        }
    }
    fn test(&self, k: Key, op: &str, t: &str, quoted: bool) -> Ask {
        if t.is_empty() {
            return Ask::All(vec![]);
        }
        if k == Key::Kind {
            return kin(t).map_or(Ask::Any(vec![]), Ask::Kin);
        }
        if k.counted() {
            let of = |t: &str| span(k, t, self.clock);
            if let Some((a, b)) = t.split_once("..") {
                let lo = if a.is_empty() { Some(i64::MIN) } else { of(a).map(|s| s.0) };
                let hi = if b.is_empty() { Some(i64::MAX) } else { of(b).map(|s| s.1) };
                return match (lo, hi) {
                    (Some(lo), Some(hi)) => Ask::Span(k, lo, hi),
                    _ => Ask::Any(vec![]),
                };
            }
            // Nothing is of a size nobody can read.
            let Some((lo, hi)) = of(t) else { return Ask::Any(vec![]) };
            return match op {
                ">" => Ask::Span(k, hi.saturating_add(1), i64::MAX),
                ">=" => Ask::Span(k, lo, i64::MAX),
                "<" => Ask::Span(k, i64::MIN, lo.saturating_sub(1)),
                "<=" => Ask::Span(k, i64::MIN, hi),
                "" | "<>" if k == Key::Size => {
                    let (lo, hi) = about(t).unwrap_or((lo, hi));
                    Ask::Span(k, lo, hi)
                }
                _ => Ask::Span(k, lo, hi),
            };
        }
        let how = match op {
            "=" | "<>" => How::Is,
            "~<" => How::Starts,
            "~>" => How::Ends,
            _ if k == Key::Ext => How::Is,
            _ => How::Has,
        };
        let t = if k == Key::Ext { t.trim_start_matches("*.").trim_start_matches('.') } else { t };
        if quoted || how != How::Has {
            Ask::Text(k, how, t.to_lowercase())
        } else {
            Ask::Text(k, how, t.trim_matches('"').to_lowercase())
        }
    }
}

/// The first and the last number a value stands for.
fn span(k: Key, t: &str, clock: Clock) -> Option<(i64, i64)> {
    match k {
        _ if k.dated() => days(t, clock).map(|d| (d.0.days(), d.1.days())),
        Key::Size => sieve::Big::ALL.iter().find(|b| b.word() == t.to_lowercase() || squeezed(b.label()) == squeezed(t)).map(|b| b.bytes()).or_else(|| {
            let (n, u) = amount(t)?;
            let n = (n * u.unwrap_or(1) as f64).round() as i64;
            Some((n, n))
        }),
        Key::Of(By::Length) => {
            const S: i64 = 10_000_000;
            let named = match t.to_lowercase().as_str() {
                "short" => Some((60, 300)),
                "medium" => Some((301, 1800)),
                "long" => Some((1801, 3600)),
                _ => None,
            };
            let n = named.or_else(|| {
                let n = if t.contains(':') {
                    t.split(':').try_fold(0i64, |a, p| p.parse::<i64>().ok().and_then(|p| a.checked_mul(60)?.checked_add(p)))?
                } else {
                    let (n, u) = numbered(t)?;
                    (n * if u.is_empty() { 1 } else { seconds(&u)? } as f64).round() as i64
                };
                Some((n, n))
            })?;
            Some((n.0.checked_mul(S)?.saturating_sub(S / 2), n.1.checked_mul(S)?.saturating_add(S / 2 - 1)))
        }
        // From 1 to 99, and five stars.
        Key::Of(By::Rating) => match t.to_lowercase().trim_end_matches("stars").trim_end_matches("star").trim() {
            "1" => Some((1, 12)),
            "2" => Some((13, 37)),
            "3" => Some((38, 62)),
            "4" => Some((63, 87)),
            "5" => Some((88, 99)),
            "0" | "unrated" => Some((0, 0)),
            _ => None,
        },
        _ => t.to_lowercase().trim_end_matches("px").parse().ok().map(|n| (n, n)),
    }
}
fn numbered(t: &str) -> Option<(f64, String)> {
    let n = t.chars().take_while(|c| c.is_ascii_digit() || matches!(c, '.' | ',')).count();
    let (a, b) = t.split_at(n);
    Some((a.replace(',', ".").parse().ok()?, b.trim().to_lowercase()))
}
fn amount(t: &str) -> Option<(f64, Option<u64>)> {
    let (n, u) = numbered(t)?;
    Some((n, if u.is_empty() { None } else { Some(unit(&u)?) }))
}
/// "10 MB" is what is shown as that, not only what has not a byte more.
fn about(t: &str) -> Option<(i64, i64)> {
    let (n, u) = amount(t)?;
    let u = u.filter(|u| *u > 1)? as f64;
    Some(((((n - 0.5) * u) as i64).saturating_add(1), ((n + 0.5) * u) as i64))
}
fn unit(u: &str) -> Option<u64> {
    Some(match u.to_lowercase().as_str() {
        "b" | "byte" | "bytes" => 1,
        "k" | "kb" | "kib" => 1 << 10,
        "m" | "mb" | "mib" => 1 << 20,
        "g" | "gb" | "gib" => 1 << 30,
        "t" | "tb" | "tib" => 1 << 40,
        _ => return None,
    })
}
fn seconds(u: &str) -> Option<i64> {
    Some(match u.to_lowercase().as_str() {
        "s" | "sec" | "secs" | "second" | "seconds" => 1,
        "m" | "min" | "mins" | "minute" | "minutes" => 60,
        "h" | "hr" | "hour" | "hours" => 3600,
        _ => return None,
    })
}
/// The days a word or a date stands for.
fn days(t: &str, c: Clock) -> Option<(Date, Date)> {
    let s = squeezed(t);
    if s.is_empty() {
        return None;
    }
    if let Some(w) = When::ALL.iter().find(|w| w.word() == s || squeezed(w.label()) == s) {
        return Some(w.days(c.today, c.monday));
    }
    let full = |y: i32, m: i64| (1..=12).contains(&m).then(|| Date::new(y, m as u8, 1)).map(|d| (d, d.add_months(1).add(-1)));
    if s == "tomorrow" {
        return Some((c.today.add(1), c.today.add(1)));
    }
    const MONTHS: [&str; 12] = ["january", "february", "march", "april", "may", "june", "july", "august", "september", "october", "november", "december"];
    let named = |s: &str| (1..=12u8).find(|m| MONTHS[*m as usize - 1] == s || s.len() == 3 && MONTHS[*m as usize - 1].starts_with(s) || squeezed(month(*m)) == s);
    let letters = s.trim_end_matches(|c: char| c.is_ascii_digit());
    if let Some(m) = named(letters) {
        let y = &s[letters.len()..];
        // The last one there was.
        let y = if y.is_empty() { c.today.y - (m > c.today.m) as i32 } else { year(y)? };
        return full(y, m as i64);
    }
    let p: Vec<&str> = s.split(['/', '-', '.']).filter(|p| !p.is_empty()).collect();
    let n: Vec<i64> = p.iter().map(|p| p.parse().ok()).collect::<Option<_>>()?;
    let day = |y: i32, m: i64, d: i64| full(y, m).filter(|x| (1..=x.1.d as i64).contains(&d)).map(|x| Date::new(y, x.0.m, d as u8)).map(|d| (d, d));
    match n[..] {
        [y] if p[0].len() == 4 => Some((Date::new(y as i32, 1, 1), Date::new(y as i32, 12, 31))),
        [y, m] if p[0].len() == 4 => full(y as i32, m),
        [m, y] if p[1].len() == 4 => full(y as i32, m),
        [y, m, d] if p[0].len() == 4 => day(y as i32, m, d),
        [a, b] if c.month_first => day(c.today.y, a, b),
        [a, b] => day(c.today.y, b, a),
        [a, b, _] if c.month_first => day(year(p[2])?, a, b),
        [a, b, _] => day(year(p[2])?, b, a),
        _ => None,
    }
}
fn year(y: &str) -> Option<i32> {
    let n: i32 = y.parse().ok()?;
    match y.len() {
        2 => Some(2000 + n),
        4 => Some(n),
        _ => None,
    }
}

impl Ask {
    /// What takes long comes last: reading what a file says about itself, then all of it.
    fn sorted(self) -> Ask {
        let sort = |v: Vec<Ask>| {
            let mut v: Vec<Ask> = v.into_iter().map(Ask::sorted).collect();
            v.sort_by_key(Ask::cost);
            v
        };
        match self {
            Ask::All(v) => Ask::All(sort(v)),
            Ask::Any(v) => Ask::Any(sort(v)),
            Ask::Not(a) => Ask::Not(Box::new(a.sorted())),
            a => a,
        }
    }
    fn cost(&self) -> u8 {
        match self {
            Ask::All(v) | Ask::Any(v) => v.iter().map(Ask::cost).max().unwrap_or(0),
            Ask::Not(a) => a.cost(),
            Ask::Text(Key::Content, ..) => 3,
            Ask::Text(Key::Of(_), ..) | Ask::Span(Key::Of(_) | Key::Width | Key::Height, ..) => 2,
            // Files may be read for it.
            Ask::Word(_) => 1,
            _ => 0,
        }
    }
    pub fn passes(&self, s: &Subject) -> bool {
        let e = s.e;
        let has = |w: &str| (s.text)().is_some_and(|t| t.contains(w));
        match self {
            Ask::All(v) => v.iter().all(|a| a.passes(s)),
            Ask::Any(v) => v.iter().any(|a| a.passes(s)),
            Ask::Not(a) => !a.passes(s),
            Ask::Kin(k) => sieve::of(e) == Some(*k),
            Ask::Word(w) => holds(&e.name, How::Has, w) || s.contents && !e.folder && has(&w.to_lowercase()),
            Ask::Text(k, how, t) => match k {
                Key::Name => holds(&e.name, *how, t),
                Key::Ext => !e.folder && holds(&e.ext(), *how, t),
                Key::Type => holds(&e.kind, *how, t) || !e.folder && e.ext() == t.trim_start_matches('.'),
                Key::Folder => files::parent(&e.path).is_some_and(|p| holds(files::last(&p), *how, t)),
                Key::Path => holds(&e.path, *how, t),
                Key::Content => !e.folder && has(t),
                Key::Of(by) => (s.fact)(*by).is_some_and(|f| holds(&f.0, *how, t) || *how == How::Is && f.0.split(';').any(|p| holds(p.trim(), *how, t))),
                _ => false,
            },
            Ask::Span(k, lo, hi) => {
                let n = match k {
                    Key::Size => (!e.folder).then_some(e.size as i64),
                    Key::Date => Some(Date::of(e.modified).days()),
                    Key::Created => Some(Date::of(e.created).days()),
                    Key::Accessed => Some(Date::of(e.accessed).days()),
                    Key::Width | Key::Height => (s.fact)(By::Dimensions).and_then(|f| f.0.split('\u{d7}').nth((*k == Key::Height) as usize)?.trim().parse().ok()),
                    Key::Of(By::Taken) => (s.fact)(By::Taken).map(|f| Date::of(f.1).days()),
                    Key::Of(By::Rating) => (!e.folder).then(|| (s.fact)(By::Rating).map_or(0, |f| f.1)),
                    Key::Of(by) => (s.fact)(*by).map(|f| f.1),
                    _ => None,
                };
                n.is_some_and(|n| (*lo..=*hi).contains(&n))
            }
        }
    }
    /// The filters of the buttons, as if they had been typed.
    pub fn of(s: &Sieve, clock: Clock) -> Vec<Ask> {
        let mut v: Vec<Ask> = s.kin.map(Ask::Kin).into_iter().collect();
        v.extend(s.when.map(|w| w.days(clock.today, clock.monday)).map(|d| Ask::Span(Key::Date, d.0.days(), d.1.days())));
        v.extend(s.big.map(|b| b.bytes()).map(|b| Ask::Span(Key::Size, b.0, b.1)));
        v
    }
}
fn holds(name: &str, how: How, t: &str) -> bool {
    let (n, t) = (name.to_lowercase(), t.to_lowercase());
    if t.contains(['*', '?']) {
        return files::matches(&n, &t);
    }
    match how {
        How::Has => n.contains(&t),
        // With or without its ending.
        How::Is => n == t || n.rsplit_once('.').is_some_and(|(a, _)| a == t),
        How::Starts => n.starts_with(&t),
        How::Ends => n.ends_with(&t),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    const CLOCK: Clock = Clock { today: Date { y: 2026, m: 12, d: 28 }, monday: true, month_first: true };
    fn entry(name: &str, size: u64, d: Date) -> Entry {
        Entry { name: name.into(), path: format!(r"C:\Trips\Rome\{name}"), size, modified: d.at(700), ..Default::default() }
    }
    fn hits(q: &str, e: &Entry) -> bool {
        let fact = |by| match by {
            By::Dimensions => Some(("1920 \u{d7} 1080".to_string(), 1920 * 1080)),
            By::Artist => Some(("Ann Lee; Bob".to_string(), 0)),
            By::Length => Some(("3:20".to_string(), 200 * 10_000_000)),
            By::Rating => Some(("4 Stars".to_string(), 75)),
            _ => None,
        };
        let text = || Some("the purple elephant sleeps".into());
        parse(q, CLOCK).unwrap_or_else(|| panic!("{q}: plain")).passes(&Subject { e, contents: false, fact: &fact, text: &text })
    }
    #[test]
    fn plain_words_stay_plain() {
        for q in ["", "holiday photo", "Photo (1)", "*.pdf", "a - b", "c:\\temp", "Tom and Jerry", "foo:bar", "at 10:30"] {
            assert_eq!(parse(q, CLOCK), None, "{q}");
        }
    }
    #[test]
    fn what_windows_understands() {
        let e = entry("Beach old.JPG", 12 << 20, Date::new(2026, 12, 23));
        let yes = [
            "size:>10MB",
            "size:> 10 MB",
            "size>10MB",
            "size:12MB",
            "size:10MB..20MB",
            "size:..1GB",
            "size:medium",
            "size:<=12mb",
            "kind:picture",
            "kind:=pic",
            "ext:.jpg",
            "ext:(png OR jpg)",
            "type:jpg",
            "date:last week",
            "date:lastweek",
            "datemodified:\"this month\"",
            "date:12/23/2026",
            "date:12/20/2026..12/24/2026",
            "date:2026-12",
            "date:december",
            "date:Dec 2026",
            "date:<today",
            "date:>2025",
            "modified:2026",
            "beach AND kind:picture",
            "cat OR beach",
            "beach -cat",
            "beach NOT cat",
            "NOT (cat OR dog)",
            "\"beach old\"",
            "name:~<beach",
            "name:=\"beach old\"",
            "name:b*.jpg",
            "folder:rome",
            "path:trips",
            "width:1920",
            "height:>1000",
            "content:elephant",
            "content:\"purple elephant\"",
            "artist:=bob",
            "artist:lee",
            "length:3:20",
            "length:>3min",
            "length:<1 hour",
            "rating:4 stars",
            "rating:>3",
            "System.Size:>1KB",
            "size:",
            "size:<>1KB",
            "kind:(video OR picture) size:>1mb",
        ];
        for q in yes {
            assert!(hits(q, &e), "{q}: {:?}", parse(q, CLOCK));
        }
        let no = [
            "size:>12MB",
            "size:<1GB size:>20MB",
            "size:tiny",
            "size:what",
            "kind:music",
            "kind:folder",
            "ext:png",
            "date:today",
            "date:this week",
            "date:november",
            "date:>12/23/2026",
            "date:2025",
            "beach -old",
            "beach AND cat",
            "\"old beach\"",
            "name:~>beach",
            "NOT kind:picture",
            "width:<1920",
            "content:giraffe",
            "artist:=ann",
            "length:>4min",
            "rating:5",
            "title:x",
            "datetaken:2026",
            "cat OR kind:video",
        ];
        for q in no {
            assert!(!hits(q, &e), "{q}: {:?}", parse(q, CLOCK));
        }
    }
    #[test]
    fn halves_and_nonsense_do_no_harm() {
        let e = entry("a.txt", 1, Date::new(2026, 1, 1));
        for q in [
            "(",
            ")",
            "\"",
            "a OR",
            "OR",
            "NOT",
            "-",
            "--",
            "size:>",
            "size:..",
            "size:(",
            "size:(>1",
            "a (b OR",
            "date:99/99/9999",
            "date:..",
            "size:99999999999999999999TB",
            "length:9999999999999999",
            "((((a OR",
            ") a OR b",
            "size:1..",
            "#:1",
            "\u{1F600}:x size:\u{1F600}",
        ] {
            if let Some(a) = parse(q, CLOCK) {
                let _ = a.passes(&Subject { e: &e, contents: true, fact: &|_| None, text: &|| None });
            }
        }
    }
    #[test]
    fn day_first() {
        let c = Clock { month_first: false, ..CLOCK };
        assert_eq!(days("23.12.2026", c), days("2026-12-23", c));
        assert_eq!(days("1/2", c).unwrap().0, Date::new(2026, 2, 1));
        assert_eq!(days("1/2", CLOCK).unwrap().0, Date::new(2026, 1, 2));
    }
}
