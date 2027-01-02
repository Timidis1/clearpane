//! Where a program asks for a file: what its words mean.
use serde::{Deserialize, Serialize};

/// How many names and folders are remembered.
pub const MANY: usize = 12;
/// What is the same the next time a program asks.
#[derive(Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct Kept {
    pub width: f32,
    pub height: f32,
    /// Only the name, without the list.
    pub folded: bool,
    pub pane: bool,
    pub preview: bool,
    pub names: Vec<String>,
    pub places: Vec<String>,
    /// That of the wallpaper, so that nobody waits for it.
    pub colour: Option<u32>,
}
impl Default for Kept {
    fn default() -> Self {
        Kept { width: 940.0, height: 640.0, folded: false, pane: false, preview: false, names: vec![], places: vec![], colour: None }
    }
}

/// What the kind of file lets through. It stands behind the name, as in `Pictures (*.png;*.jpg)`. Nothing means everything.
pub fn patterns(label: &str) -> Vec<String> {
    let inside = label.rfind('(').map(|a| label[a + 1..].trim_end().trim_end_matches(')')).unwrap_or(label);
    let all: Vec<String> = inside.split([';', ',']).map(|p| p.trim().to_lowercase()).filter(|p| p.contains(['*', '?'])).collect();
    if all.iter().any(|p| p == "*" || p == "*.*") {
        vec![]
    } else {
        all
    }
}
/// `*` stands for anything and `?` for one letter, whether large or small.
pub fn fits(pattern: &str, name: &str) -> bool {
    let (p, n): (Vec<char>, Vec<char>) = (pattern.to_lowercase().chars().collect(), name.to_lowercase().chars().collect());
    let (mut i, mut j, mut back) = (0, 0, None);
    while j < n.len() {
        match p.get(i) {
            Some('*') => {
                back = Some((i, j));
                i += 1;
            }
            Some(c) if *c == '?' || *c == n[j] => (i, j) = (i + 1, j + 1),
            _ => {
                let Some((star, from)) = back else { return false };
                back = Some((star, from + 1));
                (i, j) = (star + 1, from + 1);
            }
        }
    }
    p[i..].iter().all(|c| *c == '*')
}
/// The ending a file of this kind gets, if there is only one way to read it.
pub fn ending(patterns: &[String]) -> Option<&str> {
    patterns.first()?.strip_prefix("*.").filter(|e| !e.contains(['*', '?']))
}
/// What was typed: one name, or several with quotation marks around each.
pub fn names(text: &str) -> Vec<String> {
    let t = text.trim();
    let all = if t.starts_with('"') { t.split('"').collect() } else { vec![t] };
    all.into_iter().map(str::trim).filter(|s| !s.is_empty()).map(String::from).collect()
}
/// The other way round.
pub fn text(names: &[String]) -> String {
    match names {
        [one] => one.clone(),
        all => all.iter().map(|n| format!("\"{n}\"")).collect::<Vec<_>>().join(" "),
    }
}
/// The bar of Windows says `Address: C:\Folder`, with a word of its own in every language.
pub fn address(said: &str) -> &str {
    let at = said.find([':', '\u{FF1A}']).filter(|at| {
        // That of a drive belongs to the path.
        *at > 1
    });
    at.map_or(said, |a| said[a..].trim_start_matches([':', '\u{FF1A}'])).trim()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn kinds_let_through_what_they_name() {
        assert_eq!(patterns("Pictures (*.png;*.JPG)"), ["*.png", "*.jpg"]);
        assert_eq!(patterns("Compressed (zipped) Folder (*.zip)"), ["*.zip"]);
        assert_eq!(patterns("All files (*.*)"), [""; 0]);
        assert_eq!(patterns("Everything"), [""; 0]);
        assert_eq!(ending(&patterns("Text (*.txt)")), Some("txt"));
        assert_eq!(ending(&patterns("All (*.*)")), None);
        for (p, n, yes) in
            [("*.png", "A.PNG", true), ("*.png", "a.png.txt", false), ("*.tar.*", "x.tar.gz", true), ("a?c*", "abcd", true), ("a?c", "ac", false), ("*", "", true), ("*a*b", "xaxb", true)]
        {
            assert_eq!(fits(p, n), yes, "{p} {n}");
        }
    }
    #[test]
    fn several_names_go_there_and_back() {
        assert_eq!(names(" a b.txt "), ["a b.txt"]);
        assert_eq!(names(r#""a.txt" "b c.txt""#), ["a.txt", "b c.txt"]);
        assert_eq!(text(&names(r#""a.txt" "b c.txt""#)), r#""a.txt" "b c.txt""#);
        assert_eq!(text(&names("a.txt")), "a.txt");
        assert!(names("  ").is_empty());
    }
    #[test]
    fn the_address_is_found_in_every_language() {
        assert_eq!(address(r"Address: C:\Windows\Web"), r"C:\Windows\Web");
        assert_eq!(address("Adresse : Downloads"), "Downloads");
        assert_eq!(address("\u{30A2}\u{30C9}\u{30EC}\u{30B9}\u{FF1A} D:\\"), "D:\\");
        assert_eq!(address(r"C:\Windows"), r"C:\Windows");
        assert_eq!(address(r"Address: \\server\share"), r"\\server\share");
    }
}
