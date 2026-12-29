//! One screen: its two windows, the islands and whatever is open above them.
use crate::clips::Flight;
use crate::layout;
use crate::state::*;
use crate::surface::{px, Cx, Place, Surface};
use crate::ui::{Ctx, Spot};
use crate::views;
use crate::win;
use smooth_compose::parts::{Frame, Lens};
use smooth_compose::play::{Away, Carrier, Held, Touch};
use smooth_compose::{Backdrop, Bitmap, Genie, Gfx, GlassStyle, Layer, Scene as Behind, Still, Thumbs};
use smooth_core::config::{Edge, Island};
use smooth_core::{rect, Rect};
use smooth_motion::Motion;
use smooth_platform::taskbar::Strip;
use smooth_platform::util::Monitor;
use smooth_platform::wins::{self, Landing};
use std::rc::Rc;
use std::time::{Duration, Instant};
use windows::core::*;
use windows::Win32::System::WinRT::Composition::ICompositorDesktopInterop;
use windows::UI::Composition::Desktop::DesktopWindowTarget;
use windows::UI::Composition::*;

/// Something open on a screen.
#[derive(Clone, Debug, PartialEq)]
pub struct Panel {
    pub what: What,
    pub monitor: isize,
    /// What it belongs to: an island, a button, the point of a click.
    pub from: Rect,
}

/// A window taken from the bar by its picture, on its way to another place.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Cargo {
    pub win: isize,
    /// The pointer, on the desktop, and where on the picture it holds it, in units of the interface.
    pub at: (i32, i32),
    pub grip: (f32, f32),
    /// The part of the desktop where letting go puts it back.
    pub home: Rect,
    /// Where it goes when it is let go now, if anywhere.
    pub to: Option<Landing>,
}

/// Which island a panel grows out of, if it does.
pub fn grows_from(st: &State, w: &What) -> Option<Island> {
    panel_owner(w).filter(|i| !st.cfg.bar.floating_panels && !st.cfg.bar.corners && st.cfg.bar.order.contains(i))
}

/// The island that normally expands, even when the panel is set to float.
pub fn panel_owner(w: &What) -> Option<Island> {
    match w {
        What::Home | What::Start | What::Code | What::Clips | What::Shot | What::Update => Some(Island::Pill),
        What::Quick(_) => Some(Island::Status),
        _ => None,
    }
}
pub fn in_the_middle(w: &What) -> bool {
    matches!(w, What::Settings(_) | What::Welcome(_) | What::Switcher)
}

/// How much of the bar a screen shows.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Side {
    Here,
    /// Only the pill, because it has something to say.
    Pill,
    /// Nothing of it, but there is a panel in the middle of the screen.
    Panel,
    /// Nothing at all, and the window is gone too.
    Gone,
}

/// What decides about that.
#[derive(Clone, Copy, Debug, Default)]
pub struct Scene {
    /// The bar is not wanted right now.
    pub away: bool,
    /// The pointer called it back.
    pub revealed: bool,
    /// Something belonging to the bar is open.
    pub used: bool,
    pub middle: bool,
    pub news: bool,
}
impl Side {
    pub fn of(s: Scene) -> Side {
        match s {
            _ if !s.away || s.revealed || s.used => Side::Here,
            _ if s.news => Side::Pill,
            _ if s.middle => Side::Panel,
            _ => Side::Gone,
        }
    }
    pub fn shows(self, i: Island) -> bool {
        match self {
            Side::Here => true,
            Side::Pill => i == Island::Pill,
            Side::Panel | Side::Gone => false,
        }
    }
}

#[derive(Default, Clone)]
pub struct Shown {
    pub panel: Option<Panel>,
    pub menu: Option<Panel>,
    pub tip: Option<Panel>,
    /// The colour preview outlives hover and the bar itself.
    pub picker: Option<Panel>,
    /// An island under the pointer while it is being dragged, and the pointer's place.
    pub held: Option<(Island, f32)>,
    pub cargo: Option<Cargo>,
}

/// The layers of a screen, from the top.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Slot {
    Menu,
    Sheet,
    Pop,
    Bar(Island),
}

/// A piece of glass that floats. `None` is the bubble that says what something is called.
type Piece = Option<Slot>;

/// A window on its way into its icon or out of it.
struct Pour {
    win: isize,
    genie: Genie,
    into: bool,
    until: Instant,
    last: Instant,
}
/// Some programs take this long to bring their window back.
const SLOW: Duration = Duration::from_secs(1);

pub struct Overlay {
    pub m: Monitor,
    pub scale: f32,
    /// How strong the shadows are.
    dim: f32,
    pub ctx: Ctx,
    pub show: isize,
    pub input: isize,
    gfx: Rc<Gfx>,
    _target: DesktopWindowTarget,
    /// The islands, and what opens above them.
    bars: ContainerVisual,
    panels: ContainerVisual,
    /// Windows on their way into their icons or out of them, below the bar, and when to remove them.
    pouring: Vec<Pour>,
    touch: Touch,
    style: GlassStyle,
    /// What the islands are made of when they are liquid, and what they show.
    liquid: Option<(GlassStyle, Rc<Behind>)>,
    /// The same for each piece with text on it, the newest last: those on their way out still show the older ones.
    frosted: Vec<(Piece, GlassStyle, Rc<Behind>)>,
    /// The pointer is on the apps, which reach further up while it is.
    magnified: bool,
    wall: Option<Layer>,
    lens: Lens,
    thumbs: Thumbs,
    thumbs_at: Option<Instant>,
    strip: Option<Strip>,
    pub bar: Vec<(Island, Surface)>,
    /// What takes each of them over the edge and back.
    carriers: Vec<(Island, Carrier)>,
    pop: Option<Surface>,
    sheet: Option<Surface>,
    menu: Option<Surface>,
    tip: Option<Surface>,
    /// The picture under the pointer, and the outline and the shade of the place the window goes to.
    cargo: Option<Surface>,
    target: Option<[Frame; 2]>,
    leaving: Vec<(Surface, Option<Carrier>)>,
    /// Drag previews fading out after a drop, and when to remove them.
    fading_drags: Vec<(ContainerVisual, Instant)>,
    /// Only one screenshot can own the pill. Fading clipboard drags are independent.
    shot_flight: Option<ContainerVisual>,
    /// What is being dragged out of the stash.
    held: Option<Held>,
    region: Vec<(i32, i32, i32, i32, i32)>,
    pub side: Side,
    /// The pill is out without the others, so it takes the middle of the screen.
    alone: bool,
    /// What was out of sight goes to its new place unseen.
    unseen: bool,
    /// Something is full screen here, and the edge belongs to it.
    kept_off: bool,
    hide_at: Option<Instant>,
}

impl Overlay {
    pub fn new(gfx: &Rc<Gfx>, st: &State, m: &Monitor) -> Result<Overlay> {
        let (show, input) = win::pair(m.x, m.y, m.w, m.h)?;
        Self::inside(gfx, st, m, show, input).inspect_err(|_| {
            win::destroy(input);
            win::destroy(show);
        })
    }
    fn inside(gfx: &Rc<Gfx>, st: &State, m: &Monitor, show: isize, input: isize) -> Result<Overlay> {
        let scale = m.scale * st.cfg.general.size.factor();
        let c = &gfx.compositor;
        // Not the topmost layer: live pictures of windows go above it.
        let target = unsafe { c.cast::<ICompositorDesktopInterop>()?.CreateDesktopWindowTarget(smooth_platform::util::hwnd(show), false)? };
        let root = c.CreateContainerVisual()?;
        target.SetRoot(&root)?;
        let (bars, panels) = (c.CreateContainerVisual()?, c.CreateContainerVisual()?);
        let glow = st.pal.accent;
        let touch = Touch::new(gfx, (620.0 * scale, 150.0 * scale), glow.alpha(0.55))?;
        root.Children()?.InsertAtTop(&touch.visual)?;
        root.Children()?.InsertAtTop(&bars)?;
        root.Children()?.InsertAtTop(&panels)?;
        let o = Overlay {
            ctx: Ctx { apps: 0, icon: st.cfg.bar.icon_size, monitor: m.id, w: m.w as f32 / scale, h: m.h as f32 / scale },
            m: m.clone(),
            scale,
            dim: 1.0,
            show,
            input,
            gfx: gfx.clone(),
            _target: target,
            bars,
            panels,
            pouring: vec![],
            touch,
            style: GlassStyle::new(gfx, Backdrop::Solid, scale, Self::shadow(st))?,
            liquid: None,
            frosted: vec![],
            magnified: false,
            wall: None,
            lens: Lens::new(gfx)?,
            thumbs: Thumbs::new(show),
            thumbs_at: None,
            strip: None,
            bar: vec![],
            carriers: vec![],
            pop: None,
            sheet: None,
            menu: None,
            tip: None,
            cargo: None,
            target: None,
            leaving: vec![],
            fading_drags: vec![],
            shot_flight: None,
            held: None,
            region: vec![],
            side: Side::Here,
            alone: false,
            unseen: false,
            kept_off: false,
            hide_at: None,
        };
        win::visible(show, true);
        win::visible(input, true);
        Ok(o)
    }
    fn shadow(st: &State) -> f32 {
        if st.pal.dark {
            1.0
        } else {
            0.55
        }
    }
    /// Pixels of the window as units of the interface.
    pub fn point(&self, x: i32, y: i32) -> (f32, f32) {
        (x as f32 / self.scale, y as f32 / self.scale)
    }

    /// Glass made of a blurred picture of the wallpaper; `None` for live blur or a plain colour.
    /// `liquid`: islands are clear and bend what is behind them.
    pub fn restyle(&mut self, st: &State, motion: Motion, solid: bool, wall: Option<&Rc<Bitmap>>, liquid: bool, band: Option<&Rc<Bitmap>>) -> Result<()> {
        let backdrop = match wall {
            _ if solid => Backdrop::Solid,
            Some(b) => {
                let l = self.gfx.layer()?;
                l.paint(b.w as f32, b.h as f32, 1.0, |p| p.image(b, p.area(), 0.0, 1.0))?;
                l.stretch()?;
                let brush = l.brush().cast()?;
                self.wall = Some(l);
                Backdrop::Wallpaper(brush)
            }
            None => Backdrop::Live,
        };
        self.dim = Self::shadow(st);
        self.style = GlassStyle::new(&self.gfx, backdrop, self.scale, self.dim)?;
        self.liquid = None;
        // It does without the blur of Windows, so that may be switched off.
        if liquid {
            // Where the system does not lend its pictures the islands are frosted like the rest.
            let still = |desktop: isize| {
                let (b, a) = (band?, self.row(st));
                let l = self.gfx.layer().ok()?;
                let y = if st.cfg.bar.edge == Edge::Bottom { self.m.h as f32 - b.h as f32 - a.y } else { -a.y };
                l.paint(a.w, a.h, 1.0, |p| p.image(b, rect(0.0, y, b.w as f32, b.h as f32), 0.0, 1.0)).ok()?;
                Some(Still::new(desktop, l))
            };
            let behind = wins::desktop().and_then(|d| Behind::new(&self.gfx, self.show, (self.m.x, self.m.y), self.row(st), d, still(d.0)).ok()).map(Rc::new);
            if let Some(b) = behind {
                self.liquid = Some((GlassStyle::new(&self.gfx, Backdrop::Liquid(b.clone()), self.scale, Self::shadow(st) * 0.6)?, b));
                self.scenery();
            }
        }
        self.frosted.clear();
        let floating = [(Some(Slot::Pop), &self.pop), (Some(Slot::Sheet), &self.sheet), (Some(Slot::Menu), &self.menu), (None, &self.tip)];
        let mut pieces: Vec<(Piece, Rect)> = floating.into_iter().filter_map(|(p, s)| Some((p, s.as_ref()?.rect))).collect();
        pieces.extend(self.bar.iter().filter(|(i, s)| !Self::in_row(st, *i, &s.what)).map(|(i, s)| (Some(Slot::Bar(*i)), s.rect)));
        for (piece, r) in pieces {
            self.frost(piece, &[r], piece == Some(Slot::Bar(Island::Pill)) && Self::level(st));
        }
        self.focus_lens(st, motion)?;
        let cx = Cx { gfx: &self.gfx, st, motion, ctx: self.ctx, scale: self.scale, lens: &self.lens };
        for (i, s) in &mut self.bar {
            let style = Self::made_of(&self.style, &self.liquid, &self.frosted, st, *i, &s.what);
            s.redo(&cx, style)?;
        }
        for (piece, s) in [(Some(Slot::Pop), &mut self.pop), (Some(Slot::Sheet), &mut self.sheet), (Some(Slot::Menu), &mut self.menu), (None, &mut self.tip)] {
            if let Some(s) = s {
                s.redo(&cx, Self::frosted(&self.style, &self.frosted, piece))?;
            }
        }
        if let Some(s) = &mut self.cargo {
            s.redo(&cx, &self.style)?;
        }
        self.target = None;
        Ok(())
    }

    /// Fit the lens to the size of the apps.
    fn focus_lens(&self, st: &State, motion: Motion) -> Result<()> {
        let grow = if st.cfg.bar.magnify && !motion.reduced { layout::GROWTH } else { 1.0 };
        let slot = views::bar::slot(self.ctx.icon);
        self.lens.tune(slot * layout::REACH * self.scale, grow, self.ctx.icon / slot)
    }

    /// Have liquid glass ready for a piece that is, or goes, here. Only as much of the screen is drawn again
    /// as that: it is what it costs. Says whether it is another one than before.
    fn frost(&mut self, piece: Piece, parts: &[Rect], thin: bool) -> bool {
        let screen = rect(0.0, 0.0, self.m.w as f32, self.m.h as f32);
        let within = |a: &Rect, r: &Rect| r.x >= a.x && r.y >= a.y && r.right() <= a.right() && r.bottom() <= a.bottom();
        let all = parts.iter().map(|r| px(*r, self.scale).inset(-16.0, -16.0)).reduce(|a, b| {
            let (x, y) = (a.x.min(b.x), a.y.min(b.y));
            rect(x, y, a.right().max(b.right()) - x, a.bottom().max(b.bottom()) - y)
        });
        let Some(mut all) = all.filter(|_| self.liquid.is_some()) else { return false };
        if piece.is_none() {
            // It runs along the row with the pointer.
            (all.x, all.w) = (screen.x, screen.w);
        }
        let (x, y) = (all.x.max(screen.x).floor(), all.y.max(screen.y).floor());
        let all = rect(x, y, (all.right().min(screen.right()) - x).ceil(), (all.bottom().min(screen.bottom()) - y).ceil());
        if all.w <= 0.0 || all.h <= 0.0 || self.frosted.iter().rfind(|f| f.0 == piece).is_some_and(|f| matches!(f.1.backdrop, Backdrop::Thin(_)) == thin && within(&f.2.area, &all)) {
            return false;
        }
        let made = wins::desktop().and_then(|d| Behind::new(&self.gfx, self.show, (self.m.x, self.m.y), all, d, None).ok()).map(Rc::new);
        let Some(b) = made else { return false };
        let (backdrop, dim) = if thin { (Backdrop::Thin(b.clone()), self.dim * 0.4) } else { (Backdrop::Frosted(b.clone()), self.dim) };
        let Ok(style) = GlassStyle::new(&self.gfx, backdrop, self.scale, dim) else { return false };
        self.look_behind(&b);
        self.frosted.push((piece, style, b));
        true
    }
    fn frosted<'a>(style: &'a GlassStyle, frosted: &'a [(Piece, GlassStyle, Rc<Behind>)], piece: Piece) -> &'a GlassStyle {
        frosted.iter().rfind(|f| f.0 == piece).map_or(style, |f| &f.1)
    }
    /// Does the pill say how loud or how bright it is?
    fn level(st: &State) -> bool {
        matches!(st.pill(), Pill::Volume | Pill::Light)
    }
    fn in_row(st: &State, i: Island, what: &What) -> bool {
        matches!(what, What::Island(_)) && st.cfg.bar.order.contains(&i)
    }
    /// Islands of the row are clear; what floats has text to read, so that has a soft middle.
    fn made_of<'a>(style: &'a GlassStyle, liquid: &'a Option<(GlassStyle, Rc<Behind>)>, frosted: &'a [(Piece, GlassStyle, Rc<Behind>)], st: &State, i: Island, what: &What) -> &'a GlassStyle {
        match liquid {
            Some(l) if Self::in_row(st, i, what) => &l.0,
            _ => Self::frosted(style, frosted, Some(Slot::Bar(i))),
        }
    }
    /// The part of the overlay the row lies in, in pixels.
    fn row(&self, st: &State) -> Rect {
        let h = views::bar::thick(st);
        let y = if st.cfg.bar.edge == Edge::Bottom { self.ctx.h - layout::EDGE - h } else { layout::EDGE };
        let r = px(rect(0.0, y, self.ctx.w, h), self.scale);
        rect(0.0, r.y - 1.0, self.m.w as f32, r.h + 2.0)
    }
    /// How many lines of the wallpaper lie below the row and beyond it, down to the edge.
    pub fn band(&self, st: &State) -> u32 {
        let r = self.row(st);
        (if st.cfg.bar.edge == Edge::Bottom { self.m.h as f32 - r.y } else { r.bottom() }).ceil().max(1.0) as u32
    }
    /// Look again at what is behind liquid glass.
    pub fn scenery(&self) {
        let row = self.liquid.iter().filter(|_| self.side != Side::Gone).map(|l| &l.1);
        row.chain(self.frosted.iter().map(|f| &f.2)).for_each(|b| self.look_behind(b));
    }
    fn look_behind(&self, b: &Behind) {
        let a = b.area.offset(self.m.x as f32, self.m.y as f32);
        b.show(&wins::behind((a.x as i32, a.y as i32, a.right() as i32, a.bottom() as i32), 0));
    }

    /// Keep maximised windows off the bar.
    pub fn reserve(&mut self, st: &State, on: bool) {
        if !on {
            self.strip = None;
            return;
        }
        let height = (layout::strip(st) * self.scale).round() as i32;
        self.strip.get_or_insert_with(|| Strip::new(self.show, win::STRIP)).set(&self.m, st.cfg.bar.edge == Edge::Top, height);
    }
    /// The part of the monitor the bar needs, down to the edge: `left, top, right, bottom`.
    pub fn area(&self, st: &State) -> (i32, i32, i32, i32) {
        let (m, h) = (&self.m, ((views::bar::thick(st) + layout::EDGE) * self.scale).round() as i32);
        match st.cfg.bar.edge {
            Edge::Bottom => (m.x, m.y + m.h - h, m.x + m.w, m.y + m.h),
            Edge::Top => (m.x, m.y, m.x + m.w, m.y + h),
        }
    }
    pub fn forget_strip(&mut self) {
        self.strip = None;
    }

    /// Bring everything on this screen in line with the state.
    pub fn refresh(&mut self, st: &State, motion: Motion, shown: &Shown, dirty: u32) -> Result<()> {
        let sh = self.gfx.shared.clone();
        let mine = |p: &Option<Panel>| p.clone().filter(|p| p.monitor == self.m.id);
        let (panel, menu, tip) = (mine(&shown.panel), mine(&shown.menu), mine(&shown.picker).or_else(|| mine(&shown.tip)));
        let grown = panel.as_ref().and_then(|p| Some((grows_from(st, &p.what)?, views::size(st, &sh, self.ctx, &p.what))));
        let icon = self.ctx.icon;
        let mut places = layout::islands(st, &sh, &mut self.ctx, grown);
        let resized = icon != self.ctx.icon;
        if resized {
            self.focus_lens(st, motion)?;
        }
        // Adding a pin changes the width of the whole bar. Keep the switches under the pointer.
        if matches!(panel.as_ref().map(|p| &p.what), Some(What::Quick(Quick::Tray))) {
            let old = self.surface(Slot::Bar(Island::Status)).filter(|s| s.what == What::Quick(Quick::Tray));
            if let (Some(old), Some((_, new))) = (old, places.iter().find(|p| p.0 == Island::Status)) {
                let dx = old.rect.x - new.x;
                places.retain_mut(|(i, r)| {
                    r.x += dx;
                    *i == Island::Status || (r.x >= layout::MARGIN && r.right() <= self.ctx.w - layout::MARGIN)
                });
            }
        }
        // Notifications stay in their corner.
        let news = st.pill() == Pill::Toast && !st.cfg.bar.order.contains(&Island::Pill);
        if self.alone && !news {
            if let Some(p) = places.iter_mut().find(|p| p.0 == Island::Pill) {
                p.1.x = ((self.ctx.w - p.1.w) / 2.0).round();
            }
        }
        if let Some((i, x)) = shown.held {
            if let Some(p) = places.iter_mut().find(|p| p.0 == i) {
                p.1.x = x - p.1.w / 2.0;
            }
        }
        let what_of = |i: Island| panel.as_ref().map(|p| &p.what).filter(|_| grown.is_some_and(|(owner, _)| owner == i)).cloned().unwrap_or(What::Island(i));
        // The bend is made for one height.
        let mut other = vec![];
        for (i, r) in places.iter().filter(|(i, _)| !Self::in_row(st, *i, &what_of(*i))) {
            let was = self.bar.iter().find(|b| b.0 == *i).map(|b| b.1.rect);
            if self.frost(Some(Slot::Bar(*i)), &was.into_iter().chain([*r]).collect::<Vec<_>>(), *i == Island::Pill && Self::level(st) && what_of(*i) == What::Island(*i))
                || was.is_some_and(|w| w.h != r.h)
            {
                other.push(*i);
            }
        }
        let bottom = st.cfg.bar.edge == Edge::Bottom;
        let edge = if bottom { (0.5, 1.0) } else { (0.5, 0.0) };
        let cx = Cx { gfx: &self.gfx, st, motion, ctx: self.ctx, scale: self.scale, lens: &self.lens };
        let size = (self.m.w as f32, self.m.h as f32);
        let first = self.bar.is_empty();
        let unseen = std::mem::take(&mut self.unseen);

        let mut old = std::mem::take(&mut self.bar);
        for (i, r) in &places {
            let what = what_of(*i);
            match old.iter().position(|b| b.0 == *i) {
                Some(k) => {
                    let (_, mut s) = old.remove(k);
                    let held = shown.held.is_some_and(|h| h.0 == *i);
                    let opens = matches!(s.what, What::Island(_)) && !matches!(what, What::Island(_));
                    // Growing swings a little, going back does not.
                    let spring = match panel {
                        _ if held || unseen => None,
                        None if r.w <= s.rect.w && r.h <= s.rect.h => motion.retreat(),
                        _ => motion.panel(),
                    };
                    let closes = !matches!(s.what, What::Island(_)) && matches!(what, What::Island(_));
                    s.update(&cx, &what, *r, dirty, spring)?;
                    if resized && *i == Island::Apps {
                        s.redo(&cx, Self::made_of(&self.style, &self.liquid, &self.frosted, st, *i, &what))?;
                    } else if opens || closes || other.contains(i) {
                        s.glass.style(Self::made_of(&self.style, &self.liquid, &self.frosted, st, *i, &what), &st.pal)?;
                    }
                    if opens || held {
                        s.glass.lift(0.0, motion.feedback())?;
                        // Panels lie above the other islands.
                        if let Some((_, c)) = self.carriers.iter().find(|c| c.0 == *i) {
                            self.bars.Children()?.Remove(&c.visual)?;
                            self.bars.Children()?.InsertAtTop(&c.visual)?;
                        }
                    }
                    if *i == Island::Apps {
                        s.page.turn(&cx, panel.as_ref().is_some_and(|p| p.what == What::Start))?;
                    }
                    self.bar.push((*i, s));
                }
                None => {
                    let s = Surface::new(&cx, Self::made_of(&self.style, &self.liquid, &self.frosted, st, *i, &what), size, &what, *r, edge)?;
                    if *i == Island::Apps {
                        self.lens.widen(&s.glass)?;
                    }
                    let c = Carrier::new(&self.gfx, &s.glass)?;
                    self.bars.Children()?.InsertAtTop(&c.visual)?;
                    if first || !self.side.shows(*i) {
                        c.stow()?;
                        s.glass.show()?;
                    } else {
                        // A notification comes from the edge of the screen.
                        let from = if *i == Island::Pill && news { rect(self.ctx.w, r.y, 0.0, r.h) } else { *r };
                        s.glass.pop_in(px(from, self.scale).center_point(), motion.popover())?;
                    }
                    self.carriers.push((*i, c));
                    self.bar.push((*i, s));
                }
            }
        }
        for (i, s) in old {
            s.glass.pop_out(motion.popover())?;
            let c = self.carriers.iter().position(|c| c.0 == i).map(|k| self.carriers.remove(k).1);
            self.leaving.push((s, c));
        }

        if first {
            self.carry(st, motion, None, |i| self.side.shows(i).then_some(true));
        }

        // What floats: at most one popover, one sheet, one menu, one tooltip.
        let floating = |p: &Option<Panel>, sheet: bool| p.clone().filter(|p| grown.is_none() && in_the_middle(&p.what) == sheet);
        let apps = places.iter().find(|i| i.0 == Island::Apps && st.cfg.bar.magnify).map(|i| i.1);
        let ctx = self.ctx;
        let rect_of = |p: &Panel| {
            let s = views::size(st, &sh, ctx, &p.what);
            match &p.what {
                w if in_the_middle(w) => layout::middle(ctx, s),
                What::Menu(_) => layout::at(st, ctx, p.from.x, p.from.y, s),
                // Magnified apps reach above the bar.
                What::Tip(_) => layout::above(st, ctx, p.from, s, if apps.is_some_and(|a| a.contains(p.from.cx(), p.from.cy())) { 4.0 + layout::rise(st) } else { 9.0 }),
                w if (st.cfg.bar.floating_panels || st.cfg.bar.corners) && panel_owner(w).is_some() => layout::popover(st, ctx, p.from, s),
                What::Windows(_) if apps.is_some() => layout::above(st, ctx, p.from, s, 6.0 + layout::rise(st)),
                _ => layout::above(st, ctx, p.from, s, 10.0),
            }
        };
        let wanted = [(Some(Slot::Pop), floating(&panel, false)), (Some(Slot::Sheet), floating(&panel, true)), (Some(Slot::Menu), menu.clone()), (None, tip.clone())];
        let anew = wanted.map(|(piece, p)| {
            let Some(p) = p else { return false };
            let old = match piece {
                Some(Slot::Pop) => &self.pop,
                Some(Slot::Sheet) => &self.sheet,
                Some(_) => &self.menu,
                None => &self.tip,
            };
            // One already there moves from where it is.
            let (was, r) = (old.as_ref().map(|s| s.rect), rect_of(&p));
            self.frost(piece, &was.into_iter().chain([r]).collect::<Vec<_>>(), false)
        });
        let cx = Cx { gfx: &self.gfx, st, motion, ctx: self.ctx, scale: self.scale, lens: &self.lens };
        let slots = [
            (Some(Slot::Pop), &mut self.pop, floating(&panel, false), edge),
            (Some(Slot::Sheet), &mut self.sheet, floating(&panel, true), (0.5, 0.5)),
            (Some(Slot::Menu), &mut self.menu, menu, (0.0, 0.0)),
            (None, &mut self.tip, tip, edge),
        ];
        for ((piece, slot, want, anchor), anew) in slots.into_iter().zip(anew) {
            let style = Self::frosted(&self.style, &self.frosted, piece);
            match (slot.as_mut(), want) {
                (Some(s), Some(p)) => {
                    let r = rect_of(&p);
                    let jump = matches!(p.what, What::Menu(_)) && s.what != p.what;
                    s.update(&cx, &p.what, r, dirty, if jump { None } else { motion.follow().filter(|_| s.what == p.what).or(motion.panel()) })?;
                    if s.glass.set_edge(views::edge(&p.what)) || anew {
                        s.glass.style(style, &st.pal)?;
                    }
                }
                (None, Some(p)) => {
                    let r = rect_of(&p);
                    let s = Surface::new(&cx, style, size, &p.what, r, anchor)?;
                    self.panels.Children()?.InsertAtTop(&s.glass.root)?;
                    let at = match &p.what {
                        What::Menu(_) => (p.from.x, p.from.y),
                        _ if anchor == (0.5, 0.5) => (r.cx(), r.cy()),
                        _ => (p.from.cx(), if bottom { r.bottom() } else { r.y }),
                    };
                    let time = if p.what == What::Switcher { motion.popover().mul_f32(0.6) } else { motion.popover() };
                    s.glass.pop_in((at.0 * self.scale, at.1 * self.scale), time)?;
                    *slot = Some(s);
                }
                (Some(_), None) => {
                    let s = slot.take().unwrap();
                    s.glass.pop_out(motion.popover().mul_f32(0.8))?;
                    self.leaving.push((s, None));
                }
                (None, None) => {}
            }
        }
        self.haul(st, motion, shown.cargo.as_ref(), dirty)?;
        if self.cargo.is_none() {
            self.pictures(motion);
        }
        self.mask(st);
        Ok(())
    }

    /// The picture of a carried window, if any of it is on this screen.
    fn card(&self, c: &Cargo) -> Option<Rect> {
        let (x, y) = self.point(c.at.0 - self.m.x, c.at.1 - self.m.y);
        let (w, h) = views::widgets::PREVIEW;
        let r = rect(x - c.grip.0, y - c.grip.1, w, h);
        (r.right() > 0.0 && r.x < self.ctx.w && r.bottom() > 0.0 && r.y < self.ctx.h).then_some(r)
    }
    pub fn concerns(&self, c: &Cargo) -> bool {
        c.to.is_some_and(|l| l.monitor == self.m.id) || self.card(c).is_some()
    }
    /// The pointer moves with a window, or without one again. Screens next to each other each show
    /// their part of the picture.
    pub fn haul(&mut self, st: &State, motion: Motion, cargo: Option<&Cargo>, dirty: u32) -> Result<()> {
        if cargo.is_none() && self.cargo.is_none() && self.target.is_none() {
            return Ok(());
        }
        let cx = Cx { gfx: &self.gfx, st, motion, ctx: self.ctx, scale: self.scale, lens: &self.lens };
        let size = (self.m.w as f32, self.m.h as f32);
        let card = cargo.and_then(|c| Some((What::Carried(c.win), self.card(c)?)));
        match (self.cargo.as_mut(), &card) {
            (Some(s), Some((what, r))) => s.update(&cx, what, *r, dirty, None)?,
            (None, Some((what, r))) => {
                // At once: it takes the place of what the pointer was on.
                let s = Surface::new(&cx, &self.style, size, what, *r, (0.0, 0.0))?;
                self.panels.Children()?.InsertAtTop(&s.glass.root)?;
                s.glass.show()?;
                self.cargo = Some(s);
            }
            (Some(_), None) => {
                let s = self.cargo.take().unwrap();
                s.glass.pop_out(motion.popover())?;
                self.leaving.push((s, None));
                self.thumbs.clear();
            }
            (None, None) => {}
        }
        if self.cargo.is_some() {
            self.thumbs_at = None;
            let list = self.wanted_pictures();
            self.thumbs.show(&list, 9.0 * self.scale);
        }

        let k = self.scale;
        let to = cargo.and_then(|c| c.to).filter(|l| l.monitor == self.m.id).map(|l| l.seen.offset(-self.m.x as f32, -self.m.y as f32).inset(3.0 * k, 3.0 * k));
        match (to, &self.target) {
            (Some(to), t) => {
                if t.is_none() {
                    let accent = st.pal.accent;
                    let f = [Frame::new(&self.gfx, size, (2.0 * k).round(), accent)?, Frame::new(&self.gfx, size, 0.0, accent.alpha(0.12))?];
                    for f in &f {
                        self.panels.Children()?.InsertAtBottom(&f.visual)?;
                    }
                    self.target = Some(f);
                }
                for f in self.target.iter().flatten() {
                    // It opens out of the picture.
                    if let (None, Some((_, r))) = (f.at(), &card) {
                        f.go(px(*r, k), 15.0 * k, None, motion.popover())?;
                    }
                    f.go(to, 11.0 * k, motion.follow(), motion.popover())?;
                }
            }
            (None, Some(t)) => {
                for f in t {
                    f.hide(motion.popover())?;
                }
            }
            (None, None) => {}
        }
        Ok(())
    }
    /// The open popover and what is between it and the edge, on the desktop.
    pub fn nest(&self, st: &State) -> Option<Rect> {
        let r = self.pop.as_ref()?.rect;
        let r = if st.cfg.bar.edge == Edge::Bottom { rect(r.x, r.y, r.w, self.ctx.h - r.y) } else { rect(r.x, 0.0, r.w, r.bottom()) };
        Some(px(r, self.scale).offset(self.m.x as f32, self.m.y as f32))
    }
    /// Live pictures of windows belong to the compositor, not to our glass, so they are placed by hand.
    fn pictures(&mut self, motion: Motion) {
        let list = self.wanted_pictures();
        if list.is_empty() {
            self.thumbs.clear();
            self.thumbs_at = None;
        } else {
            self.thumbs_at = Some(Instant::now() + if self.sheet.is_some() { motion.content_out() / 2 } else { motion.popover() });
        }
    }
    fn wanted_pictures(&self) -> Vec<(isize, Rect, Option<(i32, i32)>)> {
        let k = self.scale;
        [&self.sheet, &self.pop, &self.cargo].into_iter().flatten().flat_map(|s| s.page.out.thumbs.iter().map(move |(h, r)| (*h, px(r.offset(s.rect.x, s.rect.y), k), wins::resting_size(*h)))).collect()
    }

    /// Take clicks exactly where there is glass.
    fn mask(&mut self, st: &State) {
        let k = self.scale;
        let mut v: Vec<_> = vec![];
        if self.side != Side::Here && !self.kept_off {
            // A thread at the edge brings the bar back.
            let strip = (2.0 * k).round().max(2.0) as i32;
            let y = if st.cfg.bar.edge == Edge::Bottom { self.m.h - strip } else { 0 };
            v.push((0, y, self.m.w, y + strip, 0));
        }
        let resting: Vec<Rect> = self.bar.iter().filter(|b| self.side.shows(b.0) && matches!(b.1.what, What::Island(_))).map(|b| b.1.rect).collect();
        for r in resting {
            let r = px(self.to_the_edge(st, r), k);
            v.push((r.x as i32, r.y as i32, r.right() as i32, r.bottom() as i32, 0));
        }
        if let Some(r) = self.island(Island::Apps).filter(|_| self.magnified) {
            let r = px(self.reach(st, r), k);
            v.push((r.x as i32, r.y as i32, r.right() as i32, r.bottom() as i32, 0));
        }
        for s in self.bar.iter().filter(|b| self.side.shows(b.0)).map(|b| &b.1).chain([&self.pop, &self.sheet, &self.menu].into_iter().flatten()) {
            let r = px(s.rect, k);
            v.push((r.x as i32, r.y as i32, r.right() as i32, r.bottom() as i32, (views::radius(&s.what, s.rect.h) * k) as i32));
        }
        if v != self.region {
            win::region(self.input, &v);
            self.region = v;
        }
    }

    /// The part between the middle of an island and the edge of the screen. It belongs to the island
    /// too: the edge is easy to hit, and the pointer is there when it has called the bar.
    fn to_the_edge(&self, st: &State, r: Rect) -> Rect {
        match st.cfg.bar.edge {
            Edge::Bottom => rect(r.x, r.cy(), r.w, self.ctx.h - r.cy()),
            Edge::Top => rect(r.x, 0.0, r.w, r.cy()),
        }
    }

    /// The apps together with what of them stands out while they are magnified.
    fn reach(&self, st: &State, r: Rect) -> Rect {
        let up = layout::rise(st);
        rect(r.x, if st.cfg.bar.edge == Edge::Bottom { r.y - up } else { r.y }, r.w, r.h + up)
    }

    /// The places whose list changed under its chrome since anyone asked.
    pub fn swapped(&mut self) -> Vec<Slot> {
        let mut out = vec![];
        for (i, s) in &mut self.bar {
            if std::mem::take(&mut s.swapped) {
                out.push(Slot::Bar(*i));
            }
        }
        for (slot, s) in [(Slot::Pop, &mut self.pop), (Slot::Sheet, &mut self.sheet), (Slot::Menu, &mut self.menu)] {
            if let Some(s) = s {
                if std::mem::take(&mut s.swapped) {
                    out.push(slot);
                }
            }
        }
        for s in [&mut self.tip, &mut self.cargo].into_iter().flatten() {
            s.swapped = false;
        }
        out
    }
    pub fn surface(&self, s: Slot) -> Option<&Surface> {
        match s {
            Slot::Menu => self.menu.as_ref(),
            Slot::Sheet => self.sheet.as_ref(),
            Slot::Pop => self.pop.as_ref(),
            Slot::Bar(i) => self.bar.iter().find(|b| b.0 == i).map(|b| &b.1),
        }
    }
    /// Do something to a surface that may paint.
    pub fn with<R>(&mut self, st: &State, motion: Motion, s: Slot, f: impl FnOnce(&Cx, &mut Surface) -> R) -> Option<R> {
        let cx = Cx { gfx: &self.gfx, st, motion, ctx: self.ctx, scale: self.scale, lens: &self.lens };
        let surface = match s {
            Slot::Menu => self.menu.as_mut(),
            Slot::Sheet => self.sheet.as_mut(),
            Slot::Pop => self.pop.as_mut(),
            Slot::Bar(i) => self.bar.iter_mut().find(|b| b.0 == i).map(|b| &mut b.1),
        }?;
        Some(f(&cx, surface))
    }
    /// What is at a point, from the top layer down.
    pub fn hit(&self, st: &State, x: f32, y: f32) -> Option<(Slot, Option<Place>)> {
        let mut slots = vec![Slot::Menu, Slot::Sheet, Slot::Pop];
        // An open panel covers its neighbours.
        let (open, rest): (Vec<_>, Vec<_>) = self.bar.iter().filter(|b| self.side.shows(b.0)).partition(|b| !matches!(b.1.what, What::Island(_)));
        slots.extend(open.into_iter().chain(rest).map(|b| Slot::Bar(b.0)));
        slots.into_iter().find_map(|s| {
            let f = self.surface(s)?;
            let below = || matches!(f.what, What::Island(_)).then(|| self.to_the_edge(st, f.rect)).filter(|e| e.contains(x, y)).map(|_| (x - f.rect.x, f.rect.h / 2.0));
            let grown = || (s == Slot::Bar(Island::Apps) && self.magnified && self.reach(st, f.rect).contains(x, y)).then_some((x - f.rect.x, f.rect.h / 2.0));
            let (lx, ly) = f.local(x, y).or_else(below).or_else(grown)?;
            Some((s, f.page.hit(lx, ly)))
        })
    }
    pub fn spot(&self, s: Slot, p: Place) -> Option<(&Spot, Rect)> {
        let f = self.surface(s)?;
        Some((f.page.spot(p)?, f.page.place(p)?.offset(f.rect.x, f.rect.y)))
    }
    pub fn island(&self, i: Island) -> Option<Rect> {
        self.bar.iter().find(|b| b.0 == i).map(|b| b.1.rect)
    }

    /// The pointer is over the apps, at `x` in units of the interface, or no longer there.
    pub fn magnify(&mut self, st: &State, x: Option<f32>, motion: Motion) {
        self.magnified = x.is_some() && st.cfg.bar.magnify;
        self.mask(st);
        let _ = match x {
            Some(x) => {
                let left = self.island(Island::Apps).map_or(0.0, |r| r.x);
                self.lens.follow((x - left) * self.scale)
            }
            None => Ok(()),
        }
        .and_then(|_| self.lens.strength(x.is_some() as u8 as f32, motion.popover()));
    }
    pub fn lens_to(&self, x: f32) {
        let left = self.island(Island::Apps).map_or(0.0, |r| r.x);
        let _ = self.lens.follow((x - left) * self.scale);
    }

    pub fn levels(&self, v: &[f32; 5], time: Duration) {
        for (_, s) in &self.bar {
            s.page.levels(v, time);
        }
    }
    pub fn has_wave(&self) -> bool {
        self.bar.iter().any(|b| self.side.shows(b.0) && b.1.page.has_wave())
    }

    /// Send islands over the edge (`false`) or bring them back (`true`), in a wave that starts at
    /// `from`, a place along the bar, or ends there. Returns how long the last one is on its way.
    fn carry(&self, st: &State, motion: Motion, from: Option<f32>, which: impl Fn(Island) -> Option<bool>) -> Duration {
        let cx = Cx { gfx: &self.gfx, st, motion, ctx: self.ctx, scale: self.scale, lens: &self.lens };
        let x = from.unwrap_or(self.ctx.w / 2.0);
        let dy = if st.cfg.bar.edge == Edge::Bottom { 76.0 } else { -76.0 } * self.scale;
        // The pill alone comes out from below itself.
        let far = |r: Rect| if self.alone { 0.0 } else { (r.x - x).max(x - r.right()).max(0.0) };
        let list: Vec<_> = self.bar.iter().filter_map(|(i, s)| Some((*i, s, &self.carriers.iter().find(|c| c.0 == *i)?.1, which(*i)?))).collect();
        let (first, last) = list.iter().map(|l| far(l.1.rect)).fold((f32::MAX, 0.0f32), |a, f| (a.0.min(f), a.1.max(f)));
        let mut longest = Duration::ZERO;
        for (i, s, c, on) in list {
            let f = far(s.rect);
            // Gathered under the pointer, from where they spread out.
            let pull = if self.alone { 0.0 } else { ((x - s.rect.cx()) * 0.24).clamp(-150.0, 150.0) * self.scale };
            let _ = if on {
                let after = motion.wave(f - first);
                if i == Island::Apps {
                    let _ = s.page.emerge(&cx, x - s.rect.x, after);
                }
                // What grows from less swings further, so the place of the pointer stands out.
                let near = (1.0 - f / 600.0).max(0.0);
                c.enter(Away { x: pull, y: dy, scale: 0.66 - 0.36 * near }, motion.emerge(near), after, motion.content_out())
            } else {
                // The furthest go first, the last one is where the pointer was.
                let after = motion.wave((last - f) * 0.4);
                longest = longest.max(after);
                c.leave(Away { x: pull * 0.6, y: dy, scale: 0.72 }, motion.sink(), after, motion.popover())
            };
        }
        longest + motion.popover()
    }

    /// Step aside, or come back. `from`: where along the bar the pointer is, if it is on this screen.
    pub fn step_aside(&mut self, st: &State, motion: Motion, side: Side, from: Option<f32>) {
        let was = std::mem::replace(&mut self.side, side);
        if was == side {
            return;
        }
        if side.shows(Island::Pill) {
            let alone = side == Side::Pill;
            self.unseen |= !was.shows(Island::Pill) && self.alone != alone;
            self.alone = alone;
        }
        let time = self.carry(st, motion, from, |i| Some(side.shows(i)).filter(|on| *on != was.shows(i)));
        if side == Side::Gone {
            // Gone from the screen altogether, so the system can hand it to the video or the game.
            self.hide_at = Some(Instant::now() + time + Duration::from_millis(60));
            if !self.kept_off {
                win::raise(self.input);
            }
        } else if was == Side::Gone {
            self.wake();
        }
        self.mask(st);
    }
    fn wake(&mut self) {
        self.hide_at = None;
        win::visible(self.show, true);
        win::raise(self.show);
        win::raise(self.input);
    }
    /// Leave the edge to what is full screen: neither the pointer nor clicks end up with us there.
    pub fn keep_off(&mut self, st: &State, on: bool) {
        if std::mem::replace(&mut self.kept_off, on) != on {
            self.mask(st);
        }
    }
    /// The pointer touches the edge where the bar is hidden: answer at once.
    pub fn touched(&mut self, st: &State, motion: Motion, x: f32) {
        let time = motion.bloom();
        if time.is_zero() || self.side == Side::Here {
            return;
        }
        if self.side == Side::Gone {
            self.wake();
            self.hide_at = Some(Instant::now() + time);
        }
        let _ = self.touch.at(x * self.scale, if st.cfg.bar.edge == Edge::Bottom { self.m.h as f32 } else { 0.0 }, time);
    }
    /// An island rises to meet the pointer.
    pub fn lift(&self, st: &State, i: Island, up: bool, motion: Motion) {
        let Some(s) = self.surface(Slot::Bar(i)).filter(|s| i != Island::Apps && (!up || matches!(s.what, What::Island(_)))) else { return };
        let dy = if st.cfg.bar.edge == Edge::Bottom { -3.0 } else { 3.0 } * self.scale;
        let _ = s.glass.lift(if up && !motion.reduced { dy.round() } else { 0.0 }, motion.follow());
    }
    /// Would something of this size show here, with the pointer there on the desktop?
    pub fn touches(&self, (w, h): (f32, f32), at: (i32, i32)) -> bool {
        // As it leans, it takes a little more.
        let (x, y, r) = (at.0 - self.m.x, at.1 - self.m.y, (w.max(h) * self.scale) as i32 + 40);
        x > -r && x < self.m.w + r && y > -r && y < self.m.h + r
    }
    /// Something of the stash hangs on the pointer. Screens next to each other show their part of it.
    pub fn hold(&mut self, motion: Motion, b: &Bitmap, size: (f32, f32), at: (i32, i32), lean: f32) -> Result<()> {
        let k = self.scale;
        if self.held.is_none() {
            if !self.touches(size, at) {
                return Ok(());
            }
            let (w, h) = ((size.0 * k).round(), (size.1 * k).round());
            // By its lower part, so that the place it goes to can be seen.
            let v = Held::new(&self.gfx, b, (w, h), (w / 2.0, h * 0.86), k, motion.follow())?;
            self.panels.Children()?.InsertAtTop(&v.root)?;
            self.held = Some(v);
            // Over windows that stay on top as well.
            self.raise();
        }
        let v = self.held.as_ref().unwrap();
        v.at((at.0 - self.m.x) as f32, (at.1 - self.m.y) as f32)?;
        v.lean(lean, motion.swing())
    }
    /// The button is up. What was held goes into the program below, or is gone at once.
    pub fn let_go(&mut self, motion: Motion, gently: bool) {
        let Some(v) = self.held.take() else { return };
        let time = if gently { motion.popover() } else { Duration::ZERO };
        if !time.is_zero() {
            let _ = v.leave(motion.retreat(), time);
        }
        self.fading_drags.push((v.root, Instant::now() + time));
    }
    pub fn end_flight(&mut self) -> bool {
        let Some(v) = self.shot_flight.take() else { return false };
        let _ = self.panels.Children().and_then(|c| c.Remove(&v));
        true
    }
    /// The picture of a screenshot flies from the pointer into the pill. Says when it is there; `None`
    /// if it cannot go.
    pub fn fly(&mut self, st: &State, motion: Motion, f: &Flight) -> Option<Duration> {
        if st.pill() != Pill::Shot {
            return None;
        }
        let (b, at) = (&f.picture, f.at);
        let time = motion.flight();
        let k = self.scale;
        let pill = self.surface(Slot::Bar(Island::Pill)).filter(|s| !time.is_zero() && self.side.shows(Island::Pill) && matches!(s.what, What::Island(_)))?.rect;
        let to = px(views::bar::shot_place(st)?.offset(pill.x, pill.y), k);
        // As large as the pointer can hold, and all of it on the screen.
        let w = (f.width * k).min(self.m.w as f32 / 3.0);
        let h = w * to.h / to.w;
        let on = |at: i32, size: f32, all: i32| (at as f32 - size / 2.0).clamp(12.0 * k, (all as f32 - size - 12.0 * k).max(12.0 * k));
        let from = rect(on(at.0 - self.m.x, w, self.m.w), on(at.1 - self.m.y, h, self.m.h), w, h);
        let v = smooth_compose::play::fly(&self.gfx, b, k, from, to, views::bar::SHOT_ROUND * k, f.fresh, time).ok()?;
        self.panels.Children().and_then(|c| c.InsertAtTop(&v)).ok()?;
        self.shot_flight = Some(v);
        Some(time)
    }
    /// Something has landed in an island: it gives way for a moment.
    pub fn land(&self, i: Island, motion: Motion) {
        if let Some(s) = self.surface(Slot::Bar(i)).filter(|_| !motion.reduced && self.side.shows(i)) {
            let _ = s.glass.press(true, None).and_then(|_| s.glass.press(false, motion.bounce()));
        }
    }
    /// For games: not even the thread at the edge stays.
    pub fn vanish(&self, gone: bool) {
        win::visible(self.input, !gone);
    }

    /// Is this window on its way into its icon, or out of it?
    pub fn pours(&self, win: isize, into: bool) -> bool {
        self.pouring.iter().any(|p| p.win == win && p.into == into)
    }
    /// The movement of this window ends at once.
    pub fn stop_pouring(&mut self, win: isize) {
        self.pouring.retain(|p| {
            let same = p.win == win;
            if same {
                let _ = self.bars.Parent().and_then(|v| v.Children()).and_then(|c| c.Remove(&p.genie.root));
            }
            !same
        });
    }
    /// Let a window run into the icon of its app, or come out of it. `at` is what `wins::frame` says about it. Meanwhile what
    /// is behind it takes its place. Says how long it takes; `None` if it cannot.
    pub fn pour(&mut self, motion: Motion, id: &str, win: isize, at: ([i32; 4], [i32; 4]), into: bool) -> Option<Duration> {
        /// Everything at once, as when the desktop is shown, would only stutter.
        const MOST: usize = 4;
        let time = motion.genie();
        let s = self.surface(Slot::Bar(Island::Apps)).filter(|_| self.side == Side::Here && !time.is_zero() && self.pouring.len() < MOST)?;
        let key = s.page.out.sprites.iter().find(|p| p.key == id)?;
        let icon = px(key.r.offset(s.rect.x, s.rect.y), self.scale);
        self.stop_pouring(win);
        let [l, t, r, b] = at.1;
        let behind: Vec<_> = wins::behind((l, t, r, b), win);
        let g = Genie::new(&self.gfx, self.show, (win, at.0), at.1, (self.m.x, self.m.y), icon, &behind).ok()?;
        self.bars.Parent().ok()?.Children().ok()?.InsertBelow(&g.root, &self.bars).ok()?;
        g.run(into, time).ok()?;
        // The real window is back before its picture goes.
        let until = Instant::now() + time + if into { Duration::ZERO } else { Duration::from_millis(90) };
        self.pouring.push(Pour { win, genie: g, into, until, last: until + SLOW });
        Some(time)
    }

    /// Finish what was scheduled. Returns when to look again.
    pub fn tick(&mut self, now: Instant) -> Option<Instant> {
        let mut next: Option<Instant> = None;
        let mut soon = |t: Option<Instant>| {
            if let Some(t) = t {
                next = Some(next.map_or(t, |n| n.min(t)));
            }
        };
        for s in self.bar.iter_mut().map(|b| &mut b.1).chain([&mut self.pop, &mut self.sheet, &mut self.menu, &mut self.tip, &mut self.cargo].into_iter().flatten()) {
            soon(s.tick(now));
        }
        self.leaving.retain_mut(|(s, c)| {
            let t = s.tick(now);
            soon(t);
            // A surface on its way out lives until its glass is hidden.
            let keep = s.glass.leaving();
            if !keep {
                let _ = match c {
                    Some(c) => self.bars.Children().and_then(|k| k.Remove(&c.visual)),
                    None => self.panels.Children().and_then(|k| k.Remove(&s.glass.root)),
                };
            }
            keep
        });
        // The picture of what is behind costs something, so it goes with the last that needs it.
        if self.leaving.is_empty() && !self.frosted.is_empty() {
            let there = |p: Piece| match p {
                Some(Slot::Pop) => self.pop.is_some(),
                Some(Slot::Sheet) => self.sheet.is_some(),
                Some(Slot::Menu) => self.menu.is_some(),
                Some(Slot::Bar(i)) => self.bar.iter().any(|b| b.0 == i),
                None => self.tip.is_some(),
            };
            let pieces: Vec<Piece> = self.frosted.iter().map(|f| f.0).collect();
            let mut n = 0;
            self.frosted.retain(|f| {
                n += 1;
                there(f.0) && !pieces[n..].contains(&f.0)
            });
        }
        if self.thumbs_at.is_some_and(|t| now >= t) {
            self.thumbs_at = None;
            let list = self.wanted_pictures();
            self.thumbs.show(&list, 9.0 * self.scale);
        }
        soon(self.thumbs_at);
        let panels = &self.panels;
        self.fading_drags.retain(|(v, t)| {
            if now >= *t {
                let _ = panels.Children().and_then(|c| c.Remove(v));
            }
            now < *t
        });
        soon(self.fading_drags.iter().map(|f| f.1).min());
        let below = self.bars.Parent().and_then(|v| v.Children());
        self.pouring.retain_mut(|p| {
            // Its picture stands in for a window that has not come back yet.
            if now >= p.until && now < p.last && !p.into && wins::rests(p.win) {
                p.until = now + Duration::from_millis(30);
            }
            if let (true, Ok(c)) = (now >= p.until, &below) {
                let _ = c.Remove(&p.genie.root);
            }
            now < p.until
        });
        soon(self.pouring.iter().map(|p| p.until).min());
        if self.hide_at.is_some_and(|t| now >= t) {
            self.hide_at = None;
            win::visible(self.show, false);
        }
        soon(self.hide_at);
        next
    }
    pub fn raise(&self) {
        if self.side != Side::Gone {
            win::raise(self.show);
            win::raise(self.input);
        } else if !self.kept_off {
            win::raise(self.input);
        }
    }
}

impl Drop for Overlay {
    fn drop(&mut self) {
        self.thumbs.clear();
        self.strip = None;
        crate::uia::forget(self.input);
        crate::drop::refuse(self.input);
        win::destroy(self.input);
        win::destroy(self.show);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn floating_panels_leave_their_islands_in_place() {
        let look = smooth_platform::util::SystemLook { dark: true, transparency: true, animations: true, h24: true, polish: false, accent: None };
        let mut st = State::new(Default::default(), look);
        assert_eq!(grows_from(&st, &What::Start), None);
        (st.cfg.bar.order, st.cfg.bar.corners) = (Island::ALL.to_vec(), false);
        for floating in [false, true, false] {
            st.cfg.bar.floating_panels = floating;
            for what in [What::Start, What::Home, What::Clips, What::Code, What::Shot, What::Update] {
                assert_eq!(grows_from(&st, &what), (!floating).then_some(Island::Pill));
            }
            assert_eq!(grows_from(&st, &What::Quick(Quick::Main)), (!floating).then_some(Island::Status));
            assert_eq!(grows_from(&st, &What::Widget(Island::Github)), None);
        }
    }
    #[test]
    fn the_bar_leaves_only_when_nobody_needs_it() {
        let away = Scene { away: true, ..Default::default() };
        assert_eq!(Side::of(Scene { news: true, middle: true, ..Default::default() }), Side::Here);
        assert_eq!(Side::of(away), Side::Gone);
        assert_eq!(Side::of(Scene { revealed: true, ..away }), Side::Here);
        assert_eq!(Side::of(Scene { used: true, news: true, ..away }), Side::Here);
        assert_eq!(Side::of(Scene { news: true, middle: true, ..away }), Side::Pill);
        assert_eq!(Side::of(Scene { middle: true, ..away }), Side::Panel);
        assert!(Side::Pill.shows(Island::Pill) && !Side::Pill.shows(Island::Apps));
    }
}
