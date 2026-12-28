//! Liquid glass: what is behind it stays sharp, is drawn in along the edges, and splits a little
//! into its colours there.
//!
//! The compositor has no effect that displaces pixels, so the bend is made of rounded rings, one
//! inside the other. Each shows the scene slightly larger than the one inside it. How much follows the
//! lens profile of Liquid Glass Kit (https://github.com/bilalgursen/liquid-glass, MIT, see NOTICE).
use crate::effect::Effect;
use crate::gfx::{Gfx, Layer};
use smooth_shapes::Rect;
use std::cell::{Cell, RefCell};
use std::ffi::c_void;
use std::rc::{Rc, Weak};
use windows::core::*;
use windows::Graphics::Effects::IGraphicsEffectSource;
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::DirectComposition::IDCompositionDesktopDevice;
use windows::Win32::Graphics::Dwm::*;
use windows::UI::Composition::*;
use windows_numerics::{Vector2, Vector3};

/// A window on the desktop: `left, top, right, bottom`.
pub type Place = (isize, [i32; 4]);

/// A live picture of one other window, as a visual of ours.
pub struct Mirror {
    source: isize,
    at: [i32; 4],
    id: isize,
    pub holder: ContainerVisual,
}
impl Mirror {
    /// `ours` has to be on the screen.
    pub fn new(gfx: &Gfx, ours: isize, (source, at): Place) -> Result<Mirror> {
        let dev: IDCompositionDesktopDevice = gfx.compositor.cast()?;
        let make = crate::thumbs::shared().ok_or(E_NOTIMPL)?;
        let whole = RECT { left: 0, top: 0, right: at[2] - at[0], bottom: at[3] - at[1] };
        let p = DWM_THUMBNAIL_PROPERTIES { dwFlags: crate::thumbs::WHOLE, rcDestination: whole, rcSource: whole, opacity: 255, fVisible: true.into(), ..Default::default() };
        let (mut v, mut id): (*mut c_void, isize) = (std::ptr::null_mut(), 0);
        unsafe {
            make(HWND(ours as _), HWND(source as _), 2, &p, dev.as_raw(), &mut v, &mut id).ok()?;
            if v.is_null() {
                return Err(E_FAIL.into());
            }
            let holder = gfx.compositor.CreateContainerVisual()?;
            let m = Mirror { source, at, id, holder };
            m.holder.Children()?.InsertAtTop(&IUnknown::from_raw(v).cast::<Visual>()?)?;
            Ok(m)
        }
    }
}
impl Drop for Mirror {
    fn drop(&mut self) {
        let _ = self.holder.Children().and_then(|c| c.RemoveAll());
        unsafe {
            let _ = DwmUnregisterThumbnail(self.id);
        }
    }
}

/// What is behind a part of the overlay, live, as something to paint with.
pub struct Scene {
    gfx: Rc<Gfx>,
    win: isize,
    /// Where the overlay is on the desktop.
    origin: (i32, i32),
    /// The part of the overlay it covers.
    pub area: Rect,
    holder: ContainerVisual,
    surface: CompositionVisualSurface,
    shown: RefCell<Vec<Mirror>>,
    /// What was to be shown, and how often some of it could not be.
    asked: RefCell<Vec<Place>>,
    failed: Cell<u8>,
    still: Option<Still>,
    /// Everything painted with it, and for whom.
    brushes: RefCell<Vec<(Weak<Owner>, CompositionSurfaceBrush)>>,
}
/// Whoever paints with a scene keeps this for as long as that is to be seen.
pub struct Owner;
/// Remember one more, and forget those nobody needs any longer.
fn keep<T>(all: &mut Vec<(Weak<Owner>, T)>, of: &Rc<Owner>, one: T) {
    all.retain(|o| o.0.strong_count() > 0);
    all.push((Rc::downgrade(of), one));
}
/// A window that cannot be shown is tried again this often.
const TRIES: u8 = 3;

/// The wallpaper below the glass as a painted picture. As long as nothing else is there it takes the place of
/// the live one, which the graphics card would have to draw again with every change anywhere on the screen.
pub struct Still {
    desktop: isize,
    picture: Layer,
}
impl Still {
    /// `picture` covers the area of the scene.
    pub fn new(desktop: isize, picture: Layer) -> Still {
        Still { desktop, picture }
    }
}

impl Scene {
    /// Fails where this Windows does not lend its pictures.
    pub fn new(gfx: &Rc<Gfx>, win: isize, origin: (i32, i32), area: Rect, desktop: Place, still: Option<Still>) -> Result<Scene> {
        let c = &gfx.compositor;
        let size = Vector2 { X: area.w, Y: area.h };
        let holder = c.CreateContainerVisual()?;
        holder.SetSize(size)?;
        let surface = c.CreateVisualSurface()?;
        surface.SetSourceVisual(&holder)?;
        surface.SetSourceSize(size)?;
        let s = Scene { gfx: gfx.clone(), win, origin, area, holder, surface, shown: RefCell::default(), asked: RefCell::default(), failed: Cell::new(0), still, brushes: RefCell::default() };
        s.show(&[desktop]);
        if s.still.is_none() && s.shown.borrow().is_empty() {
            return Err(E_NOTIMPL.into());
        }
        Ok(s)
    }
    /// Show these windows, the lowest first. Those already there are only moved.
    pub fn show(&self, list: &[Place]) {
        let desktop = self.still.as_ref().map(|s| s.desktop);
        let list: Vec<Place> = list.iter().copied().filter(|p| Some(p.0) != desktop).collect();
        let list = &list[..];
        let mut shown = self.shown.borrow_mut();
        let new = *self.asked.borrow() != list;
        if new {
            self.failed.set(0);
        } else if shown.len() == list.len() || self.failed.get() >= TRIES {
            return;
        }
        *self.asked.borrow_mut() = list.to_vec();
        let size = |r: [i32; 4]| (r[2] - r[0], r[3] - r[1]);
        let put = |m: &mut Mirror, at: [i32; 4]| {
            m.at = at;
            m.holder.SetOffset(Vector3 { X: (at[0] - self.origin.0) as f32 - self.area.x, Y: (at[1] - self.origin.1) as f32 - self.area.y, Z: 0.0 })
        };
        // Most of the time a window is only dragged.
        if shown.len() == list.len() && shown.iter().zip(list).all(|(m, p)| m.source == p.0 && size(m.at) == size(p.1)) {
            shown.iter_mut().zip(list).filter(|(m, p)| m.at != p.1).for_each(|(m, p)| drop(put(m, p.1)));
            return;
        }
        let Ok(kids) = self.holder.Children() else { return };
        let _ = kids.RemoveAll();
        if let Some(s) = &self.still {
            let _ = kids.InsertAtBottom(&s.picture.visual);
        }
        let mut old = std::mem::take(&mut *shown);
        for p in list {
            let same = old.iter().position(|m| m.source == p.0 && size(m.at) == size(p.1));
            let made = same.map(|i| old.remove(i)).or_else(|| Mirror::new(&self.gfx, self.win, *p).ok());
            // A window that is gone by now is not missed.
            let Some(mut m) = made else { continue };
            let _ = put(&mut m, p.1).and_then(|_| kids.InsertAtTop(&m.holder));
            shown.push(m);
        }
        if shown.len() < list.len() {
            self.failed.set(self.failed.get() + 1);
        }
        drop(shown);
        if let Ok(s) = self.now() {
            self.brushes.borrow().iter().filter(|b| b.0.strong_count() > 0).for_each(|b| drop(b.1.SetSurface(&s)));
        }
    }
    /// The live scene, or the painted one while that is all there is.
    fn now(&self) -> Result<ICompositionSurface> {
        match &self.still {
            Some(s) if self.shown.borrow().is_empty() => s.picture.brush().Surface(),
            _ => self.surface.cast(),
        }
    }
    pub(crate) fn brush(&self, of: &Rc<Owner>) -> Result<CompositionSurfaceBrush> {
        let b = self.gfx.compositor.CreateSurfaceBrushWithSurface(&self.now()?)?;
        b.SetStretch(CompositionStretch::None)?;
        b.SetHorizontalAlignmentRatio(0.0)?;
        b.SetVerticalAlignmentRatio(0.0)?;
        keep(&mut self.brushes.borrow_mut(), of, b.clone());
        Ok(b)
    }
}

/// The middle of glass with text on it: how far it blurs, how much life it puts back into the colours, and its body.
pub struct Soft {
    pub blur: f32,
    pub saturation: f32,
    pub body: [f32; 3],
    pub share: f32,
}
/// It is blurred anyway, so a picture this many times smaller will do.
const SMALLER: f32 = 4.0;
impl Scene {
    /// The scene as it looks through the middle of such glass. Lies at the origin of the scene.
    fn soft(&self, of: &Rc<Owner>, soft: &Soft) -> Result<CompositionSurfaceBrush> {
        let c = &self.gfx.compositor;
        let size = Vector2 { X: (self.area.w / SMALLER).ceil(), Y: (self.area.h / SMALLER).ceil() };
        let source = self.brush(of)?;
        source.SetScale(Vector2 { X: 1.0 / SMALLER, Y: 1.0 / SMALLER })?;
        let src = CompositionEffectSourceParameter::Create(h!("scene"))?.cast::<IGraphicsEffectSource>()?;
        let blurred = Effect::blur(src, soft.blur / SMALLER).cast()?;
        let fx = Effect::mixed(Effect::saturation(blurred, soft.saturation).cast()?, soft.body, soft.share);
        let brush = c.CreateEffectFactory(&fx)?.CreateBrush()?;
        brush.SetSourceParameter(h!("scene"), &source)?;
        let v = c.CreateSpriteVisual()?;
        v.SetSize(size)?;
        v.SetBrush(&brush)?;
        let small = c.CreateVisualSurface()?;
        small.SetSourceVisual(&v)?;
        small.SetSourceSize(size)?;
        let b = c.CreateSurfaceBrushWithSurface(&small)?;
        b.SetStretch(CompositionStretch::None)?;
        b.SetHorizontalAlignmentRatio(0.0)?;
        b.SetVerticalAlignmentRatio(0.0)?;
        b.SetScale(Vector2 { X: SMALLER, Y: SMALLER })?;
        Ok(b)
    }
}
/// Between which depths the middle comes in, as shares of the bent part.
pub const EDGE: (f32, f32) = (0.3, 1.0);
pub const THIN_EDGE: (f32, f32) = (0.55, 1.3);
/// What fills the middle of the glass, clear towards the edges so that the bend shows there.
pub fn middle(scene: &Scene, of: &Rc<Owner>, props: &CompositionPropertySet, bend: Bend, (from, to): (f32, f32), round: f32, soft: &Soft) -> Result<SpriteVisual> {
    let c = &scene.gfx.compositor;
    let expr = |e: String| -> Result<ExpressionAnimation> {
        let x = c.CreateExpressionAnimationWithExpression(&HSTRING::from(e))?;
        x.SetReferenceParameter(h!("g"), props)?;
        Ok(x)
    };
    let picture = scene.soft(of, soft)?;
    picture.StartAnimation(h!("Offset"), &expr(format!("Vector2({} - {LEFT}, {} - {TOP})", scene.area.x, scene.area.y))?)?;
    let inset = round.max(bend.band * to).ceil();
    let n = inset as u32 * 2 + 2;
    let layer = scene.gfx.layer()?;
    let px = feather(n, round, bend.band * from, bend.band * to);
    layer.paint(n as f32, n as f32, 1.0, |p| p.raw(n, n, &px))?;
    layer.stretch()?;
    let mask = c.CreateNineGridBrush()?;
    mask.SetInsets(inset)?;
    mask.SetSource(layer.brush())?;
    let brush = c.CreateMaskBrush()?;
    brush.SetSource(&picture)?;
    brush.SetMask(&mask)?;
    let v = c.CreateSpriteVisual()?;
    v.StartAnimation(h!("Offset"), &expr(format!("Vector3({LEFT}, {TOP}, 0)"))?)?;
    v.StartAnimation(h!("Size"), &expr(format!("Vector2({WIDE}, g.h)"))?)?;
    v.SetBrush(&brush)?;
    Ok(v)
}
/// A rounded square, nothing `from` pixels inside its edge and all there at `to`.
fn feather(n: u32, round: f32, from: f32, to: f32) -> Vec<u8> {
    let half = n as f32 / 2.0;
    let mut out = Vec::with_capacity((n * n * 4) as usize);
    for y in 0..n {
        for x in 0..n {
            let q = |v: u32| (v as f32 + 0.5 - half).abs() - half + round;
            let (qx, qy) = (q(x), q(y));
            let depth = round - qx.max(0.0).hypot(qy.max(0.0)) - qx.max(qy).min(0.0);
            let t = ((depth - from) / (to - from)).clamp(0.0, 1.0);
            let a = (t * t * (3.0 - 2.0 * t) * 255.0).round() as u8;
            out.extend_from_slice(&[a; 4]);
        }
    }
    out
}

/// How the edge bends, in physical pixels: how wide the bent part is, and how far it reaches in.
#[derive(Clone, Copy)]
pub struct Bend {
    pub band: f32,
    pub pull: f32,
    /// How far red and blue are apart, as a share of the pull.
    pub split: f32,
    /// In how many steps, and in how many of them the colours part.
    rings: usize,
    prisms: usize,
    /// The middle is covered by something else, so do not draw it.
    framed: bool,
}
const RINGS: usize = 14;
/// Colours only part where the pull is strong.
const PRISMS: usize = 7;

impl Bend {
    /// For glass `h` pixels high.
    pub fn of(h: f32, scale: f32) -> Bend {
        let band = (0.36 * h).min(22.0 * scale);
        Bend { band, pull: band * 1.15, split: 0.14, rings: RINGS, prisms: PRISMS, framed: false }
    }
    /// For large glass, of which only the edge is drawn like this.
    pub fn framed(self) -> Bend {
        Bend { rings: 16, prisms: 5, framed: true, ..self }
    }
    /// How far a ring that ends `depth` inside glass with these corners reaches in from a side: furthest in the corners.
    fn reach(depth: f32, round: f32) -> f32 {
        depth.max(round - (round - depth).max(0.0) * std::f32::consts::FRAC_1_SQRT_2) + 1.5
    }
    /// How far in the light comes from that enters `depth` pixels from the edge.
    fn at(&self, depth: f32) -> f32 {
        let t = (depth / self.band).clamp(0.0, 1.0);
        self.pull * (1.0 - (t * (2.0 - t)).sqrt())
    }
    /// Where the rings begin: closer together the steeper it is.
    fn rings(&self) -> impl Iterator<Item = (f32, f32)> + '_ {
        let edge = |i: usize| self.band * (i as f32 / (self.rings - 1) as f32).powf(1.8);
        (0..self.rings).map(move |i| (edge(i), if i + 1 == self.rings { 0.0 } else { self.at((edge(i) + edge(i + 1)) / 2.0) }))
    }
}

/// The left edge and the width of the glass whose shape is `g`.
pub(crate) const LEFT: &str = "(g.px - g.w * g.ax - g.gl)";
pub(crate) const WIDE: &str = "(g.w + g.gl + g.gr)";
const TOP: &str = "(g.py - g.h * g.ay)";

/// The bent scene in the shape of the glass with these numbers. `round`: the radius of its corners.
pub fn lens(scene: &Scene, of: &Rc<Owner>, props: &CompositionPropertySet, bend: Bend, round: f32) -> Result<ContainerVisual> {
    let c = &scene.gfx.compositor;
    let a = scene.area;
    let expr = |e: String| -> Result<ExpressionAnimation> {
        let x = c.CreateExpressionAnimationWithExpression(&HSTRING::from(e))?;
        x.SetReferenceParameter(h!("g"), props)?;
        Ok(x)
    };
    let root = c.CreateContainerVisual()?;
    root.SetOffset(Vector3 { X: a.x, Y: a.y, Z: 0.0 })?;
    let rings: Vec<_> = bend.rings().collect();
    const NAMES: [&HSTRING; 3] = [h!("r"), h!("g"), h!("b")];
    let src = |n: usize| CompositionEffectSourceParameter::Create(NAMES[n])?.cast::<IGraphicsEffectSource>();
    let prism = c.CreateEffectFactory(&Effect::prism([src(0)?, src(1)?, src(2)?])?)?;
    // Where the glass begins in the scene.
    let (left, top) = (format!("({LEFT} - {})", a.x), format!("({TOP} - {})", a.y));
    for (i, &(d, pull)) in rings.iter().enumerate() {
        // Showing the scene larger about the middle is the same as looking further in.
        let grow = |side: &str, pull: f32| format!("(Max({side} / 2 - {d}, 1) / Max({side} / 2 - {}, 4))", d + pull);
        let brush = |pull: f32, part: Option<[&str; 4]>| -> Result<CompositionSurfaceBrush> {
            let middle = [format!("({left} + {WIDE} / 2)"), format!("({top} + g.h / 2)")];
            let Some([l, t, r, b]) = part else {
                let b = scene.brush(of)?;
                b.StartAnimation(h!("CenterPoint"), &expr(format!("Vector2({}, {})", middle[0], middle[1]))?)?;
                if pull > 0.0 {
                    b.StartAnimation(h!("Scale"), &expr(format!("Vector2({}, {})", grow(WIDE, pull), grow("g.h", pull)))?)?;
                }
                return Ok(b);
            };
            // For every size it is shown in, all of a picture is drawn again. So each part has one of just what it shows.
            let (across, down) = (grow(WIDE, pull), grow("g.h", pull));
            let own = c.CreateVisualSurface()?;
            own.SetSourceVisual(&scene.holder)?;
            own.StartAnimation(h!("SourceOffset"), &expr(format!("Vector2({0} + ({l} - {0}) / {across}, {1} + ({t} - {1}) / {down})", middle[0], middle[1]))?)?;
            own.StartAnimation(h!("SourceSize"), &expr(format!("Vector2(Max({r} - ({l}), 1) / {across}, Max({b} - ({t}), 1) / {down})"))?)?;
            let b = c.CreateSurfaceBrushWithSurface(&own)?;
            b.SetStretch(CompositionStretch::Fill)?;
            Ok(b)
        };
        let paint = |part: Option<[&str; 4]>| -> Result<CompositionBrush> {
            if i >= bend.prisms {
                return brush(pull, part)?.cast();
            }
            let fx = prism.CreateBrush()?;
            for (n, k) in [1.0 - bend.split, 1.0, 1.0 + bend.split].into_iter().enumerate() {
                fx.SetSourceParameter(NAMES[n], &brush(pull * k, part)?)?;
            }
            fx.cast()
        };
        // The next ring covers the rest of this one, so four strips along the sides are all that is seen of it.
        let t = Bend::reach(rings.get(i + 1).map_or(bend.band, |r| r.0), round);
        let [x0, x1, x2, x3] = [format!("{left} + {d}"), format!("{left} + {t}"), format!("{left} + {WIDE} - {t}"), format!("{left} + {WIDE} - {d}")];
        let [y0, y1, y2, y3] = [format!("{top} + {d}"), format!("{top} + {t}"), format!("{top} + g.h - {t}"), format!("{top} + g.h - {d}")];
        let strips = [[&x0, &y0, &x3, &y1], [&x0, &y2, &x3, &y3], [&x0, &y1, &x1, &y2], [&x2, &y1, &x3, &y2]];
        for [l, t, r, b] in strips.iter().take(if bend.framed { 4 } else { 0 }) {
            let v = c.CreateSpriteVisual()?;
            v.StartAnimation(h!("Offset"), &expr(format!("Vector3({l}, {t}, 0)"))?)?;
            v.StartAnimation(h!("Size"), &expr(format!("Vector2(Max({r} - ({l}), 0), Max({b} - ({t}), 0))"))?)?;
            v.SetBrush(&paint(Some([l, t, r, b]))?)?;
            if i > 0 {
                v.SetClip(&within(c, &expr, [format!("{x0} - ({l})"), format!("{y0} - ({t})"), format!("{x3} - ({l})"), format!("{y3} - ({t})")], round - d)?)?;
            }
            root.Children()?.InsertAtTop(&v)?;
        }
        if !bend.framed {
            let v = c.CreateSpriteVisual()?;
            v.SetSize(Vector2 { X: a.w, Y: a.h })?;
            v.SetBrush(&paint(None)?)?;
            // The outermost is cut by the glass itself.
            if i > 0 {
                v.SetClip(&within(c, &expr, [x0, y0, x3, y3], round - d)?)?;
            }
            root.Children()?.InsertAtTop(&v)?;
        }
    }
    Ok(root)
}
/// Cuts everything outside `sides`: left, top, right, bottom.
fn within(c: &Compositor, expr: &dyn Fn(String) -> Result<ExpressionAnimation>, sides: [String; 4], round: f32) -> Result<RectangleClip> {
    let clip = c.CreateRectangleClip()?;
    for (name, side) in [h!("Left"), h!("Top"), h!("Right"), h!("Bottom")].into_iter().zip(sides) {
        clip.StartAnimation(name, &expr(side)?)?;
    }
    // The corners of a clip cannot be formulas.
    let r = Vector2 { X: round.max(1.0), Y: round.max(1.0) };
    clip.SetTopLeftRadius(r)?;
    clip.SetTopRightRadius(r)?;
    clip.SetBottomLeftRadius(r)?;
    clip.SetBottomRightRadius(r)?;
    Ok(clip)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn the_bend_is_strongest_at_the_edge_and_ends_flat() {
        let b = Bend::of(60.0, 1.0);
        let rings: Vec<_> = b.rings().collect();
        assert_eq!(rings.len(), RINGS);
        assert_eq!((rings[0].0, rings[RINGS - 1]), (0.0, (b.band, 0.0)));
        assert!(rings.windows(2).all(|w| w[0].0 < w[1].0 && w[0].1 > w[1].1), "{rings:?}");
        assert!(rings[0].1 <= b.pull);
    }
    #[test]
    fn strips_cover_a_ring_in_the_corners_too() {
        assert_eq!(Bend::reach(25.0, 20.0), 26.5);
        assert!((Bend::reach(0.0, 30.0) - (30.0 - 30.0 / 2f32.sqrt() + 1.5)).abs() < 1e-3);
    }
    #[test]
    fn the_middle_is_clear_at_the_edge_and_solid_inside() {
        let (n, round) = (62, 30.0);
        let px = feather(n, round, 8.0, 25.0);
        let at = |x: u32, y: u32| px[((y * n + x) * 4) as usize];
        assert_eq!((at(0, 31), at(5, 31), at(0, 0), at(31, 31)), (0, 0, 0, 255));
        assert!(at(16, 31) > 60 && at(16, 31) < 200);
        assert!(at(8, 8) < at(16, 16));
    }
    #[test]
    fn what_nobody_paints_with_any_longer_is_forgotten() {
        let (a, b) = (Rc::new(Owner), Rc::new(Owner));
        let mut all = vec![];
        keep(&mut all, &a, 1);
        keep(&mut all, &a, 2);
        keep(&mut all, &b, 3);
        drop(a);
        keep(&mut all, &b, 4);
        assert_eq!(all.iter().map(|o| o.1).collect::<Vec<_>>(), [3, 4]);
    }
}
