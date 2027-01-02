//! What the file manager does on other threads, and how the answers come back.
use smooth_core::color::Color;
use smooth_core::files::{By, Entry, Place};
use smooth_core::sieve::Kin;
use smooth_platform::about::About;
use smooth_platform::fileop::{self, Done, Job};
use smooth_platform::folder::{self, Habits, Places, Quest};
use smooth_platform::image::Pixels;
use smooth_platform::inner;
use smooth_platform::places;
use smooth_platform::sight::{self, Sight};
use smooth_platform::util::{hwnd, thread};
use std::sync::atomic::{AtomicU64, AtomicUsize, Ordering::SeqCst};
use std::sync::mpsc::Sender;
use std::sync::{Arc, Condvar, Mutex};
use std::time::{Duration, Instant};
use windows::Win32::Foundation::{LPARAM, WPARAM};
use windows::Win32::UI::WindowsAndMessaging::PostMessageW;

pub enum Msg {
    /// The answer to the question with this number.
    Listed(u64, Result<Vec<Entry>, String>),
    Found(u64, Vec<Entry>, bool),
    /// What a closer look has told, and what it was for.
    Looked(u64, Vec<By>, Vec<(String, inner::Look)>),
    /// There may be another drive now, or one less.
    Drives,
    /// Another folder for the gallery.
    Album(String),
    /// Something in the folder is different now.
    Changed(u64),
    Places(Places),
    /// The folders in a folder, for the tree.
    Below(String, Vec<(String, String)>),
    /// New files that can be made: ending and name.
    Kinds(Vec<(String, String)>),
    About(String, About),
    /// What is inside of a file.
    Sight(String, Sight),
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

/// `photos`: where the gallery looks, and whether for one kind alone.
pub fn list(link: &Link, turns: &Arc<AtomicU64>, turn: u64, at: Place, habits: Habits, photos: (Vec<String>, Option<Kin>)) {
    let (link, turns) = (link.clone(), turns.clone());
    // Archives and the network want the kind of thread that windows have.
    fileop::alone(move || {
        let r = match at {
            Place::Folder(p) => folder::list(&p).map_err(|e| e.to_string()),
            Place::Bin => folder::bin().map_err(|e| e.message()),
            Place::Home => places::home().map_err(|e| e.message()),
            Place::Pc => places::pc().map_err(|e| e.message()),
            Place::Net => places::net().map_err(|e| e.message()),
            Place::Gallery => Ok(folder::gallery(&photos.0, photos.1, habits, || turns.load(SeqCst) != turn)),
        };
        link.send(Msg::Listed(
            turn,
            r.map(|mut v| {
                v.retain(|e| habits.shows(e));
                folder::dress(&mut v, habits.endings);
                v
            }),
        ))
    });
}
pub fn search(link: &Link, turns: &Arc<AtomicU64>, turn: u64, quest: Quest) {
    let (link, turns) = (link.clone(), turns.clone());
    // What is in documents and archives is only told to a thread like those with windows.
    fileop::alone(move || {
        if turns.load(SeqCst) != turn {
            return;
        }
        folder::search(&quest, &turns, |mut v, end| {
            folder::dress(&mut v, quest.habits.endings);
            link.send(Msg::Found(turn, v, end))
        })
    });
}
/// Look into these, given by what they are known by and where they are, until something else is asked for.
pub fn look(link: &Link, turns: &Arc<AtomicU64>, turn: u64, v: Vec<(String, String)>, wanted: Vec<By>) {
    let (v, next) = (Arc::new(v), Arc::new(AtomicUsize::new(0)));
    for _ in 0..3.min(v.len()) {
        let (link, turns, v, next, wanted) = (link.clone(), turns.clone(), v.clone(), next.clone(), wanted.clone());
        fileop::alone(move || {
            let (mut some, mut last) = (vec![], Instant::now());
            while turns.load(SeqCst) == turn {
                let Some((key, path)) = v.get(next.fetch_add(1, SeqCst)) else { break };
                some.push((key.clone(), inner::look(path, &wanted)));
                if last.elapsed() > Duration::from_millis(700) {
                    link.send(Msg::Looked(turn, wanted.clone(), std::mem::take(&mut some)));
                    last = Instant::now();
                }
            }
            if !some.is_empty() {
                link.send(Msg::Looked(turn, wanted, some));
            }
        });
    }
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
    /// Of a PDF.
    pub page: Option<u32>,
}
impl PartialEq for Want {
    fn eq(&self, o: &Want) -> bool {
        (&self.key, self.inside, self.px, self.page) == (&o.key, o.inside, o.px, o.page)
    }
}
impl Eq for Want {}
impl std::hash::Hash for Want {
    fn hash<H: std::hash::Hasher>(&self, h: &mut H) {
        (&self.key, self.inside, self.px, self.page).hash(h)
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
                let p = if let Some(n) = w.page {
                    sight::page(&w.from, n, w.px as u32)
                } else if w.inside {
                    folder::thumbnail(&w.from, w.px)
                } else {
                    folder::icon(&w.from, w.px)
                };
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
