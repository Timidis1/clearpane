//! What a `.theme` file of Windows says, as far as it can be shown before it is chosen.

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Theme {
    /// As it is written there; `@file,-number` stands for a text of Windows.
    pub name: String,
    pub wallpaper: String,
    /// `0xrrggbb`; `None` when it is taken from the picture.
    pub colour: Option<u32>,
    pub dark: bool,
}

/// From the bytes of the file: Windows writes some in UTF-16 and others in the code page of the computer.
pub fn text(b: &[u8]) -> String {
    let wide = |b: &[u8], f: fn([u8; 2]) -> u16| String::from_utf16_lossy(&b.as_chunks::<2>().0.iter().map(|c| f(*c)).collect::<Vec<_>>());
    match b {
        [0xFF, 0xFE, rest @ ..] => wide(rest, u16::from_le_bytes),
        [0xFE, 0xFF, rest @ ..] => wide(rest, u16::from_be_bytes),
        [0xEF, 0xBB, 0xBF, rest @ ..] => String::from_utf8_lossy(rest).into_owned(),
        b => String::from_utf8(b.to_vec()).unwrap_or_else(|_| b.iter().map(|c| *c as char).collect()),
    }
}
/// `0Xaarrggbb`; the first two digits are how strong it is.
fn colour(v: &str) -> Option<u32> {
    let (x, digits) = v.split_at_checked(2)?;
    x.eq_ignore_ascii_case("0x").then(|| u32::from_str_radix(digits, 16).ok()).flatten().map(|c| c & 0xFF_FFFF)
}
/// `None` if it is not a theme.
pub fn read(s: &str) -> Option<Theme> {
    let (mut t, mut part, mut seen, mut auto) = (Theme::default(), String::new(), false, false);
    for l in s.lines().map(str::trim).filter(|l| !l.starts_with(';')) {
        if let Some(p) = l.strip_prefix('[').and_then(|l| l.strip_suffix(']')) {
            part = p.to_lowercase();
            seen |= part == "theme" || part == "visualstyles";
            continue;
        }
        let Some((k, v)) = l.split_once('=').map(|(k, v)| (k.trim().to_lowercase(), v.trim())) else { continue };
        match (part.as_str(), k.as_str()) {
            ("theme", "displayname") => t.name = v.into(),
            (r"control panel\desktop", "wallpaper") => t.wallpaper = v.into(),
            ("visualstyles", "autocolorization") => auto = v != "0",
            ("visualstyles", "colorizationcolor") => t.colour = colour(v),
            ("visualstyles", "appmode") => t.dark = v.eq_ignore_ascii_case("dark"),
            _ => {}
        }
    }
    if auto {
        t.colour = None;
    }
    seen.then_some(t)
}

/// The colours the settings of Windows offer.
pub const COLOURS: [u32; 48] = [
    0xFFB900, 0xFF8C00, 0xF7630C, 0xCA5010, 0xDA3B01, 0xEF6950, 0xD13438, 0xFF4343, 0xE74856, 0xE81123, 0xEA005E, 0xC30052, 0xE3008C, 0xBF0077, 0xC239B3, 0x9A0089, 0x0078D4, 0x0063B1, 0x8E8CD8,
    0x6B69D6, 0x8764B8, 0x744DA9, 0xB146C2, 0x881798, 0x0099BC, 0x2D7D9A, 0x00B7C3, 0x038387, 0x00B294, 0x018574, 0x00CC6A, 0x10893E, 0x7A7574, 0x5D5A58, 0x68768A, 0x515C6B, 0x567C73, 0x486860,
    0x498205, 0x107C10, 0x767676, 0x4C4A48, 0x69797E, 0x4A5459, 0x647C64, 0x525E54, 0x847545, 0x7E735F,
];

#[cfg(test)]
mod tests {
    use super::*;
    const DARK: &str = r"; Copyright

[Theme]
; name
DisplayName=@%SystemRoot%\System32\themeui.dll,-2114
[Control Panel\Cursors]
Arrow=x
[Control Panel\Desktop]
Wallpaper=%SystemRoot%\web\img19.jpg
[VisualStyles]
AutoColorization=0
ColorizationColor=0XC40078D4
SystemMode=Dark
AppMode=Dark
";
    #[test]
    fn a_theme_says_what_it_looks_like() {
        let t = read(DARK).unwrap();
        assert_eq!((t.name.as_str(), t.wallpaper.as_str(), t.colour, t.dark), (r"@%SystemRoot%\System32\themeui.dll,-2114", r"%SystemRoot%\web\img19.jpg", Some(0x0078D4), true));
        let t = read(&DARK.replace("AutoColorization=0", "AutoColorization=1").replace("AppMode=Dark", "")).unwrap();
        assert_eq!((t.colour, t.dark), (None, false));
        assert_eq!((read(""), read("hello = 1\n[else]\n")), (None, None));
        for s in [
            "[visualstyles]\ncolorizationcolor=\u{e4}\u{e4}\u{e4}",
            "[visualstyles]\ncolorizationcolor=\u{20ac}1",
            "[visualstyles]\ncolorizationcolor=0",
            "[visualstyles]\ncolorizationcolor=0xzz",
            "[theme",
        ] {
            assert!(read(s).is_none_or(|t| t.colour.is_none()), "{s}");
        }
    }
    #[test]
    fn every_way_of_writing_it_is_read() {
        let s = "[Theme]\nDisplayName=Größe";
        let le: Vec<u8> = [0xFF, 0xFE].into_iter().chain(s.encode_utf16().flat_map(u16::to_le_bytes)).collect();
        let be: Vec<u8> = [0xFE, 0xFF].into_iter().chain(s.encode_utf16().flat_map(u16::to_be_bytes)).collect();
        let old: Vec<u8> = s.chars().map(|c| c as u8).collect();
        for b in [le, be, old, s.as_bytes().to_vec(), [b"\xEF\xBB\xBF", s.as_bytes()].concat()] {
            assert_eq!(read(&text(&b)).unwrap().name, "Größe");
        }
    }
}
