//! What other programs have put into the menu of Windows, as pages of a menu of ours. A process of its own collects it,
//! because their code runs there. This is how it writes it down.

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Page {
    /// Empty for the first one.
    pub title: String,
    /// The page it was opened from.
    pub parent: u16,
    /// `None` is a line.
    pub rows: Vec<Option<Row>>,
}
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Row {
    pub name: String,
    /// What to say when it is chosen.
    pub id: u32,
    /// Or where it leads.
    pub page: Option<u16>,
    pub checked: bool,
    /// Width, height and premultiplied BGRA.
    pub icon: Option<(u32, u32, Vec<u8>)>,
}

/// `&Open with…\tCtrl+O` without the marks for the keyboard.
pub fn name(raw: &str) -> String {
    let raw = raw.split('\t').next().unwrap_or("");
    let mut out = String::new();
    let mut it = raw.chars().peekable();
    while let Some(c) = it.next() {
        if c != '&' {
            out.push(c);
        } else if it.peek() == Some(&'&') {
            out.push('&');
            it.next();
        }
    }
    // In some languages the letter stands behind, in brackets.
    if let Some((front, _)) = raw.rsplit_once("(&").filter(|r| r.1.trim_end_matches(['.', '…']).chars().count() == 2) {
        return front.trim().into();
    }
    out.trim().into()
}
/// No lines at the ends, nor two in a row.
pub fn tidy(rows: &mut Vec<Option<Row>>) {
    rows.dedup_by(|a, b| a.is_none() && b.is_none());
    if rows.first().is_some_and(|r| r.is_none()) {
        rows.remove(0);
    }
    if rows.last().is_some_and(|r| r.is_none()) {
        rows.pop();
    }
}

const START: &str = "clearpane-extras";
const END: &str = "end";
pub fn is_end(line: &str) -> bool {
    line.trim_end() == END
}
pub fn write(pages: &[Page]) -> String {
    use std::fmt::Write;
    let flat = |s: &str| s.replace(['\t', '\r', '\n'], " ");
    let mut o = format!("{START}\n");
    for p in pages {
        let _ = writeln!(o, "P\t{}\t{}", p.parent, flat(&p.title));
        for r in &p.rows {
            let Some(r) = r else {
                o.push_str("L\n");
                continue;
            };
            let to = r.page.map_or("-".into(), |p| p.to_string());
            let _ = write!(o, "R\t{}\t{to}\t{}\t{}\t", r.id, r.checked as u8, flat(&r.name));
            if let Some((w, h, b)) = &r.icon {
                let _ = write!(o, "{w}\t{h}\t");
                b.iter().for_each(|x| {
                    let _ = write!(o, "{x:02x}");
                });
            }
            o.push('\n');
        }
    }
    o + END + "\n"
}
pub fn read(text: &str) -> Option<Vec<Page>> {
    let mut pages: Vec<Page> = vec![];
    let mut lines = text.lines().skip_while(|l| *l != START).skip(1);
    loop {
        let l = lines.next()?;
        if is_end(l) {
            // A page that is not there leads nowhere.
            let n = pages.len();
            let good = pages.iter().all(|p| (p.parent as usize) < n && p.rows.iter().flatten().all(|r| r.page.is_none_or(|p| (p as usize) < n)));
            return (good && n > 0).then_some(pages);
        }
        let f: Vec<&str> = l.split('\t').collect();
        match f[0] {
            "P" if f.len() == 3 => pages.push(Page { parent: f[1].parse().ok()?, title: f[2].into(), rows: vec![] }),
            "L" => pages.last_mut()?.rows.push(None),
            "R" if f.len() >= 5 => {
                let icon = || {
                    let (w, h, b): (u32, u32, _) = (f.get(5)?.parse().ok()?, f.get(6)?.parse().ok()?, f.get(7)?);
                    let b: Vec<u8> = b.as_bytes().chunks(2).map(|c| u8::from_str_radix(std::str::from_utf8(c).ok()?, 16).ok()).collect::<Option<_>>()?;
                    (w > 0 && h > 0 && w <= 256 && h <= 256 && b.len() == (w * h * 4) as usize).then_some((w, h, b))
                };
                let row = Row { id: f[1].parse().ok()?, page: f[2].parse().ok(), checked: f[3] == "1", name: f[4].into(), icon: icon() };
                pages.last_mut()?.rows.push(Some(row));
            }
            _ => return None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_lose_their_marks() {
        assert_eq!(name("Open &with…"), "Open with…");
        assert_eq!(name("&Undo Rename\tCtrl+Z"), "Undo Rename");
        assert_eq!(name("Black && white"), "Black & white");
        assert_eq!(name("送る(&N)"), "送る");
        assert_eq!(name("Add to (&&) list"), "Add to (&) list");
    }
    #[test]
    fn it_comes_out_the_way_it_went_in() {
        let row = |name: &str, id, page| Some(Row { name: name.into(), id, page, ..Default::default() });
        let mut first = vec![None, row("7-Zip", 0, Some(1)), None, None, row("Scan", 4, None), None];
        tidy(&mut first);
        assert_eq!(first.len(), 3);
        first[2].as_mut().unwrap().icon = Some((1, 2, vec![0, 1, 2, 255, 9, 8, 7, 6]));
        first[2].as_mut().unwrap().checked = true;
        let pages = vec![Page { rows: first, ..Default::default() }, Page { title: "7-Zip".into(), parent: 0, rows: vec![row("Extract", 9, None)] }];
        assert_eq!(read(&format!("something else\n{}", write(&pages))), Some(pages));
    }
    #[test]
    fn nonsense_is_nothing() {
        assert_eq!(read(""), None);
        assert_eq!(read("clearpane-extras\nP\t0\t\nR\t1\t7\t0\tNowhere\t\nend\n"), None);
        assert_eq!(read("clearpane-extras\nP\t0\t\nR\t1\t-\t0\tCut off"), None);
    }
}
