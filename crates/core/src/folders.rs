//! Folders of apps on the bar. What is in one is pinned, so it stays when the app is closed.
use crate::start::{Folder, Tile};
use crate::tasks::Task;
use serde::{Deserialize, Serialize};
use std::collections::HashSet;

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(transparent)]
pub struct Folders(pub Vec<Folder>);

/// What the button of a folder is called where those of apps go by the id of the app.
pub fn key(id: u32) -> String {
    format!("folder:{id}")
}
pub fn of_key(key: &str) -> Option<u32> {
    key.strip_prefix("folder:")?.parse().ok()
}

impl Folders {
    pub fn get(&self, id: u32) -> Option<&Folder> {
        self.0.iter().find(|f| f.id == id)
    }
    fn get_mut(&mut self, id: u32) -> Option<&mut Folder> {
        self.0.iter_mut().find(|f| f.id == id)
    }
    /// The folder an app is in.
    pub fn with(&self, app: &str) -> Option<&Folder> {
        self.0.iter().find(|f| f.apps.iter().any(|a| a == app))
    }

    /// Put an app into a folder, or into a new one together with another app. That one comes first in it.
    pub fn group(&mut self, app: &str, onto: &Tile, name: &str) -> bool {
        match onto {
            Tile::Folder(id) => {
                if self.get(*id).is_none_or(|f| f.apps.iter().any(|a| a == app)) {
                    return false;
                }
                self.leave(app);
                self.get_mut(*id).unwrap().apps.push(app.into());
            }
            Tile::App(other) => {
                if other == app {
                    return false;
                }
                self.leave(app);
                self.leave(other);
                let id = (1..).find(|id| self.get(*id).is_none()).unwrap();
                let name = self.free_name(name);
                self.0.push(Folder { id, name, apps: vec![other.clone(), app.into()] });
            }
        }
        self.dissolve();
        true
    }
    pub fn take_out(&mut self, app: &str) -> bool {
        let there = self.with(app).is_some();
        self.leave(app);
        self.dissolve();
        there
    }
    pub fn rename(&mut self, id: u32, name: &str) {
        if let Some(f) = self.get_mut(id).filter(|_| !name.trim().is_empty()) {
            f.name = name.trim().into();
        }
    }
    pub fn ungroup(&mut self, id: u32) {
        self.0.retain(|f| f.id != id);
    }
    /// `now` is a new order for those of a folder that can be seen.
    pub fn arrange(&mut self, id: u32, now: &[String]) {
        if let Some(f) = self.get_mut(id) {
            f.apps = crate::layout::reorder(&f.apps, now);
        }
    }
    pub fn mend(&mut self, mut resolve: impl FnMut(&str) -> String) {
        for a in self.0.iter_mut().flat_map(|f| &mut f.apps) {
            *a = resolve(a);
        }
    }
    /// Every app in one folder at most, and only as long as it is pinned.
    pub fn repair(&mut self, pins: &[String]) {
        let (mut apps, mut ids) = (HashSet::new(), HashSet::new());
        for f in &mut self.0 {
            if !ids.insert(f.id) {
                f.id = (1..).find(|id| ids.insert(*id)).unwrap();
            }
            f.apps.retain(|a| pins.contains(a) && apps.insert(a.clone()));
        }
        self.dissolve();
    }

    fn leave(&mut self, app: &str) {
        for f in &mut self.0 {
            f.apps.retain(|a| a != app);
        }
    }
    /// A folder with a single app in it is only in the way.
    fn dissolve(&mut self) {
        self.0.retain(|f| f.apps.len() > 1);
    }
    fn free_name(&self, base: &str) -> String {
        let taken = |n: &str| self.0.iter().any(|f| f.name == n);
        std::iter::once(base.to_string()).chain((2..).map(|i| format!("{base} ({i})"))).find(|n| !taken(n)).unwrap()
    }
}

/// The buttons of the bar with one for each folder, where the first of its apps was. It has the windows of all of them.
pub fn fold(tasks: Vec<Task>, folders: &Folders) -> Vec<Task> {
    let mut out: Vec<Task> = vec![];
    for t in tasks {
        let Some(id) = folders.with(&t.id).map(|f| key(f.id)) else {
            out.push(t);
            continue;
        };
        match out.iter_mut().find(|o| o.id == id) {
            Some(o) => o.windows.extend(t.windows),
            None => out.push(Task { id, windows: t.windows, pinned: true }),
        }
    }
    out
}

/// Move some apps right before or behind others. All of them have to be in the arrangement.
pub fn shift(order: &mut Vec<String>, moving: &[String], beside: &[String], behind: bool) -> bool {
    let is = |v: &[String], o: &String| v.contains(o);
    if moving.iter().any(|m| is(beside, m)) || !order.iter().any(|o| is(moving, o)) || !order.iter().any(|o| is(beside, o)) {
        return false;
    }
    let (held, mut rest): (Vec<_>, Vec<_>) = std::mem::take(order).into_iter().partition(|o| is(moving, o));
    let at = if behind { rest.iter().rposition(|o| is(beside, o)).map(|i| i + 1) } else { rest.iter().position(|o| is(beside, o)) };
    let at = at.unwrap_or(rest.len());
    rest.splice(at..at, held);
    *order = rest;
    true
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ids(s: &str) -> Vec<String> {
        s.split(' ').map(str::to_string).collect()
    }
    fn app(s: &str) -> Tile {
        Tile::App(s.into())
    }

    #[test]
    fn apps_go_into_folders_and_out_again() {
        let mut f = Folders::default();
        assert!(f.group("b", &app("a"), "New folder") && !f.group("a", &app("a"), "New folder"));
        assert_eq!((f.0[0].id, f.0[0].name.as_str(), &f.0[0].apps), (1, "New folder", &ids("a b")));
        assert!(f.group("c", &Tile::Folder(1), "") && !f.group("c", &Tile::Folder(1), "") && !f.group("c", &Tile::Folder(9), ""));
        assert!(f.group("e", &app("d"), "New folder"));
        assert_eq!(f.0[1].name, "New folder (2)");
        f.rename(2, "  Games ");
        f.rename(2, "  ");
        assert_eq!(f.get(2).unwrap().name, "Games");
        // From one into the other, and what is left alone is no folder any more.
        assert!(f.group("e", &Tile::Folder(1), ""));
        assert!(f.get(2).is_none() && f.with("d").is_none() && f.get(1).unwrap().apps == ids("a b c e"));
        f.arrange(1, &ids("c a"));
        assert_eq!(f.0[0].apps, ids("c b a e"));
        assert!(f.take_out("b") && !f.take_out("b"));
        f.ungroup(1);
        assert_eq!(f, Folders::default());
    }

    #[test]
    fn only_what_is_pinned_is_in_a_folder_and_only_once() {
        let folder = |id, apps: &str| Folder { id, name: "x".into(), apps: ids(apps) };
        let mut f = Folders(vec![folder(1, "a b gone"), folder(1, "b c d"), folder(3, "e gone")]);
        f.repair(&ids("a b c d e"));
        assert_eq!(f.0, [folder(1, "a b"), folder(2, "c d")]);
        f.repair(&[]);
        assert!(f.0.is_empty());
    }

    #[test]
    fn a_folder_is_one_button_with_all_windows() {
        let task = |id: &str, w: &[isize]| Task { id: id.into(), windows: w.to_vec(), pinned: true };
        let mut f = Folders::default();
        f.group("d", &app("b"), "x");
        let all = fold(vec![task("a", &[1]), task("b", &[2]), task("c", &[]), task("d", &[3, 4])], &f);
        assert_eq!(all, [task("a", &[1]), task("folder:1", &[2, 3, 4]), task("c", &[])]);
        assert_eq!((of_key("folder:12"), of_key("folder:x"), of_key("app")), (Some(12), None, None));
    }

    #[test]
    fn a_folder_moves_along_the_bar_with_all_that_is_in_it() {
        let mut o = ids("a b c d e");
        assert!(shift(&mut o, &ids("b d"), &ids("e"), true));
        assert_eq!(o, ids("a c e b d"));
        assert!(shift(&mut o, &ids("e"), &ids("a"), false));
        assert_eq!(o, ids("e a c b d"));
        assert!(shift(&mut o, &ids("a"), &ids("b d"), true));
        assert_eq!(o, ids("e c b d a"));
        assert!(!shift(&mut o, &ids("new"), &ids("a"), true) && !shift(&mut o, &ids("a"), &ids("a"), true));
        assert_eq!(o, ids("e c b d a"));
    }
}
