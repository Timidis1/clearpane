//! Follows the voice channel, on a thread of its own that only runs while somebody wants the island. It has a conversation with the
//! app if Discord allows that, and else looks at Discord's window.
use crate::jobs::{Link, Msg};
use crate::state::Line;
use smooth_core::discord::{self as say, Keys, May, News, Session};
use smooth_platform::discord::{self as os, Mouth, Pipe, Stop};
use smooth_platform::{util, voice, web};
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering::SeqCst};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::Duration;

/// How often to see whether Discord is running. It tells nobody when it starts, and looking takes a few microseconds.
const LOOK: Duration = Duration::from_secs(20);

/// Discord's window does not say when something changes in it. One look takes some 5 milliseconds, and 15 in a channel.
const OPEN: Duration = Duration::from_secs(1);
/// While Discord is not running.
const SHUT: Duration = Duration::from_secs(3);
/// To be sure that a channel has been left.
const AGAIN: Duration = Duration::from_millis(250);

pub enum Said {
    Line(Line),
    /// The window is read instead. Is there one?
    Window(bool),
    /// It has let us in. What may we do?
    May(May),
    News(News),
}

/// Goes on until it is dropped.
pub struct Talk {
    stop: Stop,
    mouth: Arc<Mutex<Option<Mouth>>>,
    /// What an earlier one still says is not listened to.
    pub turn: u64,
}
impl Talk {
    /// Say something in between.
    pub fn say(&self, text: String) {
        if let Some(m) = self.mouth.lock().unwrap_or_else(PoisonError::into_inner).clone() {
            util::thread("discord-say", move || drop(m.send(say::FRAME, &text)));
        }
    }
}
impl Drop for Talk {
    fn drop(&mut self) {
        self.stop.set();
    }
}

fn file() -> PathBuf {
    util::data_dir().join("discord.bin")
}
fn load(app: &str) -> Option<Keys> {
    let text = os::unseal(&std::fs::read(file()).ok()?)?;
    serde_json::from_slice::<Keys>(&text).ok().filter(|k| k.app == app)
}
fn save(k: &Keys) {
    if let Some(b) = serde_json::to_vec(k).ok().and_then(|t| os::seal(&t)) {
        let _ = smooth_core::store::write_atomic(&file(), &b);
    }
}
/// Forget how to get in, here and at Discord.
pub fn forget(app: &str) {
    if let Some(k) = load(app) {
        os::revoke(k);
    }
    let _ = std::fs::remove_file(file());
}

/// `ask`: Discord may ask the user whether we are welcome. Without it only an earlier yes counts.
pub fn start(link: &Link, app: String, ask: bool) -> Option<Talk> {
    static TURN: AtomicU64 = AtomicU64::new(0);
    let turn = TURN.fetch_add(1, SeqCst) + 1;
    let stop = Stop::new().ok()?;
    let mouth = Arc::new(Mutex::new(None));
    let me = One { link: link.clone(), app, stop: stop.clone(), mouth: mouth.clone(), turn };
    util::thread("discord", move || me.go(ask));
    Some(Talk { stop, mouth, turn })
}

/// Why a conversation is over.
enum End {
    /// Discord was closed, or cannot be reached right now.
    Lost,
    /// Only the user can go on from here.
    For(Line),
}
impl From<windows::core::Error> for End {
    fn from(_: windows::core::Error) -> End {
        End::Lost
    }
}

struct One {
    link: Link,
    app: String,
    stop: Stop,
    mouth: Arc<Mutex<Option<Mouth>>>,
    turn: u64,
}
impl One {
    fn tell(&self, s: Said) {
        self.link.send(Msg::Discord(self.turn, s));
    }
    fn over(&self) -> bool {
        self.stop.wait(Duration::ZERO)
    }
    fn go(&self, ask: bool) {
        if !self.app.is_empty() && (ask || load(&self.app).is_some()) {
            self.run(ask);
            // Whoever does not want to allow more keeps what was allowed before.
            if ask && !self.over() && load(&self.app).is_some() {
                self.run(false);
            }
        }
        if !self.over() {
            self.watch();
        }
    }
    fn watch(&self) {
        let Ok(reader) = voice::Reader::new() else { return };
        let mut watch = smooth_core::voice::Watch::default();
        let mut open = None;
        loop {
            let windows = voice::windows();
            let seen = windows.iter().find_map(|w| reader.look(*w));
            if self.over() {
                return;
            }
            let now = !windows.is_empty();
            if open.replace(now) != Some(now) {
                self.tell(Said::Window(now));
            }
            watch.see(seen).into_iter().for_each(|n| self.tell(Said::News(n)));
            let pause = match now {
                _ if watch.in_doubt() => AGAIN,
                false => SHUT,
                true => OPEN,
            };
            if self.stop.wait(pause) {
                return;
            }
        }
    }
    /// Only comes back when the user has to go on from here, or Discord does not let us in.
    fn run(&self, mut ask: bool) {
        loop {
            let end = Pipe::open(&self.stop).map_or(End::Lost, |p| self.talk(&p, std::mem::take(&mut ask)).err().unwrap_or(End::Lost));
            *self.mouth.lock().unwrap_or_else(PoisonError::into_inner) = None;
            if self.over() {
                return;
            }
            self.tell(Said::News(News::Room(None)));
            match end {
                End::Lost => self.tell(Said::Line(Line::Away)),
                End::For(line) => return self.tell(Said::Line(line)),
            }
            if self.stop.wait(LOOK) {
                return;
            }
        }
    }
    /// The next message. When Discord hangs up it says why, for example that it does not know our number.
    fn next(&self, p: &Pipe) -> Result<String, End> {
        match p.next()? {
            (say::CLOSE, text) => {
                let v = serde_json::from_str(&text).unwrap_or_default();
                Err(End::For(Line::Failed(say::message(&v))))
            }
            (_, text) => Ok(text),
        }
    }
    fn question(&self, p: &Pipe, cmd: &str, text: &str) -> Result<Result<serde_json::Value, String>, End> {
        p.send(say::FRAME, text)?;
        loop {
            if let Some(a) = say::answer(&self.next(p)?, cmd) {
                return Ok(a);
            }
        }
    }
    /// Only ends when it cannot go on.
    fn talk(&self, p: &Pipe, ask: bool) -> Result<(), End> {
        p.send(say::HELLO, &say::hello(&self.app))?;
        let me = loop {
            if let Some(id) = say::ready(&self.next(p)?) {
                break id;
            }
        };
        let mut keys = match load(&self.app) {
            // Asked to ask: there may be more to allow than last time.
            _ if ask => self.first(p)?,
            Some(k) if k.old(util::now()) => self.renew(k)?,
            Some(k) => k,
            None => return Err(End::For(Line::Off)),
        };
        let may = match self.question(p, "AUTHENTICATE", &say::authenticate(&keys.access))? {
            Ok(v) => May::read(&v),
            Err(_) => {
                // It may have been ended from the other side. Once more with a new one, then it is up to the user.
                keys = self.renew(keys)?;
                May::read(&self.question(p, "AUTHENTICATE", &say::authenticate(&keys.access))?.map_err(|e| End::For(Line::Failed(e)))?)
            }
        };
        *self.mouth.lock().unwrap_or_else(PoisonError::into_inner) = Some(p.mouth.clone());
        self.tell(Said::May(may));
        self.tell(Said::Line(Line::On));
        let mut s = Session::new(me, may);
        let mut out = s.start();
        loop {
            for t in &out {
                p.send(say::FRAME, t)?;
            }
            let (next, news) = s.hear(&self.next(p)?);
            news.into_iter().for_each(|n| self.tell(Said::News(n)));
            out = next;
        }
    }
    fn first(&self, p: &Pipe) -> Result<Keys, End> {
        let failed = |e: String| End::For(Line::Failed(e));
        self.tell(Said::Line(Line::Asking));
        let (secret, sum) = os::challenge().ok_or(End::Lost)?;
        let mut asked = Err(String::new());
        for scopes in say::SCOPES {
            asked = self.question(p, "AUTHORIZE", &say::authorize(&self.app, scopes, &sum))?;
            // A no of the user is a no. Only when Discord does not offer that much, ask for less.
            if !asked.as_ref().is_err_and(|e| say::too_much(e)) {
                break;
            }
        }
        let v = asked.map_err(failed)?;
        let form = Keys::first(&self.app, v["code"].as_str().unwrap_or_default(), &secret);
        let text = web::post(Keys::TOKEN, &form).map_err(|e| failed(e.message()))?;
        self.keep(&text).ok_or_else(|| failed("Discord".into()))
    }
    fn renew(&self, old: Keys) -> Result<Keys, End> {
        match web::post(Keys::TOKEN, &old.again()) {
            Ok(t) => self.keep(&t).ok_or(End::Lost),
            Err(e) if web::refused(&e) => {
                if !self.over() {
                    let _ = std::fs::remove_file(file());
                }
                Err(End::For(Line::Off))
            }
            Err(_) => Err(End::Lost),
        }
    }
    fn keep(&self, text: &str) -> Option<Keys> {
        let k = Keys::read(text, &self.app, util::now())?;
        // Not if it was disconnected while the answer was on its way.
        if self.over() {
            return None;
        }
        save(&k);
        Some(k)
    }
}
