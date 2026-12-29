//! How the controls in the windows of players are recognised.

/// What the button is called that likes a song, and, below the empty line, once the song is liked.
const NAMES: &str = include_str!("players.txt");
/// What volume is called, or the beginning of it.
const VOLUME: [&str; 14] = ["vol", "laut", "głoś", "hlasit", "hanger", "громк", "гучн", "音量", "음량", "볼륨", "ses", "âm lượng", "ljud", "lyd"];

/// Is this the program at `path` that calls itself `app` as a player? Never a browser: there it could be any page.
pub fn is_of(app: &str, path: &str) -> bool {
    let name = path.rsplit('\\').next().unwrap_or(path).to_lowercase();
    let name = name.strip_suffix(".exe").unwrap_or(&name);
    name.chars().count() > 3 && !crate::music::is_browser(name) && app.to_lowercase().contains(name)
}
/// From 0 to 1 only the volume goes. Up to 100 it could be the place in the song, too.
pub fn is_volume(name: &str, most: f64) -> bool {
    let name = name.to_lowercase();
    most == 1.0 || most == 100.0 && VOLUME.iter().any(|v| name.contains(v))
}
/// `None`: this button is about something else.
pub fn liked(button: &str) -> Option<bool> {
    let (like, liked) = NAMES.split_once("\n\n")?;
    let has = |l: &str| l.lines().any(|n| n.trim_end() == button);
    if has(like) {
        Some(false)
    } else {
        has(liked).then_some(true)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn a_player_is_known_by_its_name() {
        let path = r"C:\Program Files\WindowsApps\SpotifyAB\Spotify.exe";
        assert!(is_of("SpotifyAB.SpotifyMusic_zpdnekdrzrea0!Spotify", path) && is_of("Spotify.exe", path));
        assert!(!is_of("Chrome", r"C:\Chrome\chrome.exe") && !is_of("MSEdge", path) && !is_of("a.vlc", r"C:\vlc.exe"));
    }
    #[test]
    fn the_right_controls() {
        assert!(is_volume("Change volume", 1.0) && is_volume("Lautstärke", 100.0));
        assert!(!is_volume("Change progress", 305278.0) && !is_volume("Position", 100.0));
        assert_eq!([liked("Add to Liked Songs"), liked("Zu Lieblingssongs hinzufügen"), liked("Add to playlist"), liked("Shuffle"), liked("")], [Some(false), Some(false), Some(true), None, None]);
    }
}
