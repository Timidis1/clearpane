//! Notifications that other apps show.
use crate::sqlite::Db;
use crate::Post;
use smooth_core::looks::{Asks, Looks};
use smooth_core::toast::{asks, click_named, face, lines, more, session, source, tag_words, Click, Face, More, Press};
use std::collections::HashSet;
use std::ffi::CStr;
use std::fs::File;
use std::path::PathBuf;
use std::sync::mpsc::{channel, RecvTimeoutError, Sender};
use std::time::{Duration, Instant, SystemTime};
use windows::core::*;
use windows::Win32::System::Com::{CoAllowSetForegroundWindow, CoCreateInstance, CLSCTX_LOCAL_SERVER};
use windows::Win32::System::Registry::HKEY_CURRENT_USER;
use windows::Win32::UI::Notifications::{INotificationActivationCallback, NOTIFICATION_USER_INPUT_DATA};
use windows::UI::Notifications::Management::*;
use windows::UI::Notifications::*;

#[derive(Clone, Debug, PartialEq)]
pub struct Note {
    pub id: u32,
    pub app: String,
    pub aumid: String,
    pub title: String,
    pub body: String,
    /// Seconds since 1970, UTC.
    pub at: i64,
    pub face: Option<Face>,
    pub click: Option<Click>,
    /// The website, when a browser passes on what one of them says.
    pub source: Option<String>,
    /// The tray icon it came with, whose program wants to know about a click.
    pub tray: Option<crate::tray::Icon>,
    /// It waits for an answer, which only the banner of Windows can take.
    pub asks: bool,
    /// Buttons and pictures.
    pub more: More,
}
impl Note {
    /// The program, and the website if there is one.
    pub fn whole_sender(&self) -> String {
        self.source.as_ref().map_or_else(|| self.app.clone(), |s| format!("{} · {s}", self.app))
    }
}
#[derive(Clone, Debug, PartialEq)]
pub enum Event {
    /// Windows does not let us read them.
    Denied,
    /// Everything there is, and which of it is new.
    All(Vec<Note>, Vec<u32>),
}
#[derive(Clone, Copy, Debug)]
pub enum Cmd {
    Look,
    Remove(u32),
    Clear,
    /// The end of it. Without this it goes on, even when nobody can ask for anything any more.
    Stop,
}

/// How long to wait before looking again. Windows could tell when something is written to that folder, but does so many
/// seconds late or not at all while it keeps the list open, so somebody has to go and see.
pub(crate) const TURN: Duration = Duration::from_millis(1500);
/// How long after somebody saw a banner to look more often, and how often. Windows may write it down seconds later.
const SOON: (Duration, Duration) = (Duration::from_secs(5), Duration::from_millis(200));

/// Windows counts tenths of a microsecond since 1601.
pub(crate) const SECOND: i64 = 10_000_000;
pub(crate) const EPOCH: i64 = 11_644_473_600;

/// The list that Windows itself keeps.
pub(crate) fn database() -> Option<PathBuf> {
    Some(PathBuf::from(std::env::var_os("LOCALAPPDATA")?).join(r"Microsoft\Windows\Notifications\wpndatabase.db"))
}
pub(crate) type Stamp = (u64, SystemTime);
/// Changes whenever a notification comes or goes, and costs next to nothing to ask for. The time in the
/// folder lags behind, only an open file tells the real one.
pub(crate) fn stamp() -> Option<(Stamp, Option<Stamp>)> {
    let of = |p: PathBuf| {
        let m = File::open(p).ok()?.metadata().ok()?;
        Some((m.len(), m.modified().ok()?))
    };
    let db = database()?;
    // New entries go to a second file first, which is not always there.
    Some((of(db.clone())?, of(db.with_extension("db-wal"))))
}

/// Read them from the list that Windows itself keeps. Asking for it makes Windows write that list anew, many megabytes
/// when it is long, and the official way to the words of a notification brings some builds of Windows 11 down, along with
/// whoever asked, as soon as there are three of them. It also leaves out the pictures. `None` when the list cannot be
/// read or looks different than expected. `known` are those from the last time.
fn read(known: &[Note]) -> Option<Vec<Note>> {
    notes(&Db::open(&database()?)?, crate::util::now(), crate::privacy::boot() as i64, known)
}
fn notes(db: &Db, now: i64, booted: i64, known: &[Note]) -> Option<Vec<Note>> {
    // One that has run out stays there for a while. Some are only good until Windows starts anew.
    const ALL: &CStr = c"SELECT n.Id, n.Payload, h.PrimaryId, n.ArrivalTime, CASE WHEN n.ExpiresOnReboot IN (1, 'TRUE') THEN n.BootId END, n.\"Group\", n.Tag FROM Notification n JOIN NotificationHandler h ON h.RecordId = n.HandlerId WHERE n.Type = 'toast' AND (coalesce(n.ExpiryTime, 0) = 0 OR n.ExpiryTime > ?1)";
    // What the sender gave apart from the text, which then only says `{name}` in that place.
    const VALUES: &CStr = c"SELECT Key, Value FROM NotificationData WHERE NotificationId = ?1";
    let mut out = vec![];
    for row in db.rows(ALL, (now + EPOCH) * SECOND)? {
        let [id, xml, sender, at, boot, group, tag] = <[String; 7]>::try_from(row).ok()?;
        // The clock may have been set a little since then.
        if boot.parse::<i64>().is_ok_and(|b| b != 0 && b.saturating_add(300 * SECOND) < booted) {
            continue;
        }
        let id: u32 = id.parse().ok()?;
        // Without that table there is still the text.
        let values = if xml.contains('{') { db.rows(VALUES, id as i64).unwrap_or_default() } else { vec![] };
        let values: Vec<(String, String)> = values.into_iter().filter_map(|r| <[String; 2]>::try_from(r).ok()).map(|[k, v]| (k, v)).collect();
        let mut lines = lines(&xml, &values);
        let title = if lines.is_empty() { String::new() } else { lines.remove(0) };
        let old = known.iter().find(|n| n.id == id && n.aumid == sender);
        let mut more = more(&xml, &values);
        // Without anybody to tell, a button would do nothing. Finding that out takes a while.
        if more.buttons.iter().any(|b| matches!(b.press, Press::Tell(_))) {
            let heard = old.map_or_else(|| crate::apps::listener(&sender).is_some(), |n| n.more.buttons.iter().any(|b| matches!(b.press, Press::Tell(_))));
            more.buttons.retain(|b| heard || !matches!(b.press, Press::Tell(_)));
        }
        out.push(Note {
            id,
            app: known.iter().find(|n| n.aumid == sender).map_or_else(|| crate::apps::sender_name(&sender), |n| n.app.clone()),
            click: session(&sender, &group).map(Click::Open).or_else(|| click_named(&xml, &tag)),
            aumid: sender,
            title,
            body: lines.join("\n"),
            at: at.parse::<i64>().unwrap_or(0) / SECOND - EPOCH,
            face: face(&xml),
            source: source(&xml, &values),
            asks: asks(&xml),
            more,
            tray: None,
        });
    }
    Some(out)
}
/// The official way, in case the other one stops working.
fn ask(n: &UserNotification) -> Result<Note> {
    // Windows does not say who sent it when the program was not installed as a package.
    let info = n.AppInfo().ok();
    let mut lines = vec![];
    for b in n.Notification()?.Visual()?.Bindings()? {
        for t in b.GetTextElements()? {
            let t = t.Text()?.to_string();
            if !t.trim().is_empty() {
                lines.push(t.trim().to_string());
            }
        }
    }
    let title = if lines.is_empty() { String::new() } else { lines.remove(0) };
    Ok(Note {
        id: n.Id()?,
        app: info.as_ref().and_then(|i| i.DisplayInfo().ok()?.DisplayName().ok()).map(|s| s.to_string()).unwrap_or_default(),
        aumid: info.and_then(|i| i.AppUserModelId().ok()).map(|s| s.to_string()).unwrap_or_default(),
        title,
        body: lines.join("\n"),
        at: n.CreationTime()?.UniversalTime / SECOND - EPOCH,
        face: None,
        click: None,
        source: None,
        // There is no telling, so Windows had better show it.
        asks: true,
        more: More::default(),
        tray: None,
    })
}

/// Tell a program which of its notifications was clicked, so that it can go to the right place, as the banners of Windows
/// do. It is started if it does not run. `false` when it named nobody to tell, or would not know what is meant.
pub fn clicked(aumid: &str, click: &Click) -> bool {
    let Some(class) = crate::apps::listener(aumid) else { return false };
    let words = match click {
        Click::Tell(words) => words.clone(),
        Click::Named(tag) if by_name(&class) => tag_words(tag).unwrap_or_default(),
        _ => return false,
    };
    !words.is_empty() && tell(&class, aumid, &words, &[]).is_ok()
}
/// Tell a program which button was pressed, and what was in the fields.
pub fn pressed(aumid: &str, words: &str, inputs: &[(String, String)]) -> bool {
    crate::apps::listener(aumid).is_some_and(|class| tell(&class, aumid, words, inputs).is_ok())
}
/// Whether this class goes by the names of notifications. Electron writes this about each that it registers.
fn by_name(class: &GUID) -> bool {
    crate::util::reg_text(HKEY_CURRENT_USER, &format!(r"Software\Classes\CLSID\{{{class:?}}}"), "").is_some_and(|name| name == "Electron Notification Activator")
}
fn tell(class: &GUID, aumid: &str, words: &str, inputs: &[(String, String)]) -> Result<()> {
    unsafe {
        let who: INotificationActivationCallback = CoCreateInstance(class, None, CLSCTX_LOCAL_SERVER)?;
        // It may come to the front.
        let _ = CoAllowSetForegroundWindow(&who, None);
        let kept: Vec<_> = inputs.iter().map(|(k, v)| (HSTRING::from(k), HSTRING::from(v))).collect();
        let data: Vec<_> = kept.iter().map(|(k, v)| NOTIFICATION_USER_INPUT_DATA { Key: PCWSTR(k.as_ptr()), Value: PCWSTR(v.as_ptr()) }).collect();
        who.Activate(&HSTRING::from(aumid), &HSTRING::from(words), &data)
    }
}

const SENDERS: &str = r"Software\Microsoft\Windows\CurrentVersion\Notifications\Settings";
/// What Windows lets one app do.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Leave {
    /// Any of it at all.
    All,
    Banner,
    Listed,
    /// What it says is also there to read while the computer is locked.
    Locked,
    Sound,
}
#[derive(Clone, Debug, PartialEq)]
pub struct Talker {
    pub aumid: String,
    pub name: String,
    pub leave: [bool; 5],
}
impl Leave {
    pub const ALL: [Leave; 5] = [Leave::All, Leave::Banner, Leave::Listed, Leave::Locked, Leave::Sound];
    fn name(self) -> &'static str {
        match self {
            Leave::All => "Enabled",
            Leave::Banner => "ShowBanner",
            Leave::Listed => "ShowInActionCenter",
            Leave::Locked => "AllowContentAboveLock",
            Leave::Sound => "SoundFile",
        }
    }
    fn given(self, path: &str) -> bool {
        match self {
            // The name of a file. An empty one is silence.
            Leave::Sound => crate::util::reg_text(HKEY_CURRENT_USER, path, self.name()).is_none_or(|f| !f.is_empty()),
            _ => crate::util::reg_u32(HKEY_CURRENT_USER, path, self.name()) != Some(0),
        }
    }
    /// Whether Windows lets that app do this.
    pub fn allows(self, aumid: &str) -> bool {
        aumid.is_empty() || self.given(&format!(r"{SENDERS}\{aumid}"))
    }
    pub fn set(self, aumid: &str, on: bool) -> bool {
        use crate::util::*;
        if aumid.is_empty() || aumid.contains('\\') && !reg_keys(HKEY_CURRENT_USER, SENDERS).iter().any(|k| k == aumid) {
            return false;
        }
        let path = format!(r"{SENDERS}\{aumid}");
        if on {
            // Without a word about it everything is allowed.
            reg_delete(HKEY_CURRENT_USER, &path, self.name());
            return self.given(&path);
        }
        match self {
            Leave::Sound => reg_set_text(HKEY_CURRENT_USER, &path, self.name(), "").is_ok(),
            _ => reg_set_u32(HKEY_CURRENT_USER, &path, self.name(), 0).is_ok(),
        }
    }
}
/// Everybody who ever sent one, the last one first. Slow: asks for every name.
pub fn talkers() -> Vec<Talker> {
    let mut all: Vec<(u64, Talker)> = crate::util::reg_keys(HKEY_CURRENT_USER, SENDERS)
        .into_iter()
        .filter_map(|aumid| {
            let path = format!(r"{SENDERS}\{aumid}");
            let at = crate::util::reg_bytes(HKEY_CURRENT_USER, &path, "LastNotificationAddedTime")?;
            let at = u64::from_le_bytes(at.get(..8)?.try_into().ok()?);
            let name = crate::apps::sender_name(&aumid);
            (!name.is_empty()).then(|| (at, Talker { leave: Leave::ALL.map(|l| l.given(&path)), name, aumid }))
        })
        .collect();
    all.sort_by_key(|t| std::cmp::Reverse(t.0));
    all.into_iter().map(|t| t.1).collect()
}

/// Removing or clearing a notification through the listener does not always take: Windows keeps handing
/// the same ones back, so they would reappear. We remember the ids the user got rid of and leave them out
/// until Windows drops them for good. `present` are the ids it lists now.
fn still_gone(gone: &mut HashSet<u32>, present: &[u32]) {
    // Once Windows forgets one, so do we, so a later notification may reuse its id.
    gone.retain(|id| present.contains(id));
}

pub fn start(post: Post<Event>) -> Sender<Cmd> {
    let (tx, rx) = channel();
    let _ = tx.send(Cmd::Look);
    crate::util::thread("notifications", move || {
        let Ok(l) = UserNotificationListener::Current() else { return post(Event::Denied) };
        let allowed = |s: Result<UserNotificationListenerAccessStatus>| s.is_ok_and(|s| s == UserNotificationListenerAccessStatus::Allowed);
        let mut denied = !allowed(l.GetAccessStatus()) && !allowed(l.RequestAccessAsync().and_then(|a| a.join()));
        if denied {
            post(Event::Denied);
        }
        let mut last: Vec<Note> = vec![];
        // Since when it cannot be read, and when to ask Windows instead.
        let (mut late, mut asks): (Option<Instant>, _) = (None, Asks::default());
        let mut seen: Option<HashSet<u32>> = None;
        // The ones the user removed or cleared, kept out until Windows stops listing them.
        let mut gone: HashSet<u32> = HashSet::new();
        let mut looks = Looks::default();
        // When something was last said to be coming.
        let mut told: Option<Instant> = None;
        loop {
            // The change event only works for packaged apps, so see whether something was written. Now and then look
            // anyway: some run out.
            let turn = if told.is_some_and(|t| t.elapsed() < SOON.0) { SOON.1 } else { TURN };
            match rx.recv_timeout(turn) {
                Ok(Cmd::Remove(id)) => {
                    let _ = l.RemoveNotification(id);
                    gone.insert(id);
                    looks.again();
                }
                Ok(Cmd::Clear) => {
                    // `ClearNotifications` finds nothing unless the program was installed as a package.
                    for n in &last {
                        let _ = l.RemoveNotification(n.id);
                        gone.insert(n.id);
                    }
                    looks.again();
                }
                Ok(Cmd::Look) => {
                    told = Some(Instant::now());
                    looks.again();
                }
                Err(RecvTimeoutError::Timeout) => {}
                Ok(Cmd::Stop) | Err(_) => break,
            }
            // Before the look: what is written during it counts for the next one.
            if !looks.due(stamp()) {
                continue;
            }
            let access = l.GetAccessStatus();
            if !allowed(access.clone()) {
                // It can be taken back at any time. No answer is not a no.
                if access.is_ok() && !std::mem::replace(&mut denied, true) {
                    post(Event::Denied);
                }
                looks.again();
                continue;
            }
            let (ids, mut now): (Vec<u32>, Vec<Note>) = match read(&last) {
                Some(v) => {
                    late = None;
                    (v.iter().map(|n| n.id).collect(), v)
                }
                // Windows may be busy with it.
                None if late.get_or_insert_with(Instant::now).elapsed() < 5 * TURN => {
                    looks.again();
                    continue;
                }
                None => {
                    let mark = stamp();
                    if asks.due(mark, Instant::now()) {
                        let list = l.GetNotificationsAsync(NotificationKinds::Toast).and_then(|a| a.join());
                        asks.asked(Instant::now(), list.is_ok());
                        // To see how it was left.
                        looks.again();
                        let Ok(list) = list else { continue };
                        ((&list).into_iter().filter_map(|n| n.Id().ok()).collect(), list.into_iter().filter_map(|n| ask(&n).ok()).collect())
                    } else if seen.is_some() {
                        if !asks.knows(&mark) {
                            looks.again();
                        }
                        // Still the same, except for what the user got rid of.
                        (last.iter().map(|n| n.id).chain(gone.iter().copied()).collect(), last.clone())
                    } else {
                        looks.again();
                        continue;
                    }
                }
            };
            still_gone(&mut gone, &ids);
            now.retain(|n| !n.title.is_empty() || !n.body.is_empty());
            // Leave out the ones the user got rid of, so a closed panel stays cleared.
            now.retain(|n| !gone.contains(&n.id));
            now.sort_by_key(|n| std::cmp::Reverse((n.at, n.id)));
            let ids: HashSet<u32> = now.iter().map(|n| n.id).collect();
            // What was there before we started is not news.
            let mut new: Vec<u32> = seen.as_ref().map_or(vec![], |s| ids.difference(s).copied().collect());
            // One that has come again under the same number is, though.
            new.extend(now.iter().filter(|n| last.iter().any(|o| o.id == n.id && o.at < n.at)).map(|n| n.id).filter(|id| !new.contains(id)).collect::<Vec<_>>());
            seen = Some(ids);
            // Even if there is nothing, now that it may be read.
            if std::mem::take(&mut denied) || now != last {
                last = now.clone();
                post(Event::All(now, new));
            }
        }
    });
    tx
}

#[cfg(test)]
mod tests {
    use super::*;
    use windows::Win32::System::Com::*;
    use windows::Win32::UI::Notifications::*;

    /// Stands for a program that listens to clicks.
    #[implement(INotificationActivationCallback)]
    struct Ear(std::sync::mpsc::Sender<(String, String)>);
    impl INotificationActivationCallback_Impl for Ear_Impl {
        fn Activate(&self, app: &PCWSTR, words: &PCWSTR, _: *const NOTIFICATION_USER_INPUT_DATA, _: u32) -> Result<()> {
            let _ = unsafe { self.0.send((app.to_string()?, words.to_string()?)) };
            Ok(())
        }
    }
    #[implement(IClassFactory)]
    struct Door(INotificationActivationCallback);
    impl IClassFactory_Impl for Door_Impl {
        fn CreateInstance(&self, _: Ref<IUnknown>, iid: *const GUID, out: *mut *mut std::ffi::c_void) -> Result<()> {
            unsafe { self.0.query(iid, out).ok() }
        }
        fn LockServer(&self, _: BOOL) -> Result<()> {
            Ok(())
        }
    }
    #[test]
    fn the_program_hears_of_a_click() {
        let class = GUID::from_u128(0x3f0c1a52_7d6e_4b1c_9a57_52c1d90e6b11 ^ std::process::id() as u128);
        let (tx, rx) = channel();
        unsafe {
            let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
            assert!(tell(&class, "Some.App", "a", &[]).is_err(), "nobody listens yet");
            let door: IClassFactory = Door(Ear(tx).into()).into();
            let open = CoRegisterClassObject(&class, &door, CLSCTX_LOCAL_SERVER, REGCLS_MULTIPLEUSE).unwrap();
            tell(&class, "Some.App", "action=open&chat=7", &[]).unwrap();
            CoRevokeClassObject(open).unwrap();
        }
        assert_eq!(rx.try_recv().unwrap(), ("Some.App".to_string(), "action=open&chat=7".to_string()));
    }
    #[test]
    fn only_current_toasts_are_read() {
        let db = Db::open(std::path::Path::new(":memory:")).unwrap();
        assert!(notes(&db, 0, 0, &[]).is_none(), "a list that looks different is not an empty one");
        for sql in [
            c"CREATE TEMP TABLE NotificationHandler (RecordId, PrimaryId)",
            c"CREATE TEMP TABLE Notification (Id, HandlerId, Type, Payload, ExpiryTime, ArrivalTime, ExpiresOnReboot, BootId, \"Group\", Tag)",
            c"INSERT INTO NotificationHandler VALUES (1, 'Some.App')",
            c"INSERT INTO Notification SELECT column1, 1, column2, '<toast><visual><binding><text>Hi</text><text>there</text></binding></visual></toast>', (column3 + 11644473600) * 10000000, (900 + 11644473600) * 10000000, column4, column5 * 10000000, NULL, NULL
              FROM (VALUES (1, 'toast', 1001, 0, 100), (2, 'toast', 1000, 0, 500), (3, 'toast', -11644473600, 1, 500), (4, 'toast', NULL, 'TRUE', 0), (5, 'badge', 1001, 0, 500),
                            (6, 'toast', NULL, 1, 100), (7, 'toast', NULL, 'TRUE', 100), (8, 'toast', NULL, 1, 450))",
        ] {
            db.rows(sql, 0).unwrap();
        }
        let known = Note {
            id: 9,
            app: "Some app".into(),
            aumid: "Some.App".into(),
            title: String::new(),
            body: String::new(),
            at: 0,
            face: None,
            click: None,
            source: None,
            tray: None,
            asks: false,
            more: More::default(),
        };
        let all = notes(&db, 1000, 500 * SECOND, std::slice::from_ref(&known)).unwrap();
        assert_eq!(all.iter().map(|n| n.id).collect::<Vec<_>>(), [1, 3, 4, 8], "2 has run out, 5 is no toast, 6 and 7 are from before the restart");
        assert_eq!(all[0], Note { id: 1, title: "Hi".into(), body: "there".into(), at: 900, ..known });
        for sql in [
            c"CREATE TEMP TABLE NotificationData (NotificationId, Key, Value)",
            c"INSERT INTO NotificationData VALUES (1, 'who', 'Jan'), (3, 'who', 'Ola')",
            c"UPDATE Notification SET Payload = replace(Payload, 'Hi', '{who}')",
        ] {
            db.rows(sql, 0).unwrap();
        }
        let all = notes(&db, 1000, 500 * SECOND, &[]).unwrap();
        assert_eq!(all.iter().map(|n| n.title.as_str()).collect::<Vec<_>>(), ["Jan", "Ola", "{who}", "{who}"]);
    }

    #[test]
    fn cleared_notifications_stay_gone_until_windows_drops_them() {
        // The user cleared while 1, 2 and 3 were listed.
        let mut gone = HashSet::from([1, 2, 3]);
        // Windows keeps handing the same ones back: still left out, so the reopened panel is empty.
        still_gone(&mut gone, &[3, 2, 1]);
        assert_eq!(gone, HashSet::from([1, 2, 3]));
        // Windows finally drops 2: forgotten, the other two stay out.
        still_gone(&mut gone, &[1, 3]);
        assert_eq!(gone, HashSet::from([1, 3]));
        // A genuinely new notification is not held back.
        still_gone(&mut gone, &[1, 3, 4]);
        assert!(!gone.contains(&4));
        // Once they all leave, nothing is remembered and an id may be reused.
        still_gone(&mut gone, &[]);
        assert!(gone.is_empty());
    }

    #[test]
    fn one_removed_notification_does_not_come_back() {
        // The user dismissed 7 while 7 and 8 were listed.
        let mut gone = HashSet::from([7]);
        still_gone(&mut gone, &[7, 8]);
        assert!(gone.contains(&7), "held back while Windows still lists it");
        still_gone(&mut gone, &[8]);
        assert!(gone.is_empty(), "forgotten once Windows drops it");
    }
}
