//! Where the islands of one screen go.
use crate::state::State;
use crate::ui::Ctx;
use crate::views::{bar, cards};
use smooth_compose::painter::Shared;
use smooth_core::config::{Corner, Edge, Island};
use smooth_core::layout::{fit_apps, grow, row_around, Item, Placed};
use smooth_core::{rect, Rect};
use std::cmp::Ordering;

pub const GAP: f32 = 8.0;
pub const MARGIN: f32 = 8.0;
/// The strip kept free for the bar.
pub const STRIP: f32 = bar::PILL_H + MARGIN * 2.0 - 4.0;

/// Places in units of the interface, on a screen of `w`×`h` such units. Fills in `ctx.apps`.
/// `grown`: an island that has turned into a panel of that size; the others make room for it.
pub fn islands(st: &State, sh: &Shared, ctx: &mut Ctx, grown: Option<(Island, (f32, f32))>) -> Vec<(Island, Rect)> {
    let order = &st.cfg.bar.order;
    let middle = st.cfg.bar.middle.island();
    // Everything else is on one side or the other of this one.
    let mid = order.iter().position(|i| *i == middle.unwrap_or(Island::Pill)).unwrap_or(0);
    let row = |items: &[Item<Island>]| row_around(items, middle, ctx.w, GAP, MARGIN);
    let mut items: Vec<_> = order.iter().map(|i| Item { kind: *i, w: if *i == Island::Apps { 0.0 } else { bar::size(st, sh, *ctx, *i).0 } }).collect();
    // Keep the user's position in the order even when all favourite apps are closed.
    items.retain(|i| !matches!(i.kind, Island::Tray | Island::Discord) || i.w > 0.0);
    // The apps take what the others leave.
    let n = st.tasks_on(ctx.monitor).len();
    loop {
        let others: f32 = items.iter().filter(|i| i.kind != Island::Apps).map(|i| i.w + GAP).sum();
        let (least, room) = (10.0 + bar::SLOT, ctx.w - MARGIN * 2.0 - others);
        ctx.apps = fit_apps(n, bar::SLOT, least, room);
        if ctx.apps >= n.min(4) && room >= least {
            break;
        }
        // Too tight: apps matter more than the widgets, and those furthest from the middle go first.
        let far = |i: &Item<Island>| order.iter().position(|o| *o == i.kind).unwrap_or(mid).abs_diff(mid);
        let Some(out) = items.iter().filter(|i| !i.kind.fixed()).max_by_key(|i| far(i)).map(|i| i.kind) else { break };
        items.retain(|i| i.kind != out);
    }
    for i in items.iter_mut().filter(|i| i.kind == Island::Apps) {
        i.w = bar::size(st, sh, *ctx, Island::Apps).0;
    }
    // At the end of the row, the button for the desktop goes to the corner, where Windows has its own. The rest stays where it is.
    let corner = items.pop_if(|i| i.kind == Island::ShowDesktop).map(|i| Placed { kind: i.kind, x: (ctx.w - MARGIN - i.w).floor(), w: i.w });
    let mut placed = row(&items);
    let corner = corner.filter(|c| {
        let room = placed.last().is_none_or(|p| p.x + p.w + GAP <= c.x);
        if !room {
            items.push(Item { kind: c.kind, w: c.w });
            placed = row(&items);
        }
        room
    });
    if let Some((i, s)) = grown {
        // A panel stays over its island, and one from the side opens away from the middle.
        let at = order.iter().position(|o| *o == i).unwrap_or(mid);
        let hold = match at.cmp(&mid) {
            Ordering::Less => 1.0,
            Ordering::Equal => 0.5,
            Ordering::Greater => 0.0,
        };
        placed = grow(&placed, i, s.0, hold, ctx.w, GAP, MARGIN);
    }
    // Like everything next to a panel, it leaves when there is no room for both.
    placed.extend(corner.filter(|c| placed.last().is_none_or(|p| p.x + p.w + GAP <= c.x)));
    let bottom = st.cfg.bar.edge == Edge::Bottom;
    let line = if bottom { ctx.h - MARGIN - bar::PILL_H / 2.0 } else { MARGIN + bar::PILL_H / 2.0 };
    let place = |p: Placed<Island>| {
        let rest = if p.kind == Island::Pill { bar::PILL_H } else { bar::H };
        let h = match grown {
            Some((i, s)) if i == p.kind => s.1,
            _ if p.kind == Island::Pill => bar::pill_height(st),
            _ => bar::H,
        };
        // Panels grow away from the edge.
        (p.kind, rect(p.x, if bottom { line + rest / 2.0 - h } else { line - rest / 2.0 }, p.w, h))
    };
    placed.into_iter().map(place).collect()
}

/// The apps without their neighbours, if some of them had to be left out of the `row`: in the middle of the screen,
/// but always over the place they had, or the pointer that asked for it would no longer be on them. Fills in `ctx.apps`.
pub fn apps_alone(st: &State, sh: &Shared, ctx: &mut Ctx, row: &[(Island, Rect)]) -> Option<Vec<(Island, Rect)>> {
    let n = st.tasks_on(ctx.monitor).len();
    let r = row.iter().find(|i| i.0 == Island::Apps).filter(|_| ctx.apps < n)?.1;
    ctx.apps = fit_apps(n, bar::SLOT, 10.0 + bar::SLOT, ctx.w - MARGIN * 2.0);
    let w = bar::size(st, sh, *ctx, Island::Apps).0;
    let x = ((ctx.w - w) / 2.0).round().max(r.right() - w).min(r.x).min(ctx.w - MARGIN - w).max(MARGIN);
    Some(vec![(Island::Apps, rect(x, r.y, w, r.h))])
}

/// Keep the whole row clear, even when a notification makes the pill taller.
pub fn popover(st: &State, ctx: Ctx, from: Rect, size: (f32, f32)) -> Rect {
    let gap = if st.cfg.bar.magnify { 16.0 } else { 10.0 };
    let inset = MARGIN + bar::pill_height(st) + gap;
    let w = size.0.min((ctx.w - 2.0 * MARGIN).max(1.0));
    let h = size.1.min((ctx.h - inset - MARGIN).max(1.0));
    let x = (from.cx() - w / 2.0).clamp(MARGIN, (ctx.w - w - MARGIN).max(MARGIN));
    let y = if st.cfg.bar.edge == Edge::Bottom { ctx.h - inset - h } else { inset };
    rect(x, y, w, h)
}

/// A panel of size `s` that floats next to `from`, away from the edge.
pub fn above(st: &State, ctx: Ctx, from: Rect, s: (f32, f32), gap: f32) -> Rect {
    let x = (from.cx() - s.0 / 2.0).clamp(MARGIN, (ctx.w - s.0 - MARGIN).max(MARGIN));
    let bottom = ctx.h - MARGIN - bar::PILL_H;
    let y = if st.cfg.bar.edge == Edge::Bottom { from.y.min(bottom + 3.0) - gap - s.1 } else { from.bottom().max(MARGIN + bar::PILL_H - 3.0) + gap };
    rect(x, y.clamp(MARGIN, (ctx.h - s.1 - MARGIN).max(MARGIN)), s.0, s.1)
}
/// A menu at a point: beside the pointer, or next to the bar, never off the screen.
pub fn at(st: &State, ctx: Ctx, x: f32, y: f32, s: (f32, f32)) -> Rect {
    let bottom = st.cfg.bar.edge == Edge::Bottom;
    if if bottom { y > ctx.h - STRIP } else { y < STRIP } {
        return above(st, ctx, rect(x, if bottom { ctx.h - STRIP } else { STRIP }, 0.0, 0.0), s, 4.0);
    }
    let top = if y + s.1 > ctx.h - MARGIN { y - s.1 } else { y };
    rect(x.clamp(MARGIN, (ctx.w - s.0 - MARGIN).max(MARGIN)), top.clamp(MARGIN, (ctx.h - s.1 - MARGIN).max(MARGIN)), s.0, s.1)
}
/// How far the cards stay from the sides of the screen, how much of one behind another looks out, and how much
/// narrower it is on each side.
const AWAY: f32 = 12.0;
const PEEK: f32 = 9.0;
const NARROW: f32 = 15.0;
/// The `n` cards at a side of the screen, the front one first. `fan`: next to each other instead of behind it. `bar`: what is at the edge of the bar.
pub fn cards(st: &State, ctx: Ctx, to: Corner, n: usize, fan: bool, bar: &[Rect]) -> Vec<Rect> {
    let (w, h) = (cards::SIZE.0.min(ctx.w - 2.0 * AWAY), cards::SIZE.1);
    let x = (AWAY + (ctx.w - w - 2.0 * AWAY) * to.along()).round();
    let mut edge = AWAY;
    if to.top() == (st.cfg.bar.edge == Edge::Top) {
        // Clear of the bar, and of a panel that has grown out of it, if there is that much room.
        let reach = |r: &Rect| if to.top() { r.bottom() } else { ctx.h - r.y };
        let over = bar.iter().filter(|r| r.x < x + w && r.right() > x).map(reach).fold(STRIP, f32::max);
        let all = h + (n.max(1) - 1) as f32 * (h + GAP);
        edge = (over + GAP).min(ctx.h - AWAY - all).max(AWAY);
    }
    pile(to, (x, if to.top() { edge } else { ctx.h - edge - h }), w, n, fan)
}
/// The same, with the front one at a given place.
pub fn pile(to: Corner, at: (f32, f32), w: f32, n: usize, fan: bool) -> Vec<Rect> {
    let h = cards::SIZE.1;
    let place = |i: usize| {
        let (away, narrow) = if fan { (i as f32 * (h + GAP), 0.0) } else { (i.min(2) as f32 * PEEK, i.min(2) as f32 * NARROW) };
        rect(at.0 + narrow, at.1 + if to.top() { away } else { -away }, w - 2.0 * narrow, h)
    };
    (0..n).map(place).collect()
}
pub fn middle(ctx: Ctx, s: (f32, f32)) -> Rect {
    rect(((ctx.w - s.0) / 2.0).round(), ((ctx.h - s.1) / 2.0 - 12.0).max(MARGIN).round(), s.0, s.1)
}

#[cfg(test)]
mod tests {
    use super::*;
    use smooth_compose::Gfx;
    fn screen(w: f32, h: f32) -> (Ctx, State) {
        let look = smooth_platform::util::SystemLook { dark: true, transparency: true, animations: true, h24: true, language: "en", accent: None };
        (Ctx { apps: 0, monitor: 0, w, h }, State::new(Default::default(), look))
    }
    fn shared() -> Shared {
        Gfx::fonts().unwrap()
    }
    #[test]
    fn cards_stay_on_the_screen_and_clear_of_the_bar() {
        let (ctx, mut st) = screen(1920.0, 1080.0);
        for edge in [Edge::Bottom, Edge::Top] {
            st.cfg.bar.edge = edge;
            let bar = if edge == Edge::Top { rect(600.0, 8.0, 720.0, 46.0) } else { rect(600.0, 1026.0, 720.0, 46.0) };
            for to in Corner::ALL.iter().copied().skip(1) {
                for fan in [false, true] {
                    let all = super::cards(&st, ctx, to, 4, fan, &[bar]);
                    assert!(all.iter().all(|r| r.x >= 0.0 && r.right() <= ctx.w && r.y >= 0.0 && r.bottom() <= ctx.h));
                    assert!(all.iter().all(|r| r.bottom() <= bar.y || r.y >= bar.bottom()), "{to:?} {edge:?}");
                    let (a, b) = (all[0], all[1]);
                    assert_eq!(b.y > a.y, to.top());
                    assert_eq!((b.y - a.y).abs() > a.h, fan);
                }
            }
        }
        let right = super::cards(&st, ctx, Corner::BottomRight, 1, false, &[])[0];
        assert_eq!((right.right(), right.bottom()), (1908.0, 1068.0));
    }
    #[test]
    fn tray_only_takes_space_for_visible_pins() {
        let sh = shared();
        let (mut ctx, mut st) = screen(1920.0, 1080.0);
        let original = islands(&st, &sh, &mut ctx, None);
        st.cfg.bar.toggle_tray_pin("app:chat:1");
        assert_eq!(islands(&st, &sh, &mut ctx, None), original);
        let mut icon = smooth_platform::tray::Icon::default();
        icon.pin_key = "app:chat:1".into();
        icon.image = Some(smooth_platform::image::Pixels { w: 1, h: 1, bgra: vec![255; 4] }.into());
        st.tray.push(icon);
        let shown = islands(&st, &sh, &mut ctx, None);
        assert!(shown.iter().any(|(i, r)| *i == Island::Tray && r.w > 0.0));
        st.tray[0].hidden = true;
        assert_eq!(islands(&st, &sh, &mut ctx, None), original);
        st.tray[0].hidden = false;
        assert_eq!(islands(&st, &sh, &mut ctx, None), shown);
        for i in 2..=30 {
            let mut other = st.tray[0].clone();
            other.pin_key = format!("app:chat:{i}");
            st.cfg.bar.toggle_tray_pin(&other.pin_key);
            st.tray.push(other);
        }
        let width = bar::size(&st, &sh, ctx, Island::Tray).0;
        assert!(width > 42.0 && width <= ctx.w * 0.2);
    }

    #[test]
    fn a_voice_channel_takes_space_only_while_there_is_one() {
        use crate::state::Joined;
        use smooth_core::{
            config::Joins,
            discord::{Person, Room},
        };
        let sh = shared();
        let (mut ctx, mut st) = screen(1920.0, 1080.0);
        let before = islands(&st, &sh, &mut ctx, None);
        st.cfg.show_discord();
        assert_eq!(islands(&st, &sh, &mut ctx, None), before);
        st.discord.room = Some(Room { name: "Raid night".into(), ..Default::default() });
        let mut width = |st: &State| islands(st, &sh, &mut ctx, None).iter().find(|i| i.0 == Island::Discord).unwrap().1.w;
        let rest = width(&st);
        st.discord.joined = Some(Joined { people: vec![Person { name: "Mara".into(), ..Default::default() }] });
        for (joins, wider) in [(Joins::Bubble, false), (Joins::Slide, true)] {
            st.cfg.discord.joins = joins;
            assert_eq!(width(&st) > rest, wider, "{joins:?}");
        }
        st.cfg.discord.joins = Joins::Swap;
        assert_ne!(width(&st), rest);
    }
    #[test]
    fn neighbours_make_room_for_an_open_panel() {
        let sh = shared();
        for (w, h) in [(1920.0, 1080.0), (2560.0, 1440.0), (1366.0, 768.0), (1080.0, 1920.0)] {
            for grown in [None, Some((Island::Pill, (456.0, 700.0))), Some((Island::Status, (384.0, 500.0)))] {
                let (mut ctx, st) = screen(w, h);
                let v = islands(&st, &sh, &mut ctx, grown);
                assert!(v.iter().any(|i| i.0 == Island::Pill));
                if let Some((i, s)) = grown {
                    let r = v.iter().find(|x| x.0 == i).unwrap().1;
                    assert_eq!((r.w, r.h), s);
                }
                for (i, r) in &v {
                    assert!(r.x >= 0.0 && r.right() <= w && r.y >= 0.0 && r.bottom() <= h, "{i:?} {r:?} on {w}x{h}");
                }
            }
        }
    }
    #[test]
    fn popovers_clear_the_bar_on_both_edges() {
        let sh = shared();
        for (w, h) in [(1920.0, 1080.0), (1366.0, 768.0), (800.0, 600.0), (540.0, 960.0)] {
            let (mut ctx, mut st) = screen(w, h);
            for edge in [Edge::Bottom, Edge::Top] {
                st.cfg.bar.edge = edge;
                let row = islands(&st, &sh, &mut ctx, None);
                for (_, from) in &row {
                    for size in [(640.0, 740.0), (800.0, 478.0), (384.0, 500.0)] {
                        let r = popover(&st, ctx, *from, size);
                        assert!(r.x >= MARGIN && r.right() <= w - MARGIN && r.y >= MARGIN && r.bottom() <= h - MARGIN, "{r:?} on {w}x{h}");
                        for (_, island) in &row {
                            match edge {
                                Edge::Bottom => assert!(r.bottom() + 10.0 <= island.y),
                                Edge::Top => assert!(r.y >= island.bottom() + 10.0),
                            }
                        }
                    }
                }
            }
        }
    }
    #[test]
    fn start_and_search_share_an_anchor() {
        let (ctx, mut st) = screen(1920.0, 1080.0);
        st.cfg.bar.magnify = false;
        let button = rect(902.0, 1033.0, 36.0, 32.0);
        for size in [(640.0, 615.0), (800.0, 478.0)] {
            let r = popover(&st, ctx, button, size);
            assert_eq!((r.w, r.h), size);
            assert_eq!(r.cx(), button.cx());
            assert_eq!(r.bottom(), ctx.h - MARGIN - bar::PILL_H - 10.0);
        }
    }
    #[test]
    fn the_button_for_the_desktop_goes_to_the_corner() {
        let sh = shared();
        let (mut ctx, mut st) = screen(1536.4, 864.0);
        let before = islands(&st, &sh, &mut ctx, None);
        st.cfg.bar.order.push(Island::ShowDesktop);
        let mut after = islands(&st, &sh, &mut ctx, None);
        let (i, r) = after.pop().unwrap();
        assert_eq!((i, r.w, r.h), (Island::ShowDesktop, bar::H, bar::H));
        assert!((ctx.w - MARGIN - 1.0..=ctx.w - MARGIN).contains(&r.right()));
        assert_eq!(after, before, "the others do not make room for it");
        // It gives way to a panel that needs its place.
        for (w, stays) in [(300.0, true), (1500.0, false)] {
            let v = islands(&st, &sh, &mut ctx, Some((Island::Pill, (w, 500.0))));
            assert_eq!(v.iter().any(|(i, _)| *i == Island::ShowDesktop), stays);
        }
        // Anywhere else, and without room to stand apart, it is one of the row.
        st.cfg.bar.order.rotate_right(1);
        let v = islands(&st, &sh, &mut ctx, None);
        assert_eq!((v[0].0, v[0].1.right() + GAP), (Island::ShowDesktop, v[1].1.x));
        st.cfg.bar.order.rotate_left(1);
        let w = before.last().unwrap().1.right() - before[0].1.x + 2.0 * MARGIN + GAP + bar::H;
        let v = islands(&st, &sh, &mut screen(w, 864.0).0, None);
        assert_eq!(v[v.len() - 2].1.right() + GAP, v[v.len() - 1].1.x);
    }
    #[test]
    fn the_apps_hold_the_middle_in_any_order() {
        use smooth_core::config::Middle;
        let sh = shared();
        let (mut ctx, mut st) = screen(1920.0, 1080.0);
        st.cfg.bar.middle = Middle::Apps;
        let apps = |v: &[(Island, Rect)]| v.iter().find(|i| i.0 == Island::Apps).unwrap().1;
        st.cfg.bar.order = vec![Island::Status, Island::Pill, Island::Apps];
        for _ in 0..3 {
            let v = islands(&st, &sh, &mut ctx, None);
            assert_eq!(v.iter().map(|i| i.0).collect::<Vec<_>>(), st.cfg.bar.order);
            assert!((apps(&v).cx() - 960.0).abs() <= 1.0, "{v:?}");
            // The panel of a neighbour opens away from the apps, which stay where they are.
            for (i, at) in v.iter().enumerate().filter(|(_, i)| i.0 != Island::Apps) {
                let near = v.get(i + 1).into_iter().chain(i.checked_sub(1).map(|i| &v[i])).any(|x| x.0 == Island::Apps);
                let open = islands(&st, &sh, &mut ctx, Some((at.0, (400.0, 500.0))));
                assert!(!near || apps(&open) == apps(&v), "{open:?}");
            }
            st.cfg.bar.order.rotate_left(1);
        }
    }
    #[test]
    fn a_full_bar_gives_up_widgets_before_apps() {
        let sh = shared();
        let mut st = screen(0.0, 0.0).1;
        // One that may stand apart from the row has a test of its own.
        st.cfg.bar.order = Island::ALL.iter().copied().filter(|i| *i != Island::ShowDesktop).collect();
        for w in [1920.0, 1366.0, 1080.0, 800.0] {
            let mut ctx = screen(w, 900.0).0;
            let v = islands(&st, &sh, &mut ctx, None);
            for must in [Island::Pill, Island::Status, Island::Apps] {
                assert!(v.iter().any(|i| i.0 == must), "{must:?} on {w}");
            }
            let (first, last) = (v[0].1, v[v.len() - 1].1);
            assert!(first.x >= MARGIN && (first.x - (w - last.right())).abs() <= 1.0, "{first:?} {last:?} on {w}");
        }
    }
    #[test]
    fn apps_that_were_cut_short_get_the_whole_bar() {
        let sh = shared();
        for (w, count) in [(1080.0, 3), (1080.0, 18), (1080.0, 60), (700.0, 14)] {
            let (mut ctx, mut st) = screen(w, 1920.0);
            st.tasks = (0..count).map(|i| smooth_core::tasks::Task { id: format!("app{i}"), windows: vec![], pinned: true }).collect();
            let row = islands(&st, &sh, &mut ctx, None);
            let (before, few) = (row.iter().find(|i| i.0 == Island::Apps).unwrap().1, ctx.apps);
            let alone = apps_alone(&st, &sh, &mut ctx, &row);
            assert_eq!(alone.is_some(), few < count, "{count} on {w}");
            let Some(alone) = alone else { continue };
            assert_eq!((alone.len(), alone[0].0), (1, Island::Apps));
            let r = alone[0].1;
            assert!(ctx.apps > few && r.x >= MARGIN && r.right() <= w - MARGIN, "{r:?} on {w}");
            // The pointer that asked for it is still on it.
            assert!(r.x <= before.x && r.right() >= before.right() && r.y == before.y);
            assert_eq!(ctx.apps < count, count == 60);
            // In the middle, unless that would leave the pointer behind.
            let off = r.cx() - w / 2.0;
            assert!(off.abs() <= 1.0 || off < 0.0 && r.x == before.x || off > 0.0 && r.right() == before.right(), "{r:?} on {w}");
        }
        // Little more than what was there, and far from the middle.
        let (mut ctx, mut st) = screen(1080.0, 1920.0);
        st.tasks = (0..8).map(|i| smooth_core::tasks::Task { id: format!("app{i}"), windows: vec![], pinned: true }).collect();
        ctx.apps = 7;
        let before = rect(MARGIN, 0.0, 330.0, 44.0);
        assert_eq!(apps_alone(&st, &sh, &mut ctx, &[(Island::Apps, before)]).unwrap()[0].1.x, MARGIN);
    }
    #[test]
    fn panels_and_menus_stay_on_the_screen() {
        let (ctx, st) = screen(1366.0, 768.0);
        for x in [0.0, 700.0, 1366.0] {
            let r = above(&st, ctx, rect(x, 720.0, 40.0, 40.0), (400.0, 600.0), 10.0);
            assert!(r.x >= MARGIN && r.right() <= ctx.w - MARGIN && r.y >= MARGIN && r.bottom() < 720.0);
            let r = at(&st, ctx, x, 767.0, (200.0, 300.0));
            assert!(r.x >= MARGIN && r.right() <= ctx.w - MARGIN && r.bottom() <= ctx.h);
        }
    }
}
