//! Where screens stand next to each other, in pixels. The main one is at 0, 0.

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Spot {
    pub x: i32,
    pub y: i32,
    pub w: i32,
    pub h: i32,
}
impl Spot {
    fn right(self) -> i32 {
        self.x + self.w
    }
    fn bottom(self) -> i32 {
        self.y + self.h
    }
    pub fn covers(self, o: Spot) -> bool {
        self.x < o.right() && o.x < self.right() && self.y < o.bottom() && o.y < self.bottom()
    }
    /// They share a piece of an edge, so the pointer gets from one to the other.
    pub fn touches(self, o: Spot) -> bool {
        let beside = self.right() == o.x || o.right() == self.x;
        let above = self.bottom() == o.y || o.bottom() == self.y;
        beside && self.y < o.bottom() && o.y < self.bottom() || above && self.x < o.right() && o.x < self.right()
    }
    fn at(self, x: i32, y: i32) -> Spot {
        Spot { x, y, ..self }
    }
    fn far(self, o: Spot) -> i64 {
        let (x, y) = ((self.x - o.x) as i64, (self.y - o.y) as i64);
        x * x + y * y
    }
}

/// The free place at the edge of `others` that is nearest to where `s` was dropped. Edges that nearly line up do.
fn dock(s: Spot, others: &[Spot]) -> Spot {
    let snap = |v: i32, lines: [i32; 3], near: i32| lines.into_iter().filter(|l| (l - v).abs() <= near).min_by_key(|l| (l - v).abs()).unwrap_or(v);
    // How much of the edge the two share at least.
    let share = |a: i32, b: i32| (a.min(b) / 6).max(1);
    let mut all = vec![];
    for o in others {
        let (h, w) = (share(s.h, o.h), share(s.w, o.w));
        let y = snap(s.y, [o.y, o.bottom() - s.h, o.y + (o.h - s.h) / 2], o.h / 12).clamp(o.y - s.h + h, o.bottom() - h);
        let x = snap(s.x, [o.x, o.right() - s.w, o.x + (o.w - s.w) / 2], o.w / 12).clamp(o.x - s.w + w, o.right() - w);
        all.extend([s.at(o.right(), y), s.at(o.x - s.w, y), s.at(x, o.bottom()), s.at(x, o.y - s.h)]);
        // In a corner between two others neither edge may fit as it is.
        for p in others {
            all.extend([s.at(o.right(), p.bottom()), s.at(o.x - s.w, p.bottom()), s.at(o.right(), p.y - s.h), s.at(o.x - s.w, p.y - s.h)]);
        }
    }
    let free = |c: &Spot| !others.iter().any(|o| o.covers(*c)) && others.iter().any(|o| o.touches(*c));
    all.into_iter().filter(free).min_by_key(|c| c.far(s)).unwrap_or(s)
}

/// Where all of them stand after one was dropped somewhere: none on top of another, none on its own.
pub fn settle(all: &[Spot], moved: usize, main: usize) -> Vec<Spot> {
    let mut out = all.to_vec();
    if moved >= all.len() || main >= all.len() || all.len() < 2 {
        return out;
    }
    if whole(all) {
        return from(all, main);
    }
    // The others first. The main one stays, whoever had only the moved one beside it comes closer.
    let mut left: Vec<usize> = (0..all.len()).filter(|i| *i != moved).collect();
    let first = left.iter().position(|i| *i == main).unwrap_or(0);
    let mut placed = vec![out[left.remove(first)]];
    while !left.is_empty() {
        let next = left.iter().position(|i| placed.iter().any(|p| p.touches(out[*i])) && !placed.iter().any(|p| p.covers(out[*i])));
        let i = left.remove(next.unwrap_or(0));
        if next.is_none() {
            out[i] = dock(out[i], &placed);
        }
        placed.push(out[i]);
    }
    out[moved] = dock(out[moved], &placed);
    from(&out, main)
}
/// Nothing covers anything, and the pointer gets everywhere.
fn whole(all: &[Spot]) -> bool {
    let mut seen = vec![0];
    let mut at = 0;
    while let Some(&i) = seen.get(at) {
        seen.extend((0..all.len()).filter(|j| all[i].touches(all[*j])).filter(|j| !seen.contains(j)).collect::<Vec<_>>());
        at += 1;
    }
    seen.len() == all.len() && !(0..all.len()).any(|i| all[..i].iter().any(|o| o.covers(all[i])))
}
/// The same, seen from another main one.
pub fn from(all: &[Spot], main: usize) -> Vec<Spot> {
    let Some(m) = all.get(main).copied() else { return all.to_vec() };
    all.iter().map(|s| s.at(s.x - m.x, s.y - m.y)).collect()
}

/// How a picture of all of them fits into `w` by `h`: how much smaller, and where 0, 0 is.
pub fn fit(all: &[Spot], w: f32, h: f32) -> (f32, f32, f32) {
    let (l, t) = (all.iter().map(|s| s.x).min().unwrap_or(0), all.iter().map(|s| s.y).min().unwrap_or(0));
    let (r, b) = (all.iter().map(|s| s.right()).max().unwrap_or(1), all.iter().map(|s| s.bottom()).max().unwrap_or(1));
    let (aw, ah) = ((r - l).max(1) as f32, (b - t).max(1) as f32);
    let k = (w / aw).min(h / ah);
    (k, (w - aw * k) / 2.0 - l as f32 * k, (h - ah * k) / 2.0 - t as f32 * k)
}

#[cfg(test)]
mod tests {
    use super::*;
    const HD: Spot = Spot { x: 0, y: 0, w: 1920, h: 1080 };
    fn good(v: &[Spot]) -> bool {
        let alone = |i: usize| !v.iter().enumerate().any(|(j, o)| j != i && o.touches(v[i]));
        (0..v.len()).all(|i| !alone(i) && !v.iter().enumerate().any(|(j, o)| j != i && o.covers(v[i])))
    }
    #[test]
    fn a_dropped_screen_docks_at_the_nearest_edge() {
        let two = |x, y| settle(&[HD, HD.at(x, y)], 1, 0)[1];
        assert_eq!(two(1980, 40), HD.at(1920, 0));
        assert_eq!(two(-1700, -60), HD.at(-1920, 0));
        assert_eq!(two(100, 900), HD.at(0, 1080));
        assert_eq!(two(-30, -1000), HD.at(0, -1080));
        // Lower on purpose stays lower.
        assert_eq!(two(2000, 400), HD.at(1920, 400));
        // Far away it comes back, and still shares an edge.
        assert!(good(&settle(&[HD, HD.at(9000, 9000)], 1, 0)));
    }
    #[test]
    fn moving_the_main_one_moves_the_others_instead() {
        let v = settle(&[HD.at(3100, 0), HD.at(1920, 0)], 0, 0);
        assert_eq!(v, [HD, HD.at(-1920, 0)]);
        assert_eq!(from(&[HD, HD.at(1920, 0)], 1), [HD.at(-1920, 0), HD]);
    }
    #[test]
    fn nobody_is_left_alone_or_covered() {
        let small = Spot { x: 3840, y: 200, w: 1280, h: 720 };
        let all = [HD, HD.at(1920, 0), small];
        for x in (-4000..7000).step_by(370) {
            for y in (-2500..2500).step_by(290) {
                for moved in 0..3 {
                    let mut v = all;
                    v[moved] = v[moved].at(x, y);
                    let v = settle(&v, moved, 0);
                    assert!(good(&v) && (v[0].x, v[0].y) == (0, 0), "{moved} at {x}, {y}: {v:?}");
                }
            }
        }
    }
    #[test]
    fn dropped_where_it_was_nothing_changes() {
        let all = [HD, HD.at(1920, 200), HD.at(-1920, -100)];
        for i in 0..3 {
            assert_eq!(settle(&all, i, 0), all);
        }
        assert_eq!(settle(&[HD], 0, 0), [HD]);
    }
    #[test]
    fn the_picture_shows_all_of_them() {
        let all = [HD, HD.at(-1920, 0)];
        let (k, x, y) = fit(&all, 400.0, 300.0);
        assert!((k - 400.0 / 3840.0).abs() < 1e-5 && (x - 200.0).abs() < 0.01 && (y - (300.0 - 1080.0 * k) / 2.0).abs() < 0.01);
        assert!(fit(&[], 100.0, 100.0).0.is_finite());
    }
}
