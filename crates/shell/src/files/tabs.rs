//! Several folders in one window, and the tree of folders at the side.
use super::menu::Item;
use super::work::Msg;
use super::{glyph, new_window, Act, App, Hover};
use crate::ui::g;
use smooth_core::files::{Chosen, Entry, Place, Sheet, Trail};
use smooth_core::i18n::tr;
use smooth_platform::{folder, places, util};

/// What a tab was like when another one came to the front.
#[derive(Clone)]
pub struct Tab {
    pub trail: Trail,
    pub title: Option<String>,
    entries: Vec<Entry>,
    chosen: Chosen,
    found: Option<String>,
    sieve: smooth_core::sieve::Sieve,
    scroll: f32,
}
impl Tab {
    pub fn new(at: Place) -> Tab {
        let title = Some(folder::title(at.path())).filter(|t| !t.is_empty());
        Tab { trail: Trail::new(at), title, entries: vec![], chosen: Chosen::default(), found: None, sieve: Default::default(), scroll: 0.0 }
    }
}
/// More would not find room, not even without their names.
const MOST: usize = 24;

impl App {
    pub fn tab_title(&self, n: usize) -> String {
        let (trail, title) = if n == self.tab { (&self.trail, &self.title) } else { (&self.tabs[n].trail, &self.tabs[n].title) };
        title.clone().unwrap_or_else(|| smooth_core::files::last(trail.here().path()).into())
    }
    pub fn tab_place(&self, n: usize) -> &Place {
        if n == self.tab {
            self.trail.here()
        } else {
            self.tabs[n].trail.here()
        }
    }
    /// `front`: it is looked at right away.
    pub fn new_tab(&mut self, at: Place, front: bool) {
        if self.tabs.len() >= MOST {
            return new_window(at.path());
        }
        let n = self.tab + 1;
        self.tabs.insert(n, Tab::new(at));
        if front {
            self.switch(n);
        } else {
            self.relay();
        }
    }
    fn stash(&mut self) {
        self.tabs[self.tab] = Tab {
            trail: self.trail.clone(),
            title: self.title.clone(),
            entries: std::mem::take(&mut self.entries),
            chosen: std::mem::take(&mut self.chosen),
            found: self.found.take(),
            sieve: self.sieve,
            scroll: self.scroll.target(),
        };
    }
    pub fn switch(&mut self, n: usize) {
        if n == self.tab || n >= self.tabs.len() {
            return;
        }
        self.stop_edit(true);
        self.stash();
        self.tab = n;
        self.take_up();
    }
    /// Show the tab that is now the one in front.
    fn take_up(&mut self) {
        self.dismiss_menu();
        let t = self.tabs[self.tab].clone();
        self.trail = t.trail;
        (self.hover, self.focus, self.over) = (Hover::None, None, None);
        self.want.clear();
        self.sheet = Sheet::default();
        // The way it was, until it is known whether it still is.
        self.arrive();
        (self.title, self.entries, self.chosen) = (t.title.or(self.title.take()), t.entries, t.chosen);
        if t.found.is_some() {
            // What was found stays; the list that is on its way is not wanted.
            self.looked_for = t.found.clone().map(|q| (q, t.sieve));
            (self.found, self.sieve) = (t.found, t.sieve);
            self.busy = false;
            self.turn += 1;
            self.turns.store(self.turn, std::sync::atomic::Ordering::SeqCst);
        }
        self.scroll.set(0.0);
        self.widths.borrow_mut().clear();
        self.relay();
        self.scroll_to(t.scroll, false);
    }
    pub fn close_tab(&mut self, n: usize) {
        if self.tabs.len() < 2 {
            self.quit = true;
            return;
        }
        if n >= self.tabs.len() {
            return;
        }
        if n == self.tab {
            self.stop_edit(true);
            self.tabs.remove(n);
            self.tab = n.min(self.tabs.len() - 1);
            self.take_up();
        } else {
            self.tabs.remove(n);
            self.tab -= (n < self.tab) as usize;
            self.relay();
        }
    }
    pub fn close_others(&mut self, n: usize) {
        self.switch(n);
        self.tabs = vec![self.tabs[self.tab].clone()];
        self.tab = 0;
        self.relay();
    }
    /// One tab takes the place of another while it is pulled along.
    pub fn swap_tabs(&mut self, a: usize, b: usize) {
        self.tabs.swap(a, b);
        self.tab = match self.tab {
            t if t == a => b,
            t if t == b => a,
            t => t,
        };
        self.relay();
    }
    pub fn tab_menu(&mut self, n: usize, at: (i32, i32)) {
        let mut m = vec![
            Item::row(g::ADD, tr("New tab"), "Ctrl+T", Act::NewTab),
            Item::row(glyph::NEW_WINDOW, tr("Open in new window"), "", Act::Window(self.tab_place(n).clone())),
            Item::Line,
            Item::row(g::CLOSE, tr("Close tab"), if n == self.tab { "Ctrl+W" } else { "" }, Act::CloseTab(n)),
        ];
        if self.tabs.len() > 1 {
            m.push(Item::row(g::CLOSE, tr("Close other tabs"), "", Act::CloseOthers(n)));
        }
        self.open_menu(m, Some(at), false);
    }

    // ---- The tree

    pub fn unfold(&mut self, path: String) {
        let key = path.to_lowercase();
        if self.tree.remove(&key).is_some() {
            return self.relay();
        }
        let link = self.link.clone();
        let habits = self.habits;
        util::thread("tree", move || {
            let v = places::below(&path, habits);
            link.send(Msg::Below(path.to_lowercase(), v));
        });
    }
    /// Everything at the side, from top to bottom: what it is, its name, how deep it is, and whether something can be unfolded below
    /// it. `None` is a space.
    pub fn side(&self) -> Vec<Option<(Place, String, usize, bool)>> {
        let p = &self.places;
        let mut v = vec![Some((Place::Home, p.home_name.clone(), 0, false)), Some((Place::Gallery, p.gallery.clone(), 0, false)), None];
        v.extend(p.home.iter().map(|(p, n)| Some((Place::Folder(p.clone()), n.clone(), 0, false))));
        v.push(None);
        v.push(Some((Place::Pc, p.pc.clone(), 0, false)));
        for (p, n) in &p.disks {
            self.branch(&mut v, p, n, 0);
        }
        v.push(None);
        v.push(Some((Place::Net, p.net.clone(), 0, false)));
        v.push(Some((Place::Bin, p.bin.clone(), 0, false)));
        if self.picker.is_some() {
            // Nothing in it can be given to a program.
            v.pop();
        }
        // The names come a moment after the window.
        v.retain(|x| x.as_ref().is_none_or(|x| !x.1.is_empty()));
        v
    }
    fn branch(&self, v: &mut Vec<Option<(Place, String, usize, bool)>>, path: &str, name: &str, deep: usize) {
        v.push(Some((Place::Folder(path.into()), name.into(), deep, true)));
        for (p, n) in self.tree.get(&path.to_lowercase()).into_iter().flatten() {
            self.branch(v, p, n, deep + 1);
        }
    }
}
