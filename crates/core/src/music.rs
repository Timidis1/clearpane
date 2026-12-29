//! What is a song, and what only sounds like one.

/// Every browser says that it plays music, whatever is in the page.
const BROWSERS: [&str; 9] = ["chrome", "msedge", "microsoftedge", "firefox", "308046b0af4a39cb", "brave", "opera", "vivaldi", "youtube"];

pub fn is_browser(name: &str) -> bool {
    BROWSERS.iter().any(|b| name.contains(b))
}

/// Whether an app plays music. Songs in a browser come with their album; films, TV and most other videos have none.
pub fn is_music(app: &str, video: bool, album: &str) -> bool {
    let app = app.to_lowercase();
    !video && (!album.trim().is_empty() || !is_browser(&app))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn a_video_in_a_browser_is_no_music() {
        assert!(!is_music("Chrome", false, "") && !is_music("MSEdge", false, " ") && !is_music("tv.youtube.com-36716A14_qw99hzscyddnp!App", false, ""));
        assert!(is_music("Chrome", false, "The Quiet Hours"), "a music site in the browser");
        assert!(is_music("SpotifyAB.SpotifyMusic_zpdnekdrzrea0!Spotify", false, "") && is_music("CiderCollective.Cider_a6qxe093bx5xj!App", false, "x"));
        assert!(!is_music("Player", true, "x"));
    }
}
