//! The words of a song and when each line of them is sung.
use crate::search::encode;
use serde_json::Value;
use std::sync::Arc;

#[derive(Clone, Debug, PartialEq)]
pub struct Line {
    /// Seconds from the start.
    pub at: f64,
    /// Empty while nobody sings.
    pub text: String,
}
/// One recording of a song.
#[derive(Clone, Debug, PartialEq)]
pub struct Song {
    pub duration: f64,
    pub lines: Arc<[Line]>,
}

/// Seconds in `mm:ss`, `mm:ss.xx` or `mm:ss:xx`.
fn time(s: &str) -> Option<f64> {
    let (m, rest) = s.split_once(':')?;
    let m: u32 = m.trim().parse().ok()?;
    let s: f64 = rest.trim().replacen(':', ".", 1).parse().ok()?;
    (s.is_finite() && (0.0..60.0).contains(&s)).then_some(m as f64 * 60.0 + s)
}
/// Lines like `[01:02.50] words`, with several times in front if they are sung again.
pub fn parse(lrc: &str) -> Vec<Line> {
    let (mut out, mut offset) = (vec![], 0.0);
    for l in lrc.lines() {
        let (mut rest, mut times) = (l.trim(), vec![]);
        while let Some((tag, after)) = rest.strip_prefix('[').and_then(|r| r.split_once(']')) {
            if let Some(t) = time(tag) {
                times.push(t);
            } else if let Some(ms) = tag.strip_prefix("offset:").and_then(|o| o.trim().parse::<i32>().ok()) {
                offset = ms as f64 / 1000.0;
            } else {
                break;
            }
            rest = after.trim_start();
        }
        out.extend(times.into_iter().map(|at| Line { at, text: rest.trim().to_string() }));
    }
    // A positive offset means the words come sooner.
    out.iter_mut().for_each(|l| l.at = (l.at - offset).max(0.0));
    out.sort_by(|a, b| a.at.total_cmp(&b.at));
    out
}

/// The title without what shops and video sites add to it.
fn plain(title: &str) -> String {
    const WORDS: [&str; 8] = ["feat", "featuring", "ft", "audio", "áudio", "explicit", "4k", "hd"];
    const BEGINNINGS: [&str; 7] = ["official", "video", "vídeo", "clipe", "lyric", "remaster", "visuali"];
    let extra = |s: &str| s.to_lowercase().split(|c: char| !c.is_alphanumeric()).any(|w| WORDS.contains(&w) || BEGINNINGS.iter().any(|b| w.starts_with(b)));
    let mut t = title.trim().to_string();
    while let Some(open) = t.char_indices().filter(|c| matches!(c.1, '(' | '[')).map(|c| c.0).find(|i| extra(t[*i..].split([')', ']']).next().unwrap_or(""))) {
        let end = t[open..].find([')', ']']).map_or(t.len(), |e| open + e + 1);
        t.replace_range(open..end, "");
    }
    if let Some((song, more)) = t.rsplit_once(" - ") {
        if extra(more) {
            t = song.to_string();
        }
    }
    let t = t.split_whitespace().collect::<Vec<_>>().join(" ");
    if t.is_empty() {
        title.trim().to_string()
    } else {
        t
    }
}
/// Where to ask for a song; `None` for what is hardly one.
pub fn address(title: &str, artist: &str, duration: f64) -> Option<String> {
    let artist = artist.trim().trim_end_matches(" - Topic").trim_end_matches("VEVO").trim();
    if title.trim().is_empty() || artist.is_empty() || duration > 0.0 && !(40.0..1200.0).contains(&duration) {
        return None;
    }
    // Video sites put the artist in front, and some channels leave out the spaces of the name. This goes before
    // anything else is cut away: "Video Games" behind it is the song.
    let name = |s: &str| s.split_whitespace().collect::<String>().to_lowercase();
    let (artist, title) = title.split_once(" - ").filter(|(a, _)| name(a) == name(artist)).unwrap_or((artist, title));
    Some(format!("https://lrclib.net/api/search?track_name={}&artist_name={}", encode(&plain(title)), encode(artist.trim())))
}
/// The recordings in an answer that say when each line is sung.
pub fn songs(json: &str) -> Vec<Song> {
    let v: Value = serde_json::from_str(json).unwrap_or_default();
    let song = |x: &Value| {
        let lines = parse(x["syncedLyrics"].as_str()?);
        (lines.len() > 1).then_some(Song { duration: x["duration"].as_f64()?, lines: lines.into() })
    };
    v.as_array().into_iter().flatten().filter_map(song).collect()
}
/// The recording that is as long as what is playing. In another one the words could come at the wrong time. Often only the end
/// is shorter or longer, though: if most recordings of about that length sing at the same time, this one does so too.
pub fn pick(songs: &[Song], duration: f64) -> Option<&Song> {
    /// Fewer say nothing about the others.
    const ENOUGH: usize = 3;
    if duration <= 0.0 {
        return None;
    }
    let off = |s: &Song| (s.duration - duration).abs();
    let nearest = |all: &[&Song]| songs.iter().filter(|s| all.iter().any(|a| std::ptr::eq(*a, *s))).min_by(|a, b| off(a).total_cmp(&off(b)));
    let near = |most: f64| songs.iter().filter(|s| off(s) <= most).collect::<Vec<_>>();
    if let Some(s) = nearest(&near(3.0)) {
        return Some(s);
    }
    let all = near(15.0);
    let alike = |s: &Song| all.iter().filter(|o| together(s, o)).copied().collect::<Vec<_>>();
    let most = all.iter().map(|s| alike(s)).max_by_key(Vec::len)?;
    if most.len() < ENOUGH || most.len() * 2 <= all.len() {
        return None;
    }
    nearest(&most)
}
/// Do two recordings begin the same way and keep the same pace?
fn together(a: &Song, b: &Song) -> bool {
    let times = |s: &Song| {
        let at: Vec<f64> = s.lines.iter().filter(|l| !l.text.is_empty()).map(|l| l.at).collect();
        [at.len() / 4, at.len() / 2].map(|i| at.get(i).copied())
    };
    times(a).iter().zip(times(b)).all(|(a, b)| a.zip(b).is_some_and(|(a, b)| (a - b).abs() <= 1.0))
}
/// The line at `t`, unless the first one is still to come.
pub fn line_at(lines: &[Line], t: f64) -> Option<usize> {
    lines.partition_point(|l| l.at <= t).checked_sub(1)
}
/// A line in as few parts as fit, about equally long, so that none is left with a single word.
fn parts(text: &str, fits: &impl Fn(&str) -> bool) -> Vec<String> {
    let cut = |most: usize| {
        let mut all: Vec<String> = vec![];
        for word in text.split_whitespace() {
            let longer = all.last().map(|l| format!("{l} {word}")).filter(|l| l.chars().count() <= most && fits(l));
            if let (Some(l), Some(last)) = (longer, all.last_mut()) {
                *last = l;
                continue;
            }
            all.push(String::new());
            // Some languages have no spaces.
            for c in word.chars() {
                let last = all.last_mut().expect("just added");
                last.push(c);
                if last.chars().count() > 1 && !fits(last) {
                    last.pop();
                    all.push(c.into());
                }
            }
        }
        all
    };
    let least = cut(usize::MAX);
    let long = text.chars().count();
    (long.div_ceil(least.len().max(1))..long).map(cut).find(|v| v.len() == least.len()).unwrap_or(least)
}
/// What to show at `t` where only so much fits, and when that changes next, if it does before the next line. A short silence
/// keeps the line there was. In a long one there is nothing.
pub fn sung(lines: &[Line], t: f64, fits: impl Fn(&str) -> bool) -> (Option<String>, Option<f64>) {
    const SILENCE: f64 = 5.0;
    let Some(now) = line_at(lines, t) else { return (None, None) };
    let Some(i) = lines[..=now].iter().rposition(|l| !l.text.is_empty()) else { return (None, None) };
    let line = &lines[i];
    let next = lines[i + 1..].iter().find(|l| !l.text.is_empty()).map_or(f64::INFINITY, |l| l.at);
    let end = lines.get(i + 1).map_or(f64::INFINITY, |l| l.at);
    let long = line.text.chars().count().max(1) as f64;
    // Nobody sings slower than this. What is left of the time is music.
    let takes = (end - line.at).min((long * 0.12).max(2.0));
    let over = line.at + takes + SILENCE;
    if t >= over && next > over {
        return (None, None);
    }
    let all = parts(&line.text, &fits);
    let whole = all.iter().map(|p| p.chars().count()).sum::<usize>().max(1) as f64;
    let mut at = line.at;
    for p in &all {
        at += takes * p.chars().count() as f64 / whole;
        if t < at && at < line.at + takes - 0.01 {
            return (Some(p.clone()), Some(at));
        }
    }
    (all.last().cloned(), (next > over).then_some(over))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn a_long_line_is_shown_in_parts() {
        let line = |at, text: &str| Line { at, text: text.into() };
        let fits = |s: &str| s.chars().count() <= 12;
        assert_eq!(parts("one two three four", &fits), ["one two", "three four"]);
        assert_eq!(parts("a few of them go", &fits), ["a few of", "them go"], "no word alone");
        assert_eq!(parts("abcdefghijklmnop", &fits), ["abcdefghijkl", "mnop"]);
        assert_eq!(parts("", &fits), [""; 0]);
        let all = [line(10.0, "one two three four"), line(12.0, ""), line(14.0, "five"), line(16.0, ""), line(60.0, "six")];
        let at = |t| sung(&all, t, fits);
        assert_eq!(at(5.0), (None, None));
        let (first, turn) = at(10.0);
        assert_eq!(first.as_deref(), Some("one two"));
        let turn = turn.unwrap();
        assert!((10.5..11.5).contains(&turn), "{turn}");
        // Each time it wakes up it has moved on.
        assert_eq!(at(turn + 0.005), (Some("three four".into()), None));
        assert_eq!(at(13.0).0.as_deref(), Some("three four"), "a short silence");
        assert_eq!(at(17.0), (Some("five".into()), Some(21.0)));
        assert_eq!(at(21.005), (None, None), "a long one");
        assert_eq!(at(60.0).0.as_deref(), Some("six"));
    }
    #[test]
    fn reads_lines_in_order() {
        let l = parse("[ar:Somebody]\n[00:12.50] First\n[01:02.00][00:30:25] Again \n[00:20.00]\nno time\n[99] [00:61.0] odd\n[00:01.5");
        let want = [(12.5, "First"), (20.0, ""), (30.25, "Again"), (62.0, "Again")];
        assert_eq!(l, want.map(|(at, text)| Line { at, text: text.into() }));
        assert_eq!(parse("[offset:500]\n[00:02.00]a\n[00:00.10]b").iter().map(|l| l.at).collect::<Vec<_>>(), [0.0, 1.5]);
        assert_eq!([0.0, 12.5, 29.0, 500.0].map(|t| line_at(&l, t)), [None, Some(0), Some(1), Some(3)]);
    }
    #[test]
    fn asks_for_the_song_itself() {
        for (title, want) in [
            ("Song (feat. Other) [Official Video]", "Song"),
            ("Song - 2011 Remaster", "Song"),
            ("Song (Part 2)", "Song (Part 2)"),
            ("Song - Live", "Song - Live"),
            ("Canção (Clipe Oficial", "Canção"),
            ("(Official Video)", "(Official Video)"),
            ("Song (Defeated)", "Song (Defeated)"),
            ("Song (Remastered 2009) [HD]", "Song"),
        ] {
            assert_eq!(plain(title), want);
        }
        assert_eq!(address("Band - A Song (Official Audio)", "Band - Topic", 200.0).unwrap(), "https://lrclib.net/api/search?track_name=A%20Song&artist_name=Band");
        // The words that are cut away can also be a part of the song.
        assert_eq!(address("A Band - Video Games (Official Video)", "A Band", 200.0).unwrap(), "https://lrclib.net/api/search?track_name=Video%20Games&artist_name=A%20Band");
        // Such channels are written without spaces.
        assert_eq!(address("A Band - Song", "ABandVEVO", 200.0).unwrap(), "https://lrclib.net/api/search?track_name=Song&artist_name=A%20Band");
        assert_eq!((address("Talk", "", 200.0), address("Talk", "Channel", 5000.0), address(" ", "x", 200.0)), (None, None, None));
    }
    #[test]
    fn takes_the_recording_of_the_same_length() {
        let s = songs(
            r#"[{"duration":200.0,"syncedLyrics":"[00:01.00]a\n[00:02.00]b"},{"duration":203.4,"syncedLyrics":"[00:03.00]c\n[00:04.00]d"},{"duration":201,"syncedLyrics":null},{"duration":201,"syncedLyrics":""}]"#,
        );
        assert_eq!(s.len(), 2);
        assert_eq!([199.0, 202.9, 210.0, 0.0].map(|d| pick(&s, d).map(|s| s.lines[0].text.as_str())), [Some("a"), Some("c"), None, None]);
        assert!(songs("<html>").is_empty());
    }
    #[test]
    fn a_shorter_end_does_not_take_the_words_away() {
        let song = |duration: f64, late: f64| Song { duration, lines: (0..40).map(|i| Line { at: late + i as f64 * 4.0, text: format!("line {i}") }).collect() };
        // Nothing is as long as what plays, but nearly all begin alike.
        let mut all = vec![song(180.0, 3.0), song(185.0, 3.2), song(199.0, 3.2), song(203.0, 2.5), song(203.0, 3.9), song(196.0, 20.0)];
        assert_eq!(pick(&all, 191.0).map(|s| s.duration), Some(185.0));
        // One of the same length still comes first.
        assert_eq!(pick(&all, 197.0).map(|s| s.duration), Some(196.0));
        // Far too long: that is something else.
        assert_eq!(pick(&all, 260.0), None);
        // They do not agree.
        all.truncate(2);
        all.extend([song(199.0, 30.0), song(203.0, 60.0)]);
        assert_eq!(pick(&all, 191.0), None);
        assert_eq!(pick(&all[..2], 191.0), None, "two are not enough");
        assert_eq!(pick(&[], 191.0), None);
    }
}
