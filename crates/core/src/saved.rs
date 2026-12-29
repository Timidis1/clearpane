//! Searches that were kept, in the files Windows has for that (`.search-ms`), so that its own file manager opens them, too.
use crate::ask::{self, Ask, How, Key};
use crate::date::Date;
use crate::files::By;
use crate::sieve::{Reach, Sieve};
use serde::{Deserialize, Serialize};

/// What was looked for, and where.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Saved {
    pub query: String,
    pub sieve: Sieve,
    /// As in the path field: a folder, or a name such as the one of the gallery.
    pub place: String,
}
const OURS: &str = "<!-- clearpane ";
const PC: &str = crate::files::PC;

/// `asks`: the same once more for Windows, which knows nothing of our filters. `dirs`: the folders it goes through.
/// `utc`: from local seconds.
pub fn write(s: &Saved, asks: &[Ask], dirs: &[String], utc: &dyn Fn(i64) -> i64) -> String {
    // Two dashes would end the remark.
    let ours = serde_json::to_string(s).unwrap_or_default().replace('-', "\\u002d");
    let conditions = conditions(&Ask::All(asks.to_vec()), utc).map(|c| format!("<conditions>{c}</conditions>")).unwrap_or_default();
    let flat = if s.sieve.reach == Reach::Here { r#" nonRecursive="true""# } else { "" };
    let scope: String = dirs.iter().map(|d| format!("<include path=\"{}\"{flat}/>", safe(d))).collect();
    format!(
        "<?xml version=\"1.0\"?>\r\n{OURS}{ours} -->\r\n<persistedQuery version=\"1.0\"><query>{conditions}<kindList><kind name=\"item\"/></kindList><scope>{scope}</scope></query></persistedQuery>\r\n"
    )
}
/// Nothing if there is something in it that only Windows understands. `local`: from UTC seconds.
pub fn read(xml: &str, local: &dyn Fn(i64) -> i64) -> Option<Saved> {
    if let Some(i) = xml.find(OURS) {
        let rest = &xml[i + OURS.len()..];
        if let Ok(s) = serde_json::from_str(&rest[..rest.find("-->")?]) {
            return Some(s);
        }
    }
    let mut s = Saved { place: PC.into(), ..Default::default() };
    s.sieve.reach = Reach::Everywhere;
    let (mut asks, mut open): (Vec<Ask>, Vec<(String, Vec<Ask>)>) = (vec![], vec![]);
    let mut scopes = 0;
    for t in tags(xml) {
        let up = |asks: &mut Vec<Ask>, open: &mut Vec<(String, Vec<Ask>)>, a: Ask| open.last_mut().map_or(asks, |o| &mut o.1).push(a);
        match (t.name.as_str(), t.end) {
            ("condition", false) => {
                let kind = t.get("type").unwrap_or_default();
                if kind == "leafCondition" {
                    let a = leaf(&t, local)?;
                    up(&mut asks, &mut open, a);
                    if !t.closed {
                        open.push((String::new(), vec![]));
                    }
                } else if !t.closed {
                    open.push((kind, vec![]));
                }
            }
            ("condition", true) => {
                let (kind, mut v) = open.pop()?;
                match kind.as_str() {
                    "" => {}
                    "andCondition" => up(&mut asks, &mut open, Ask::All(v)),
                    "orCondition" => up(&mut asks, &mut open, Ask::Any(v)),
                    "notCondition" if v.len() == 1 => up(&mut asks, &mut open, Ask::Not(Box::new(v.remove(0)))),
                    _ => return None,
                }
            }
            ("kind", false) => match t.get("name")?.to_lowercase().as_str() {
                "item" => {}
                k => asks.push(Ask::Kin(ask::kin(k)?)),
            },
            ("include", false) => {
                scopes += 1;
                match t.get("path") {
                    Some(p) if p.contains(r":\") || p.starts_with(r"\\") => {
                        s.place = p;
                        s.sieve.reach = if t.get("nonRecursive").is_some_and(|n| n.eq_ignore_ascii_case("true")) { Reach::Here } else { Reach::Below };
                    }
                    Some(p) if !p.eq_ignore_ascii_case(PC) => return None,
                    _ => {}
                }
            }
            ("exclude", false) | ("subQuery", false) => return None,
            _ => {}
        }
    }
    if asks.is_empty() || scopes > 1 || !open.is_empty() {
        return None;
    }
    s.query = asks.iter().map(|a| words(a, true)).collect::<Vec<_>>().join(" ");
    Some(s)
}

// ---- What Windows calls it all

const NAMES: &[(Key, &str, &str)] = &[
    (Key::Name, "System.ItemNameDisplay", "string"),
    (Key::Ext, "System.FileExtension", "string"),
    (Key::Kind, "System.Kind", "string"),
    (Key::Type, "System.ItemTypeText", "string"),
    (Key::Size, "System.Size", "uint64"),
    (Key::Date, "System.DateModified", "datetime"),
    (Key::Created, "System.DateCreated", "datetime"),
    (Key::Accessed, "System.DateAccessed", "datetime"),
    (Key::Folder, "System.ItemFolderNameDisplay", "string"),
    (Key::Path, "System.ItemPathDisplay", "string"),
    (Key::Content, "System.Search.Contents", "string"),
    (Key::Width, "System.Image.HorizontalSize", "uint32"),
    (Key::Height, "System.Image.VerticalSize", "uint32"),
    (Key::Of(By::Taken), "System.Photo.DateTaken", "datetime"),
    (Key::Of(By::Dimensions), "System.Image.Dimensions", "string"),
    (Key::Of(By::Length), "System.Media.Duration", "uint64"),
    (Key::Of(By::Title), "System.Title", "string"),
    (Key::Of(By::Artist), "System.Music.Artist", "string"),
    (Key::Of(By::Album), "System.Music.AlbumTitle", "string"),
    (Key::Of(By::Track), "System.Music.TrackNumber", "uint32"),
    (Key::Of(By::Author), "System.Author", "string"),
    (Key::Of(By::Tags), "System.Keywords", "string"),
    (Key::Of(By::Rating), "System.Rating", "uint32"),
    (Key::Of(By::Version), "System.FileVersion", "string"),
    (Key::Of(By::Company), "System.Company", "string"),
];
const ANY: &str = "System.Generic.String";

fn condition(property: &str, kind: &str, operator: &str, value: &str) -> String {
    let of = match kind {
        "string" => "String",
        "datetime" => "DateTime",
        _ => "Integer",
    };
    format!(r#"<condition type="leafCondition" property="{property}" propertyType="{kind}" operator="{operator}" value="{}" valuetype="System.StructuredQueryType.{of}"/>"#, safe(value))
}
fn conditions(a: &Ask, utc: &dyn Fn(i64) -> i64) -> Option<String> {
    let name = |k: &Key| NAMES.iter().find(|n| n.0 == *k).map(|n| (n.1, n.2));
    let many = |v: &[Ask], kind: &str| {
        let mut all: Vec<String> = v.iter().filter_map(|a| conditions(a, utc)).collect();
        match all.len() {
            0 | 1 => all.pop(),
            _ => Some(format!(r#"<condition type="{kind}">{}</condition>"#, all.concat())),
        }
    };
    match a {
        Ask::All(v) => many(v, "andCondition"),
        Ask::Any(v) => many(v, "orCondition"),
        Ask::Not(a) => Some(format!(r#"<condition type="notCondition">{}</condition>"#, conditions(a, utc)?)),
        Ask::Word(w) => Some(condition(ANY, "string", "wordmatch", w)),
        Ask::Kin(k) => Some(condition("System.Kind", "string", "eq", ask::kin_word(*k))),
        Ask::Text(k, how, t) => {
            let (n, kind) = name(k)?;
            let t = if *k == Key::Ext { format!(".{t}") } else { t.clone() };
            let op = match how {
                _ if t.contains(['*', '?']) => "matches",
                How::Has => "contains",
                How::Is => "eq",
                How::Starts => "starts with",
                How::Ends => "ends with",
            };
            Some(condition(n, kind, op, &t))
        }
        Ask::Span(k, lo, hi) => {
            let (n, kind) = name(k)?;
            let dated = kind == "datetime";
            let value = |x: i64| if dated { iso(utc(x * crate::date::DAY)) } else { x.to_string() };
            let mut all = vec![];
            if lo == hi && !dated {
                all.push(condition(n, kind, "eq", &value(*lo)));
            } else {
                if *lo != i64::MIN {
                    all.push(condition(n, kind, "gte", &value(*lo)));
                }
                if *hi != i64::MAX {
                    // Up to the end of that day.
                    all.push(if dated { condition(n, kind, "lt", &value(hi + 1)) } else { condition(n, kind, "lte", &value(*hi)) });
                }
            }
            match all.len() {
                0 | 1 => all.pop(),
                _ => Some(format!(r#"<condition type="andCondition">{}</condition>"#, all.concat())),
            }
        }
    }
}
fn iso(secs: i64) -> String {
    let t = secs.rem_euclid(crate::date::DAY);
    format!("{}T{:02}:{:02}:{:02}Z", Date::of(secs).key(), t / 3600, t / 60 % 60, t % 60)
}
fn moment(s: &str) -> Option<i64> {
    let d = Date::parse(s.get(..10)?)?;
    let mut t = s.get(11..19)?.split(':').map(|n| n.parse::<i64>().ok());
    Some(d.at(0) + t.next()?? * 3600 + t.next()?? * 60 + t.next()??)
}
fn leaf(t: &Tag, local: &dyn Fn(i64) -> i64) -> Option<Ask> {
    let (p, op, v) = (t.get("property")?, t.get("operator")?.to_lowercase(), t.get("value")?);
    let not = |a: Ask| Ask::Not(Box::new(a));
    if p.eq_ignore_ascii_case(ANY) {
        return Some(Ask::Word(v));
    }
    let (key, _, kind) = NAMES.iter().find(|n| n.1.eq_ignore_ascii_case(&p))?;
    if *key == Key::Kind {
        let a = Ask::Kin(ask::kin(v.rsplit('#').next()?)?);
        return Some(if op == "neq" { not(a) } else { a });
    }
    if *kind == "string" {
        let v = if *key == Key::Ext { v.trim_start_matches('.').to_string() } else { v };
        let how = match op.as_str() {
            "eq" | "neq" | "matches" => How::Is,
            "contains" | "does not contain" | "wordmatch" | "word eq" => How::Has,
            "starts with" => How::Starts,
            "ends with" => How::Ends,
            _ => return None,
        };
        let a = Ask::Text(*key, how, v.to_lowercase());
        return Some(if matches!(op.as_str(), "neq" | "does not contain") { not(a) } else { a });
    }
    // Days are counted whole, so it matters whether it is the beginning of one.
    let (n, whole) = if *kind == "datetime" {
        let at = local(moment(&v)?);
        (Date::of(at).days(), at % crate::date::DAY == 0)
    } else {
        (v.parse().ok()?, true)
    };
    Some(match op.as_str() {
        "eq" => Ask::Span(*key, n, n),
        "neq" => not(Ask::Span(*key, n, n)),
        "gt" if *kind == "datetime" => Ask::Span(*key, n, i64::MAX),
        "gt" => Ask::Span(*key, n + 1, i64::MAX),
        "gte" => Ask::Span(*key, n, i64::MAX),
        "lt" => Ask::Span(*key, i64::MIN, n - whole as i64),
        "lte" => Ask::Span(*key, i64::MIN, n),
        _ => return None,
    })
}
/// As one would type it.
fn words(a: &Ask, outer: bool) -> String {
    let quoted = |t: &str| if t.chars().all(|c| c.is_alphanumeric() || matches!(c, '*' | '?' | '.' | '_')) { t.to_string() } else { format!("\"{}\"", t.replace('"', "")) };
    let key = |k: &Key| match k {
        Key::Of(By::Taken) => "datetaken",
        k => ask::word_of(*k),
    };
    let join = |v: &[Ask], by: &str| {
        let s = v.iter().map(|a| words(a, v.len() == 1)).collect::<Vec<_>>().join(by);
        if outer && by == " " || v.len() == 1 {
            s
        } else {
            format!("({s})")
        }
    };
    match a {
        Ask::All(v) => join(v, " "),
        Ask::Any(v) => join(v, " OR "),
        Ask::Not(a) => format!("NOT {}", words(a, false)),
        Ask::Word(w) => quoted(w),
        Ask::Kin(k) => format!("kind:{}", ask::kin_word(*k)),
        Ask::Text(k, how, t) => {
            let op = match how {
                How::Has => "",
                How::Is => "=",
                How::Starts => "~<",
                How::Ends => "~>",
            };
            format!("{}:{op}{}", key(k), quoted(t))
        }
        Ask::Span(k, lo, hi) => {
            let value = |n: i64| match k {
                Key::Date | Key::Created | Key::Accessed | Key::Of(By::Taken) => Date::from_days(n).key(),
                Key::Of(By::Length) => format!("{}s", (n + 5_000_000) / 10_000_000),
                Key::Of(By::Rating) => match n {
                    ..1 => 0,
                    1..13 => 1,
                    13..38 => 2,
                    38..63 => 3,
                    63..88 => 4,
                    _ => 5,
                }
                .to_string(),
                _ => n.to_string(),
            };
            match (*lo, *hi) {
                (i64::MIN, i64::MAX) => String::new(),
                (lo, i64::MAX) => format!("{}:>={}", key(k), value(lo)),
                (i64::MIN, hi) => format!("{}:<={}", key(k), value(hi)),
                (lo, hi) if lo == hi => format!("{}:={}", key(k), value(lo)),
                (lo, hi) => format!("{}:{}..{}", key(k), value(lo), value(hi)),
            }
        }
    }
}

// ---- As much of XML as there is in such a file

struct Tag {
    name: String,
    /// `</name>`, and `<name/>`.
    end: bool,
    closed: bool,
    with: Vec<(String, String)>,
}
impl Tag {
    fn get(&self, name: &str) -> Option<String> {
        self.with.iter().find(|w| w.0.eq_ignore_ascii_case(name)).map(|w| w.1.clone())
    }
}
fn tags(xml: &str) -> Vec<Tag> {
    let (mut v, mut rest) = (vec![], xml);
    while let Some(i) = rest.find('<') {
        rest = &rest[i + 1..];
        if rest.starts_with("!--") {
            rest = rest.find("-->").map_or("", |n| &rest[n + 3..]);
            continue;
        }
        let end = rest.starts_with('/');
        rest = rest.trim_start_matches('/');
        let n = rest.find(|c: char| c.is_whitespace() || c == '>' || c == '/').unwrap_or(rest.len());
        let mut t = Tag { name: rest[..n].into(), end, closed: false, with: vec![] };
        rest = rest[n..].trim_start();
        while let Some(c) = rest.chars().next().filter(|c| *c != '>') {
            if c == '/' || c == '?' {
                t.closed = true;
                rest = rest[1..].trim_start();
                continue;
            }
            let Some(eq) = rest.find('=').filter(|e| rest.find('>').is_none_or(|g| *e < g)) else { break };
            let name = rest[..eq].trim().to_string();
            rest = rest[eq + 1..].trim_start();
            let Some(q) = rest.chars().next().filter(|q| matches!(q, '"' | '\'')) else { break };
            let Some(n) = rest[1..].find(q) else { return v };
            t.with.push((name, plain(&rest[1..=n])));
            rest = rest[n + 2..].trim_start();
        }
        v.push(t);
    }
    v
}
fn safe(s: &str) -> String {
    s.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;").replace('"', "&quot;")
}
fn plain(s: &str) -> String {
    s.replace("&lt;", "<").replace("&gt;", ">").replace("&quot;", "\"").replace("&apos;", "'").replace("&#39;", "'").replace("&amp;", "&")
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ask::Clock;
    use crate::sieve::{Kin, When};
    const CLOCK: Clock = Clock { today: Date { y: 2026, m: 12, d: 28 }, monday: true, month_first: true };
    // Two hours ahead of UTC.
    const AHEAD: i64 = 7200;
    fn foreign(q: &str) -> Option<Saved> {
        let a = ask::parse(q, CLOCK).unwrap();
        let xml = write(&Saved::default(), &[a], &[r"C:\A & B".into()], &|t| t - AHEAD);
        // As if Windows had written it.
        let i = xml.find("<!--").unwrap();
        read(&format!("{}{}", &xml[..i], &xml[xml.find("-->").unwrap() + 3..]), &|t| t + AHEAD)
    }
    #[test]
    fn ours_come_back_as_they_were() {
        let sieve = Sieve { kin: Some(Kin::Picture), when: Some(When::Between(CLOCK.today, CLOCK.today)), reach: Reach::Here, contents: true, ..Default::default() };
        let s = Saved { query: "a -- \"b\" --> <c> size:>1MB".into(), sieve, place: r"C:\x-y".into() };
        let xml = write(&s, &Ask::of(&sieve, CLOCK), std::slice::from_ref(&s.place), &|t| t);
        assert_eq!(xml.matches("--").count(), 2, "{xml}");
        assert_eq!(read(&xml, &|t| t), Some(s));
    }
    #[test]
    fn those_of_windows_say_the_same() {
        for q in [
            "size:>10MB",
            "kind:picture beach",
            "cat OR kind:video",
            "NOT (cat OR ext:png)",
            "name:~<be \"two words\"",
            "date:12/20/2026..12/24/2026",
            "date:>12/1/2026",
            "date:<=today",
            "modified:yesterday",
            "width:1920",
            "artist:=\"ann lee\"",
            "name:b*.jpg",
            "content:x",
            "length:>3min",
            "rating:>=3",
            "(a OR b) c",
        ] {
            let s = foreign(q).unwrap_or_else(|| panic!("{q}"));
            let same = |q: &str| conditions(&ask::parse(q, CLOCK).unwrap_or_else(|| panic!("{q}")), &|t| t);
            assert_eq!(same(&s.query), same(q), "{q}: {}", s.query);
            assert_eq!((s.place.as_str(), s.sieve.reach), (r"C:\A & B", Reach::Below));
        }
    }
    #[test]
    fn what_is_not_understood_is_left_to_windows() {
        let read = |x: &str| read(x, &|t| t);
        for x in [
            "",
            "<",
            "<condition",
            "<a b=",
            "<condition type=\"leafCondition\"/>",
            "</condition>",
            r#"<persistedQuery><query><kindList><kind name="item"/></kindList><scope knownScopeID="{x}" /></query></persistedQuery>"#,
            r#"<conditions><condition type="leafCondition" property="System.DateModified" operator="imp" value="R00UUUUUUUUZZXD-30NU"/></conditions>"#,
            r#"<condition type="leafCondition" property="System.Generic.String" operator="wordmatch" value="a"/><scope><include path="C:\a"/><include path="C:\b"/></scope>"#,
        ] {
            assert_eq!(read(x), None, "{x}");
        }
        let all = read(r#"<condition type="leafCondition" property="System.Generic.String" operator="wordmatch" value="a"><attributes/></condition><kind name="music"/>"#).unwrap();
        assert_eq!((all.query.as_str(), all.place.as_str(), all.sieve.reach), ("a kind:music", PC, Reach::Everywhere));
    }
}
