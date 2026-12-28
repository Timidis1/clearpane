//! What the Discord app on this computer says about the voice channel somebody is in, over the pipe it
//! offers other programs. <https://docs.discord.com/developers/topics/rpc>
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

/// Our number at Discord. It is no secret. Until somebody has connected, or when Discord does not let them, its window is read
/// instead: see `voice`.
pub const APP: &str = "1586922347938451609";
/// What to ask for, the most first. `rpc` is for the server, for leaving and, with the one for the screen, for streaming; Discord may
/// keep it for the testers of an application. `rpc.voice.read` is for who comes and goes, `rpc.voice.write` for muting, and
/// `identify` for who we are.
pub const SCOPES: [&[&str]; 3] =
    [&["rpc", "rpc.voice.read", "rpc.voice.write", "rpc.screenshare.write", "identify"], &["rpc", "rpc.voice.read", "rpc.voice.write", "identify"], &["rpc.voice.read", "rpc.voice.write", "identify"]];
const CDN: &str = "https://cdn.discordapp.com/";

/// The number to use: ours, or the one from the settings.
pub fn app(own: &str) -> &str {
    if APP.is_empty() {
        own
    } else {
        APP
    }
}

/// A message on the pipe: what kind it is, how long it is, and the text.
pub const HELLO: u32 = 0;
pub const FRAME: u32 = 1;
pub const CLOSE: u32 = 2;
pub const PING: u32 = 3;
pub const PONG: u32 = 4;
/// Nothing Discord sends is longer than this.
pub const LONGEST: u32 = 8 << 20;

pub fn frame(kind: u32, text: &str) -> Vec<u8> {
    [&kind.to_le_bytes()[..], &(text.len() as u32).to_le_bytes(), text.as_bytes()].concat()
}
/// The kind and the length, if they make sense.
pub fn head(b: [u8; 8]) -> Option<(u32, u32)> {
    let n = |i: usize| u32::from_le_bytes([b[i], b[i + 1], b[i + 2], b[i + 3]]);
    (n(0) <= PONG && n(4) <= LONGEST).then(|| (n(0), n(4)))
}

fn command(cmd: &str, args: Value) -> String {
    json!({ "cmd": cmd, "args": args, "nonce": cmd }).to_string()
}
fn listen(cmd: &str, evt: &str, args: Value) -> String {
    json!({ "cmd": cmd, "evt": evt, "args": args, "nonce": format!("{cmd} {evt}") }).to_string()
}
pub fn hello(app: &str) -> String {
    json!({ "v": 1, "client_id": app }).to_string()
}
/// Makes Discord ask the user.
pub fn authorize(app: &str, scopes: &[&str], challenge: &str) -> String {
    command("AUTHORIZE", json!({ "client_id": app, "scopes": scopes, "code_challenge": challenge, "code_challenge_method": "S256" }))
}
pub fn authenticate(token: &str) -> String {
    command("AUTHENTICATE", json!({ "access_token": token }))
}

const LEAVE: &str = "SELECT_VOICE_CHANNEL";
const SET: &str = "SET_VOICE_SETTINGS";
const STREAM: &str = "TOGGLE_SCREENSHARE";
pub fn set(v: Voice) -> String {
    command(SET, json!({ "mute": v.mute, "deaf": v.deaf }))
}
/// Ask for it again.
pub fn voice() -> String {
    command("GET_VOICE_SETTINGS", json!({}))
}
pub fn leave() -> String {
    command(LEAVE, json!({ "channel_id": null }))
}
/// Discord asks what to show, or stops showing it. It is not in its documentation.
pub fn stream() -> String {
    command(STREAM, json!({}))
}

/// The answer to one of our questions, or why there is none; nothing if this is about something else.
pub fn answer(text: &str, cmd: &str) -> Option<Result<Value, String>> {
    let mut v: Value = serde_json::from_str(text).ok()?;
    let refused = v["evt"] == "ERROR";
    if v["cmd"] != cmd && !(refused && v["cmd"] == "DISPATCH") {
        return None;
    }
    Some(if refused { Err(message(&v["data"])) } else { Ok(v["data"].take()) })
}
/// `READY`: the number of whoever is signed in.
pub fn ready(text: &str) -> Option<String> {
    let v: Value = serde_json::from_str(text).ok()?;
    (v["evt"] == "READY").then(|| word(&v["data"]["user"]["id"]))
}
/// What went wrong, in the words of Discord.
pub fn message(v: &Value) -> String {
    ["message", "error_description", "error"].iter().find_map(|k| v[*k].as_str()).unwrap_or("Discord").to_string()
}
/// Whether it was refused for what we asked for, and not by the user.
pub fn too_much(why: &str) -> bool {
    let why = why.to_lowercase();
    !why.contains("access_denied") && !why.contains("cancel") && ["scope", "tester", "whitelist", "not authorized"].iter().any(|w| why.contains(w))
}
fn word(v: &Value) -> String {
    v.as_str().unwrap_or_default().to_string()
}

/// Without filling up: the way addresses want it.
pub fn base64url(b: &[u8]) -> String {
    const ABC: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789-_";
    let mut out = String::new();
    for c in b.chunks(3) {
        let n = c.iter().fold(0u32, |n, b| n << 8 | *b as u32) << (8 * (3 - c.len()));
        out.extend((0..=c.len()).map(|i| ABC[(n >> (18 - 6 * i) & 63) as usize] as char));
    }
    out
}
fn form(parts: &[(&str, &str)]) -> String {
    let safe = |s: &str| s.bytes().map(|b| if b.is_ascii_alphanumeric() || b"-._~".contains(&b) { (b as char).to_string() } else { format!("%{b:02X}") }).collect::<String>();
    parts.iter().map(|(k, v)| format!("{k}={}", safe(v))).collect::<Vec<_>>().join("&")
}

/// What lets us in without asking again.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Keys {
    pub app: String,
    pub access: String,
    pub refresh: String,
    /// Seconds since 1970.
    pub until: i64,
}
impl Keys {
    pub const TOKEN: &str = "https://discord.com/api/oauth2/token";
    pub const REVOKE: &str = "https://discord.com/api/oauth2/token/revoke";
    pub fn read(text: &str, app: &str, now: i64) -> Option<Keys> {
        let v: Value = serde_json::from_str(text).ok()?;
        let k = Keys { app: app.into(), access: word(&v["access_token"]), refresh: word(&v["refresh_token"]), until: now.saturating_add(v["expires_in"].as_i64().unwrap_or(0)) };
        (!k.access.is_empty()).then_some(k)
    }
    /// Better renewed before it is used: it ends within a day.
    pub fn old(&self, now: i64) -> bool {
        self.until < now.saturating_add(86400)
    }
    pub fn first(app: &str, code: &str, verifier: &str) -> String {
        form(&[("grant_type", "authorization_code"), ("client_id", app), ("code", code), ("code_verifier", verifier)])
    }
    pub fn again(&self) -> String {
        form(&[("grant_type", "refresh_token"), ("client_id", &self.app), ("refresh_token", &self.refresh)])
    }
    pub fn give_up(&self) -> String {
        form(&[("client_id", &self.app), ("token", &self.refresh)])
    }
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Person {
    pub id: String,
    /// The one they have on this server.
    pub name: String,
    /// The address of their picture, or nothing.
    pub face: String,
}
/// Somebody in the channel.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Guest {
    pub person: Person,
    pub voice: Voice,
}
/// Who does not speak, and who does not listen.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Voice {
    pub mute: bool,
    pub deaf: bool,
}
impl Voice {
    /// Whoever hears nothing says nothing either.
    pub fn silent(self) -> bool {
        self.mute || self.deaf
    }
    /// The microphone was pressed. To speak again is to listen again, as in Discord.
    pub fn speak(self) -> Voice {
        if self.silent() {
            Voice::default()
        } else {
            Voice { mute: true, deaf: false }
        }
    }
    pub fn listen(self) -> Voice {
        Voice { deaf: !self.deaf, ..self }
    }
}
/// What Discord lets us do.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct May {
    /// To see the server, and to leave the channel.
    pub all: bool,
    pub mute: bool,
    pub stream: bool,
}
impl May {
    /// From the answer to `AUTHENTICATE`.
    pub fn read(v: &Value) -> May {
        let has = |s: &str| v["scopes"].as_array().is_some_and(|a| a.iter().any(|x| x == s));
        May { all: has("rpc"), mute: has("rpc.voice.write"), stream: has("rpc") && has("rpc.screenshare.write") }
    }
}
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Room {
    pub id: String,
    /// Empty for a call.
    pub guild: String,
    pub name: String,
    pub server: String,
    /// The address of the picture of the server, or nothing.
    pub icon: String,
    /// The window it was read from, or 0.
    pub window: isize,
}
impl Room {
    /// Opens it in Discord.
    pub fn link(&self) -> String {
        format!("discord://-/channels/{}/{}", if self.guild.is_empty() { "@me" } else { &self.guild }, self.id)
    }
}

/// Numbers end up in addresses, so they have to be numbers.
fn number(v: &Value) -> Option<String> {
    v.as_str().filter(|s| !s.is_empty() && s.len() <= 20 && s.bytes().all(|b| b.is_ascii_digit())).map(String::from)
}
fn person(v: &Value) -> Option<Person> {
    let u = &v["user"];
    let id = number(&u["id"])?;
    let name = [&v["nick"], &u["global_name"], &u["username"]].into_iter().filter_map(|n| n.as_str()).map(str::trim).find(|n| !n.is_empty())?.to_string();
    let hash = u["avatar"].as_str().filter(|h| !h.is_empty() && h.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_'));
    let face = hash.map_or(String::new(), |h| format!("{CDN}avatars/{id}/{h}.png?size=128"));
    Some(Person { id, name, face })
}
fn guest(v: &Value) -> Option<Guest> {
    let on = |k: &str| v["voice_state"][k] == true;
    Some(Guest { person: person(v)?, voice: Voice { mute: on("mute") || on("self_mute"), deaf: on("deaf") || on("self_deaf") } })
}
/// Only from where Discord keeps its pictures, and as one we can read.
fn picture(url: &str) -> String {
    let Some(path) = url.strip_prefix(CDN) else { return String::new() };
    let path = path.split('?').next().unwrap_or_default();
    let path = path.rsplit_once('.').map_or(path, |p| p.0);
    if path.is_empty() || !path.bytes().all(|b| b.is_ascii_alphanumeric() || b"/_-".contains(&b)) {
        return String::new();
    }
    format!("{CDN}{path}.png?size=128")
}

#[derive(Clone, Debug, PartialEq)]
pub enum News {
    /// The channel somebody is in now, if any.
    Room(Option<Room>),
    Joined(Person),
    /// Everybody in the channel, whoever is signed in first.
    Here(Vec<Guest>),
    Voice(Voice),
    /// It did not do what we asked for.
    Refused,
}

/// Follows the channel from what Discord says, and knows what to ask next.
#[derive(Default)]
pub struct Session {
    me: String,
    /// The channel that was chosen last; nothing before anybody has said.
    at: Option<Option<String>>,
    room: Option<Room>,
    /// Whoever is in there already.
    here: Vec<Guest>,
    may: May,
    /// How the connection to the channel was last.
    link: String,
}
impl Session {
    pub fn new(me: String, may: May) -> Session {
        Session { me, may, ..Default::default() }
    }
    pub fn start(&self) -> Vec<String> {
        // Without the whole of it Discord does not say which channel was chosen, only that a connection came or went.
        let moves = if self.may.all { "VOICE_CHANNEL_SELECT" } else { "VOICE_CONNECTION_STATUS" };
        vec![listen("SUBSCRIBE", moves, json!({})), listen("SUBSCRIBE", "VOICE_SETTINGS_UPDATE", json!({})), command("GET_VOICE_SETTINGS", json!({})), command("GET_SELECTED_VOICE_CHANNEL", json!({}))]
    }
    fn everybody(&mut self) -> News {
        self.here.sort_by_key(|g| g.person.id != self.me);
        News::Here(self.here.clone())
    }
    fn follow(&self, id: &str, on: bool) -> [String; 3] {
        ["VOICE_STATE_CREATE", "VOICE_STATE_UPDATE", "VOICE_STATE_DELETE"].map(|e| listen(if on { "SUBSCRIBE" } else { "UNSUBSCRIBE" }, e, json!({ "channel_id": id })))
    }
    /// What to say to Discord now, and what is new.
    pub fn hear(&mut self, text: &str) -> (Vec<String>, Vec<News>) {
        let (mut say, mut news) = (vec![], vec![]);
        let Ok(v) = serde_json::from_str::<Value>(text) else { return (say, news) };
        let d = &v["data"];
        match (v["cmd"].as_str().unwrap_or_default(), v["evt"].as_str().unwrap_or_default()) {
            ("DISPATCH", "VOICE_CHANNEL_SELECT") => {
                let to = number(&d["channel_id"]);
                if self.at.as_ref() != Some(&to) {
                    self.go(to, &mut say, &mut news);
                }
            }
            ("DISPATCH", "VOICE_CONNECTION_STATUS") => {
                let link = word(&d["state"]);
                if link != self.link && matches!(link.as_str(), "VOICE_CONNECTED" | "DISCONNECTED" | "VOICE_DISCONNECTED") {
                    say.push(command("GET_SELECTED_VOICE_CHANNEL", json!({})));
                }
                self.link = link;
            }
            ("DISPATCH", e @ ("VOICE_STATE_CREATE" | "VOICE_STATE_UPDATE")) if self.room.is_some() => {
                if let Some(g) = guest(d) {
                    match self.here.iter_mut().find(|x| x.person.id == g.person.id) {
                        Some(x) if *x == g => return (say, news),
                        Some(x) => *x = g,
                        // Whoever has left may still be spoken of.
                        None if e == "VOICE_STATE_UPDATE" => return (say, news),
                        None => {
                            if g.person.id != self.me {
                                news.push(News::Joined(g.person.clone()));
                            }
                            self.here.push(g);
                        }
                    }
                    news.push(self.everybody());
                }
            }
            ("DISPATCH", "VOICE_STATE_DELETE") if self.room.is_some() => {
                let n = self.here.len();
                self.here.retain(|g| d["user"]["id"] != g.person.id.as_str());
                if self.here.len() != n {
                    news.push(self.everybody());
                }
            }
            ("DISPATCH", "VOICE_SETTINGS_UPDATE") | ("GET_VOICE_SETTINGS" | SET, "") => {
                if let (Some(mute), Some(deaf)) = (d["mute"].as_bool(), d["deaf"].as_bool()) {
                    news.push(News::Voice(Voice { mute, deaf }));
                }
            }
            (LEAVE | SET | STREAM, "ERROR") => news.push(News::Refused),
            ("GET_SELECTED_VOICE_CHANNEL", "") => {
                let id = number(&d["id"]);
                match &self.at {
                    // The first answer. Whoever comes from now on has to be told apart from who is there, so it is asked again.
                    None => self.go(id, &mut say, &mut news),
                    Some(at) if *at != id && !self.may.all => self.go(id, &mut say, &mut news),
                    Some(at) if *at == id && id.is_some() => {
                        self.here = d["voice_states"].as_array().into_iter().flatten().filter_map(guest).collect();
                        let guild = number(&d["guild_id"]).unwrap_or_default();
                        let mut name = word(&d["name"]).trim().to_string();
                        let mut room = Room { id: id.unwrap_or_default(), ..Default::default() };
                        if guild.is_empty() {
                            // A call is called after who is on the other end.
                            if let Some(p) = self.here.iter().map(|g| &g.person).find(|p| p.id != self.me) {
                                name = if name.is_empty() { p.name.clone() } else { name };
                                room.icon = p.face.clone();
                            }
                        } else if self.may.all {
                            say.push(command("GET_GUILD", json!({ "guild_id": guild })));
                        }
                        (room.name, room.guild) = (name, guild);
                        self.room = Some(room.clone());
                        news.push(News::Room(Some(room)));
                        news.push(self.everybody());
                    }
                    // About a channel that has been left in the meantime.
                    _ => {}
                }
            }
            ("GET_GUILD", "") => {
                if let Some(r) = self.room.as_mut().filter(|r| !r.guild.is_empty() && d["id"] == r.guild.as_str()) {
                    r.server = word(&d["name"]);
                    r.icon = picture(d["icon_url"].as_str().unwrap_or_default());
                    news.push(News::Room(Some(r.clone())));
                }
            }
            _ => {}
        }
        (say, news)
    }
    fn go(&mut self, to: Option<String>, say: &mut Vec<String>, news: &mut Vec<News>) {
        if let Some(Some(old)) = &self.at {
            say.extend(self.follow(old, false));
        }
        self.here.clear();
        if let Some(id) = &to {
            // First listen, then look: nobody slips in between.
            say.extend(self.follow(id, true));
            say.push(command("GET_SELECTED_VOICE_CHANNEL", json!({})));
        }
        // The old one stays on show until the new one is known.
        self.room = None;
        if to.is_none() {
            news.push(News::Room(None));
        }
        self.at = Some(to);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn state(id: &str, nick: &str) -> Value {
        json!({ "nick": nick, "user": { "id": id, "username": format!("user{id}"), "avatar": "a_b1" } })
    }
    fn selected(id: &str, people: &[Value]) -> String {
        json!({ "cmd": "GET_SELECTED_VOICE_CHANNEL", "data": { "id": id, "guild_id": "7", "name": "Raid night", "voice_states": people } }).to_string()
    }
    fn event(evt: &str, data: Value) -> String {
        json!({ "cmd": "DISPATCH", "evt": evt, "data": data }).to_string()
    }
    /// In channel 5 with Ola there.
    fn inside() -> Session {
        let mut s = Session::new("1".into(), May { all: true, mute: true, stream: true });
        s.hear(&event("VOICE_CHANNEL_SELECT", json!({ "channel_id": "5", "guild_id": "7" })));
        s.hear(&selected("5", &[state("1", "Me"), state("2", "Ola")]));
        s
    }

    #[test]
    fn joining_a_channel_shows_it_with_its_server() {
        let mut s = Session::new("1".into(), May { all: true, mute: true, stream: true });
        assert_eq!(s.start().len(), 4);
        let (say, news) = s.hear(&selected("5", &[state("1", "Me")]));
        assert!(news.is_empty() && say.len() == 4 && say[0].contains("VOICE_STATE_CREATE") && say[3].contains("GET_SELECTED"));
        let (say, news) = s.hear(&selected("5", &[state("1", "Me")]));
        assert!(say[0].contains("GET_GUILD") && matches!(&news[0], News::Room(Some(r)) if r.name == "Raid night" && r.icon.is_empty()));
        let (_, news) = s.hear(r#"{"cmd":"GET_GUILD","data":{"id":"7","name":"Lanterns","icon_url":"https://cdn.discordapp.com/icons/7/ab.webp?size=32"}}"#);
        let News::Room(Some(r)) = &news[0] else { panic!() };
        assert_eq!((r.server.as_str(), r.icon.as_str(), r.link().as_str()), ("Lanterns", "https://cdn.discordapp.com/icons/7/ab.png?size=128", "discord://-/channels/7/5"));
        let (say, news) = s.hear(&event("VOICE_CHANNEL_SELECT", json!({ "channel_id": null })));
        assert_eq!((say.len(), news), (3, vec![News::Room(None)]));
    }
    #[test]
    fn only_who_comes_later_is_announced_and_by_nickname() {
        let mut s = inside();
        let joined = |n: Vec<News>| n.into_iter().filter(|n| matches!(n, News::Joined(_))).collect::<Vec<_>>();
        let mut comes = |id: &str, nick: &str| joined(s.hear(&event("VOICE_STATE_CREATE", state(id, nick))).1);
        assert!(comes("1", "Me").is_empty() && comes("2", "Ola").is_empty());
        assert_eq!(comes("3", "Mara"), [News::Joined(Person { id: "3".into(), name: "Mara".into(), face: "https://cdn.discordapp.com/avatars/3/a_b1.png?size=128".into() })]);
        assert!(comes("3", "Mara").is_empty());
        assert!(matches!(&comes("4", "")[0], News::Joined(p) if p.name == "user4"));
        s.hear(&event("VOICE_STATE_DELETE", state("3", "Mara")));
        assert_eq!(joined(s.hear(&event("VOICE_STATE_CREATE", state("3", "Mara"))).1).len(), 1);
    }
    #[test]
    fn moving_on_forgets_the_old_channel() {
        let mut s = inside();
        let (say, news) = s.hear(&event("VOICE_CHANNEL_SELECT", json!({ "channel_id": "6" })));
        assert!(say.len() == 7 && say[0].contains("UNSUBSCRIBE") && news.is_empty());
        // What is still said about the old one.
        assert!(s.hear(&event("VOICE_STATE_CREATE", state("9", "Late"))).1.is_empty());
        assert!(s.hear(&selected("5", &[])).1.is_empty());
        assert_eq!(s.hear(&selected("6", &[state("9", "Late")])).1.len(), 2);
    }
    #[test]
    fn a_call_is_called_after_the_other_one() {
        let mut s = Session::new("1".into(), May { all: true, mute: true, stream: true });
        s.hear(&event("VOICE_CHANNEL_SELECT", json!({ "channel_id": "5" })));
        let call = json!({ "cmd": "GET_SELECTED_VOICE_CHANNEL", "data": { "id": "5", "guild_id": null, "name": "", "voice_states": [state("1", "Me"), state("2", "Ola")] } });
        let (say, news) = s.hear(&call.to_string());
        assert!(say.is_empty() && matches!(&news[0], News::Room(Some(r)) if r.name == "Ola" && r.link().contains("@me/5") && !r.icon.is_empty()));
    }
    #[test]
    fn everybody_in_the_channel_and_who_is_muted() {
        let mut s = inside();
        let quiet = |id: &str, nick: &str, k: &str| {
            let mut v = state(id, nick);
            v["voice_state"] = json!({ k: true });
            v
        };
        let names = |n: &[News]| match n.last() {
            Some(News::Here(all)) => all.iter().map(|g| format!("{}{}", g.person.name, if g.voice.silent() { " -" } else { "" })).collect::<Vec<_>>().join(", "),
            _ => String::new(),
        };
        assert_eq!(names(&s.hear(&event("VOICE_STATE_CREATE", state("3", "Mara"))).1), "Me, Ola, Mara");
        assert_eq!(names(&s.hear(&event("VOICE_STATE_UPDATE", quiet("2", "Ola", "self_mute"))).1), "Me, Ola -, Mara");
        assert!(s.hear(&event("VOICE_STATE_UPDATE", quiet("2", "Ola", "self_mute"))).1.is_empty());
        assert_eq!(names(&s.hear(&event("VOICE_STATE_DELETE", state("2", "Ola"))).1), "Me, Mara");
        assert!(s.hear(&event("VOICE_STATE_UPDATE", state("2", "Ola"))).1.is_empty());
        // Whoever is signed in stays on top, also when they come last.
        assert_eq!(names(&s.hear(&selected("5", &[state("3", "Mara"), quiet("1", "Me", "deaf")])).1), "Me -, Mara");
    }
    #[test]
    fn muting_goes_as_in_discord() {
        let v = |mute, deaf| Voice { mute, deaf };
        assert_eq!((v(false, false).speak(), v(true, false).speak(), v(false, true).speak()), (v(true, false), v(false, false), v(false, false)));
        assert_eq!((v(false, false).listen(), v(true, true).listen()), (v(false, true), v(true, false)));
        let mut s = inside();
        assert_eq!(s.hear(r#"{"cmd":"SET_VOICE_SETTINGS","evt":null,"data":{"mute":true,"deaf":false}}"#).1, [News::Voice(v(true, false))]);
        for cmd in [set(v(true, false)), leave(), stream()] {
            let mut no: Value = serde_json::from_str(&cmd).unwrap();
            (no["evt"], no["data"]) = ("ERROR".into(), json!({ "code": 4006, "message": "No" }));
            assert_eq!(s.hear(&no.to_string()).1, [News::Refused]);
        }
    }
    #[test]
    fn with_less_allowed_it_still_follows() {
        let may = May::read(&json!({ "scopes": ["rpc.voice.read", "rpc.voice.write", "identify"] }));
        assert_eq!(may, May { all: false, mute: true, stream: false });
        let mut s = Session::new("1".into(), may);
        assert!(s.start()[0].contains("VOICE_CONNECTION_STATUS"));
        assert!(s.hear(r#"{"cmd":"GET_SELECTED_VOICE_CHANNEL","evt":null,"data":null}"#).0.is_empty());
        let link = |x: &str| event("VOICE_CONNECTION_STATUS", json!({ "state": x }));
        assert_eq!(s.hear(&link("VOICE_CONNECTED")).0.len(), 1);
        assert!(s.hear(&link("VOICE_CONNECTED")).0.is_empty());
        assert_eq!(s.hear(&selected("5", &[state("1", "Me")])).0.len(), 4);
        let (say, news) = s.hear(&selected("5", &[state("1", "Me")]));
        assert!(say.is_empty() && matches!(&news[0], News::Room(Some(r)) if r.name == "Raid night"));
        s.hear(&link("DISCONNECTED"));
        assert_eq!(s.hear(r#"{"cmd":"GET_SELECTED_VOICE_CHANNEL","evt":null,"data":null}"#).1, [News::Room(None)]);
    }
    #[test]
    fn pictures_only_come_from_discord() {
        for bad in ["https://example.com/icons/7/ab.png", "http://cdn.discordapp.com/icons/7/ab.png", "https://cdn.discordapp.com/", "https://cdn.discordapp.com/a b", ""] {
            assert_eq!(picture(bad), "", "{bad}");
        }
        assert!(person(&json!({ "nick": "x", "user": { "id": "../3" } })).is_none());
        assert_eq!(person(&json!({ "nick": "x", "user": { "id": "3", "avatar": "../x" } })).unwrap().face, "");
    }
    #[test]
    fn frames_say_how_long_they_are() {
        let b = frame(FRAME, "żó");
        assert_eq!((head(b[..8].try_into().unwrap()), &b[8..]), (Some((FRAME, 4)), "żó".as_bytes()));
        assert_eq!(head([9, 0, 0, 0, 1, 0, 0, 0]), None);
        assert_eq!(head([1, 0, 0, 0, 255, 255, 255, 255]), None);
    }
    #[test]
    fn signing_in() {
        // The example of RFC 7636.
        let sum = [19, 211, 30, 150, 26, 26, 216, 236, 47, 22, 177, 12, 76, 152, 46, 8, 118, 168, 120, 173, 109, 241, 68, 86, 110, 225, 137, 74, 203, 112, 249, 195];
        assert_eq!(base64url(&sum), "E9Melhoa2OwvFrEMTJguCHaoeK1t8URWbuGJSstw-cM");
        assert_eq!(["f", "fo", "foo"].map(|s| base64url(s.as_bytes())), ["Zg", "Zm8", "Zm9v"]);
        let k = Keys::read(r#"{"access_token":"a","refresh_token":"r/+","expires_in":604800}"#, "12", 1000).unwrap();
        assert!(!k.old(1000) && k.old(1000 + 604800));
        assert!(k.again().ends_with("client_id=12&refresh_token=r%2F%2B"));
        assert_eq!(Keys::read(r#"{"error":"invalid_grant"}"#, "12", 0), None);
        let no = r#"{"cmd":"AUTHORIZE","evt":"ERROR","data":{"code":5000,"message":"No"}}"#;
        assert_eq!((answer(no, "AUTHORIZE"), answer(no, "AUTHENTICATE")), (Some(Err("No".into())), None));
        assert!(too_much("OAuth2 Error: invalid_scope: The requested scope is invalid") && !too_much("OAuth2 Error: access_denied: The resource owner denied the request"));
        assert_eq!(ready(r#"{"cmd":"DISPATCH","evt":"READY","data":{"user":{"id":"53"}}}"#).as_deref(), Some("53"));
    }
}
