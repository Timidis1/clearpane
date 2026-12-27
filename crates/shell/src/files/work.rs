//! What the file manager does on other threads, and how the answers come back.
use smooth_core::color::Color;
use smooth_core::files::{Entry, Place};
use smooth_platform::about::About;
use smooth_platform::fileop::{self, Done, Job};
use smooth_platform::folder::{self, Places};
use smooth_platform::image::Pixels;
use smooth_platform::places;
use smooth_platform::util::{hwnd, thread};
use std::sync::atomic::AtomicU64;
use std::sync::mpsc::Sender;
use std::sync::{Arc, Condvar, Mutex};
use windows::Win32::Foundation::{LPARAM, WPARAM};
use windows::Win32::UI::WindowsAndMessaging::PostMessageW;

pub enum Msg {
    /// The answer to the question with this number.
    Listed(u64, Result<Vec<Entry>, String>),
    Found(u64, Vec<Entry>, bool),
    /// Something in the folder is different now.
    Changed(u64),
    Places(Places),
    /// The folders in a folder, for the tree.
    Below(String, Vec<(String, String)>),
    /// New files that can be made: ending and name.
    Kinds(Vec<(String, String)>),
    About(String, About),
    /// How far an archive is, and then what came of it.
    Packing(f32),
    Packed(Result<String, String>),
    Picture(Want, Option<Pixels>),
    Done(Job, Done, super::Way),
    Accent(Color),
    /// A folder was chosen to move these to.
    MoveTo(Vec<String>, String),
    /// What other programs add to the menu, by the number of the question.
    Extras(u64, Option<Vec<smooth_core::extras::Page>>),
    /// A shortcut led to a folder.
    Went(String),
    Error(String),
    /// Our own drag is over.
    Dragged,
}

#[derive(Clone)]
pub struct Link {
    tx: Sender<Msg>,
    win: isize,
}
impl Link {
    pub fn new(tx: Sender<Msg>, win: isize) -> Link {
        Link { tx, win }
    }
    pub fn send(&self, m: Msg) {
        let _ = self.tx.send(m);
        unsafe {
            let _ = PostMessageW(Some(hwnd(self.win)), crate::win::WAKE, WPARAM(0), LPARAM(0));
        }
    }
}

/// `endings`: files keep the end of their names.
pub fn list(link: &Link, turn: u64, at: Place, hidden: bool, endings: bool) {
    let link = link.clone();
    // Archives and the network want the kind of thread that windows have.
    fileop::alone(move || {
        let r = match at {
            Place::Folder(p) => folder::list(&p).map_err(|e| e.to_string()),
            Place::Bin => folder::bin().map_err(|e| e.message()),
            Place::Home => places::home().map_err(|e| e.message()),
            Place::Pc => places::pc().map_err(|e| e.message()),
            Place::Net => places::net().map_err(|e| e.message()),
        };
        link.send(Msg::Listed(
            turn,
            r.map(|mut v| {
                v.retain(|e| hidden || !e.hidden);
                folder::dress(&mut v, endings);
                v
            }),
        ))
    });
}
pub fn search(link: &Link, turns: &Arc<AtomicU64>, turn: u64, dirs: Vec<String>, query: String, hidden: bool, endings: bool) {
    let (link, turns) = (link.clone(), turns.clone());
    thread("search", move || {
        folder::search(&dirs, &query, hidden, &turns, |mut v, end| {
            folder::dress(&mut v, endings);
            link.send(Msg::Found(turn, v, end))
        })
    });
}

/// A picture somebody wants to see.
#[derive(Clone, Debug)]
pub struct Want {
    /// A path, or `*.txt` for what everything of a kind has in common.
    pub key: String,
    /// The file to take it from. For a kind any will do.
    pub from: String,
    /// What is in the file, not what it looks like among others.
    pub inside: bool,
    pub px: i32,
}
impl PartialEq for Want {
    fn eq(&self, o: &Want) -> bool {
        (&self.key, self.inside, self.px) == (&o.key, o.inside, o.px)
    }
}
impl Eq for Want {}
impl std::hash::Hash for Want {
    fn hash<H: std::hash::Hasher>(&self, h: &mut H) {
        (&self.key, self.inside, self.px).hash(h)
    }
}
/// Fetches pictures on a few threads, always the ones asked for last.
pub struct Pool(Arc<(Mutex<Vec<Want>>, Condvar)>);
impl Pool {
    pub fn new(link: &Link) -> Pool {
        let shared: Arc<(Mutex<Vec<Want>>, Condvar)> = Default::default();
        for _ in 0..3 {
            let (shared, link) = (shared.clone(), link.clone());
            thread("pictures", move || loop {
                let (list, wake) = &*shared;
                let mut l = list.lock().unwrap_or_else(|e| e.into_inner());
                let w = loop {
                    match l.pop() {
                        Some(w) => break w,
                        None => l = wake.wait(l).unwrap_or_else(|e| e.into_inner()),
                    }
                };
                drop(l);
                let p = if w.inside { folder::thumbnail(&w.from, w.px) } else { folder::icon(&w.from, w.px) };
                link.send(Msg::Picture(w, p));
            });
        }
        Pool(shared)
    }
    /// Forget what was asked for before; the first of these is the most urgent.
    pub fn ask(&self, mut v: Vec<Want>) {
        v.reverse();
        *self.0 .0.lock().unwrap_or_else(|e| e.into_inner()) = v;
        self.0 .1.notify_all();
    }
}
