//! Where the islands of one screen go.
use crate::state::{Pill, State};
use crate::ui::Ctx;
use crate::views::bar;
use smooth_compose::painter::Shared;
use smooth_core::config::{Edge, Island};
use smooth_core::layout::{fit_apps, grow, row, Item, Placed};
use smooth_core::{rect, Rect};
use std::cmp::Ordering;

pub const GAP: f32 = 8.0;
pub const MARGIN: f32 = 8.0;
/// Between the bar and the edge of the screen, and as much again on its other side.
pub const EDGE: f32 = 2.5;
/// Apps get smaller to make room for more of them, but not smaller than this.
const LEAST_ICON: f32 = 18.0;
/// The strip kept free for the bar.
pub fn strip(st: &State) -> f32 {
    bar::thick(st) + EDGE * 2.0
}
/// How far magnified apps reach above their island.
pub fn rise(st: &State) -> f32 {
    if st.cfg.bar.magnify {
        st.cfg.bar.icon_size * (GROWTH - 1.0)
    } else {
        0.0
    }
}
/// How much an icon grows right under the pointer.
pub const GROWTH: f32 = 1.62;
/// How far to each side of the pointer icons grow, in places of the bar.
pub const REACH: f32 = 2.7;

/// Places in units of the interface, on a screen of `w`×`h` such units. Fills in `ctx.apps`.
/// `grown`: an island that has turned into a panel of that size; the others make room for it.
pub fn islands(st: &State, sh: &Shared, ctx: &mut Ctx, grown: Option<(Island, (f32, f32))>) -> Vec<(Island, Rect)> {
    let order = &st.cfg.bar.order;
    let mid = order.iter().position(|i| *i == Island::Pill).unwrap_or(0);
    let mut items: Vec<_> = order.iter().map(|i| Item { kind: *i, w: if *i == Island::Apps { 0.0 } else { bar::size(st, sh, *ctx, *i).0 } }).collect();
    // Keep the user's position in the order even when all favourite apps are closed.
    items.retain(|i| i.kind != Island::Tray || i.w > 0.0);
    // The apps take what the others leave.
    let n = st.tasks_on(ctx.monitor).len();
    loop {
        let others: f32 = items.iter().filter(|i| i.kind != Island::Apps).map(|i| i.w + GAP).sum();
        // With the pointer on it, the island grows wider on both sides.
        let room = ctx.w - MARGIN * 2.0 - others - rise(st) * REACH;
        let full = st.cfg.bar.icon_size;
        ctx.icon = ((room - 10.0) / (n + 1) as f32 - bar::SPACE).floor().clamp(LEAST_ICON.min(full), full);
        let slot = bar::slot(ctx.icon);
        let least = 10.0 + slot;
        ctx.apps = fit_apps(n, slot, least, room);
        if ctx.apps >= n.min(4) && room >= least {
            break;
        }
        // Too tight: apps matter more than the widgets, and those furthest from the pill go first.
        let far = |i: &Item<Island>| order.iter().position(|o| *o == i.kind).unwrap_or(mid).abs_diff(mid);
        let Some(out) = items.iter().filter(|i| !matches!(i.kind, Island::Pill | Island::Apps | Island::Status)).max_by_key(|i| far(i)).map(|i| i.kind) else { break };
        items.retain(|i| i.kind != out);
    }
    for i in items.iter_mut().filter(|i| i.kind == Island::Apps) {
        i.w = bar::size(st, sh, *ctx, Island::Apps).0;
    }
    let mut placed = if st.cfg.bar.corners { sides(&items, ctx.w, rise(st) * REACH / 2.0) } else { row(&items, ctx.w, GAP) };
    if let Some((i, s)) = grown {
        // A panel stays over its island, and one from the side opens away from the pill.
        let at = order.iter().position(|o| *o == i).unwrap_or(mid);
        let hold = match at.cmp(&mid) {
            Ordering::Less => 1.0,
            Ordering::Equal => 0.5,
            Ordering::Greater => 0.0,
        };
        placed = grow(&placed, i, s.0, hold, ctx.w, GAP, MARGIN);
    }
    let bottom = st.cfg.bar.edge == Edge::Bottom;
    let thick = bar::thick(st);
    let line = if bottom { ctx.h - EDGE - thick / 2.0 } else { EDGE + thick / 2.0 };
    let place = |p: Placed<Island>| {
        let rest = match p.kind {
            Island::Pill => bar::PILL_H,
            Island::Apps => bar::slot(ctx.icon),
            i => bar::height(st, i),
        };
        let h = match grown {
            Some((i, s)) if i == p.kind => s.1,
            _ if p.kind == Island::Pill => bar::pill_height(st),
            _ => rest,
        };
        // Panels grow away from the edge.
        (p.kind, rect(p.x, if bottom { line + rest / 2.0 - h } else { line - rest / 2.0 }, p.w, h))
    };
    let mut out: Vec<_> = placed.into_iter().map(place).collect();
    if st.capsule && !order.contains(&Island::Pill) {
        // It has no place in the row, so it floats over the middle of it while it speaks. Notifications come in the corner.
        let (w, h) = bar::size(st, sh, *ctx, Island::Pill);
        let news = st.pill() == Pill::Toast;
        let off = EDGE + thick + if news { MARGIN } else { rise(st) + 6.0 };
        let x = if news { ctx.w - MARGIN - w } else { (ctx.w - w) / 2.0 };
        out.push((Island::Pill, rect(x.round(), if bottom { ctx.h - off - h } else { off }, w, h)));
    }
    out
}

/// The apps in the middle, what comes before them in the left corner and what comes after them in the right one.
/// `spare`: the room the apps need on each side to grow.
fn sides(items: &[Item<Island>], width: f32, spare: f32) -> Vec<Placed<Island>> {
    let core = |i: &Item<Island>| matches!(i.kind, Island::Apps | Island::Pill);
    let (Some(a), Some(b)) = (items.iter().position(core), items.iter().rposition(core)) else { return row(items, width, GAP) };
    let wide = |v: &[Item<Island>]| v.iter().map(|i| i.w + GAP).sum::<f32>();
    let line = |v: &[Item<Island>], mut x: f32| {
        let place = |i: &Item<Island>| {
            let p = Placed { kind: i.kind, x: x.round(), w: i.w };
            x += i.w + GAP;
            p
        };
        v.iter().map(place).collect::<Vec<_>>()
    };
    let (left, mid, right) = (&items[..a], &items[a..=b], &items[b + 1..]);
    let (from, to) = (MARGIN + wide(left) + spare, width - MARGIN - wide(right) - spare);
    let w = wide(mid) - GAP;
    // In the middle of the screen, unless one side needs more than the other leaves.
    let x = ((width - w) / 2.0).min(to - w).max(from);
    [line(left, MARGIN), line(mid, x), line(right, width - MARGIN - wide(right) + GAP)].concat()
}

/// How much of the height the row takes, with the gap to a panel. A notification makes the pill taller.
fn taken(st: &State) -> f32 {
    let gap = if st.cfg.bar.magnify { 16.0 } else { 10.0 };
    let tall = if st.cfg.bar.order.contains(&Island::Pill) { bar::pill_height(st) } else { 0.0 };
    EDGE + bar::thick(st).max(tall) + gap
}
/// The height a panel next to the row can have.
pub fn room(st: &State, ctx: Ctx) -> f32 {
    (ctx.h - taken(st) - MARGIN).max(1.0)
}
/// Keep the whole row clear.
pub fn popover(st: &State, ctx: Ctx, from: Rect, size: (f32, f32)) -> Rect {
    let inset = taken(st);
    let w = size.0.min((ctx.w - 2.0 * MARGIN).max(1.0));
    let h = size.1.min(room(st, ctx));
    let x = (from.cx() - w / 2.0).clamp(MARGIN, (ctx.w - w - MARGIN).max(MARGIN));
    let y = if st.cfg.bar.edge == Edge::Bottom { ctx.h - inset - h } else { inset };
    rect(x, y, w, h)
}

/// A panel of size `s` that floats next to `from`, away from the edge.
pub fn above(st: &State, ctx: Ctx, from: Rect, s: (f32, f32), gap: f32) -> Rect {
    let x = (from.cx() - s.0 / 2.0).clamp(MARGIN, (ctx.w - s.0 - MARGIN).max(MARGIN));
    let thick = bar::thick(st);
    let bottom = ctx.h - EDGE - thick;
    let y = if st.cfg.bar.edge == Edge::Bottom { from.y.min(bottom + 3.0) - gap - s.1 } else { from.bottom().max(EDGE + thick - 3.0) + gap };
    rect(x, y.clamp(MARGIN, (ctx.h - s.1 - MARGIN).max(MARGIN)), s.0, s.1)
}
/// A menu at a point: beside the pointer, or next to the bar, never off the screen.
pub fn at(st: &State, ctx: Ctx, x: f32, y: f32, s: (f32, f32)) -> Rect {
    let bottom = st.cfg.bar.edge == Edge::Bottom;
    let strip = strip(st);
    if if bottom { y > ctx.h - strip } else { y < strip } {
        return above(st, ctx, rect(x, if bottom { ctx.h - strip } else { strip }, 0.0, 0.0), s, 4.0 + rise(st));
    }
    let top = if y + s.1 > ctx.h - MARGIN { y - s.1 } else { y };
    rect(x.clamp(MARGIN, (ctx.w - s.0 - MARGIN).max(MARGIN)), top.clamp(MARGIN, (ctx.h - s.1 - MARGIN).max(MARGIN)), s.0, s.1)
}
pub fn middle(ctx: Ctx, s: (f32, f32)) -> Rect {
    rect(((ctx.w - s.0) / 2.0).round(), ((ctx.h - s.1) / 2.0 - 12.0).max(MARGIN).round(), s.0, s.1)
}

#[cfg(test)]
mod tests {
    use super::*;
    use smooth_compose::Gfx;
    fn screen(w: f32, h: f32) -> (Ctx, State) {
        let look = smooth_platform::util::SystemLook { dark: true, transparency: true, animations: true, h24: true, polish: false, accent: None };
        let mut st = State::new(Default::default(), look);
        (st.cfg.bar.corners, st.cfg.bar.order) = (false, vec![Island::Apps]);
        (Ctx { apps: 0, icon: 28.0, monitor: 0, w, h }, st)
    }
    fn shared() -> Shared {
        Gfx::fonts().unwrap()
    }
    #[test]
    fn tray_only_takes_space_for_visible_pins() {
        let sh = shared();
        let (mut ctx, mut st) = screen(1920.0, 1080.0);
        st.cfg.bar.order = vec![Island::Status, Island::Pill, Island::Apps];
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
    fn neighbours_make_room_for_an_open_panel() {
        let sh = shared();
        for (w, h) in [(1920.0, 1080.0), (2560.0, 1440.0), (1366.0, 768.0), (1080.0, 1920.0)] {
            for grown in [None, Some((Island::Pill, (456.0, 700.0))), Some((Island::Status, (384.0, 500.0)))] {
                let (mut ctx, mut st) = screen(w, h);
                st.cfg.bar.order = vec![Island::Disk, Island::Memory, Island::Cpu, Island::Status, Island::Pill, Island::Apps, Island::Ai];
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
            assert_eq!(r.bottom(), ctx.h - EDGE - bar::thick(&st) - 10.0);
        }
    }
    #[test]
    fn a_pill_without_a_place_floats_only_while_it_speaks() {
        let sh = shared();
        let (mut ctx, mut st) = screen(1366.0, 768.0);
        let row = islands(&st, &sh, &mut ctx, None);
        assert_eq!(row.iter().map(|i| i.0).collect::<Vec<_>>(), [Island::Apps]);
        st.capsule = true;
        let v = islands(&st, &sh, &mut ctx, None);
        assert_eq!((v.len(), v[0].1), (2, row[0].1));
        assert!(v[1].1.bottom() + rise(&st) < v[0].1.y && v[1].1.y > 0.0);
    }
    #[test]
    fn a_full_bar_gives_up_widgets_before_apps() {
        let sh = shared();
        let mut st = screen(0.0, 0.0).1;
        st.cfg.bar.order = Island::ALL.to_vec();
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
    fn corners_are_filled_and_the_apps_shrink_between_them() {
        let sh = shared();
        for w in [1920.0, 1366.0, 1198.0] {
            let (mut ctx, mut st) = screen(w, 700.0);
            st.cfg.bar = Default::default();
            let mut last = 99.0;
            for n in [3, 12, 25, 60] {
                st.tasks = (0..n).map(|i| smooth_core::tasks::Task { id: i.to_string(), windows: vec![], pinned: true }).collect();
                let v = islands(&st, &sh, &mut ctx, None);
                assert_eq!(v.iter().map(|i| i.0).collect::<Vec<_>>(), st.cfg.bar.order);
                assert_eq!((v[0].1.x, v[v.len() - 1].1.right().round()), (MARGIN, w - MARGIN));
                assert!(v.windows(2).all(|p| p[0].1.right() < p[1].1.x), "{v:?}");
                assert!(ctx.icon <= last && ctx.icon >= LEAST_ICON);
                last = ctx.icon;
            }
            assert!(ctx.icon < st.cfg.bar.icon_size);
        }
    }
    #[test]
    fn the_strip_is_as_thick_as_the_taskbar_of_windows() {
        let mut st = screen(1.0, 1.0).1;
        st.cfg.bar.icon_size = 28.0;
        assert_eq!((strip(&st) * smooth_core::config::Size::Large.factor()).round(), 48.0);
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
