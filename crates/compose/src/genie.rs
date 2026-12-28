//! A window drawn into its icon like into a black hole, or pulled out of it.
//!
//! The live picture of the window is cut into slices. A first number `a` bends its sides into a funnel
//! that ends in the icon, a second one `b` lets the slices run down the funnel. Both are animated by the
//! compositor, and every slice is a formula of them, so this costs the program nothing.
use crate::gfx::Gfx;
use crate::glass::span;
use crate::liquid::{Mirror, Owner, Place, Scene};
use smooth_shapes::Rect;
use std::rc::Rc;
use std::time::Duration;
use windows::core::*;
use windows::UI::Composition::*;
use windows_numerics::{Vector2, Vector3};

const SLICES: usize = 20;

pub struct Genie {
    pub root: ContainerVisual,
    ends: CompositionPropertySet,
    _nodes: CompositionPropertySet,
    _picture: Mirror,
    _cover: Option<(Scene, Rc<Owner>)>,
}

/// The formulas of the edge above slice `i`: how low it is, where it begins, how wide it is. `up`: the icon is
/// above the window.
fn edge(i: usize, r: Rect, icon: Rect, up: bool) -> [String; 3] {
    let v = i as f32 / SLICES as f32;
    // The mouth of the funnel lies in the icon, but never inside the window.
    let (first, mouth) = if up { (r.bottom(), icon.cy().min(r.y)) } else { (r.y, icon.cy().max(r.bottom())) };
    let y = format!("{}({} + p.b * {}, {mouth})", if up { "Max" } else { "Min" }, r.y + r.h * v, mouth - first);
    let t = format!("Clamp(({y} - {first}) / {}, 0, 1)", mouth - first);
    let far = format!("(p.a * {t} * {t} * (3 - 2 * {t}))");
    let w = icon.w * 0.7;
    [y, format!("{} + {} * {far}", r.x, icon.cx() - w / 2.0 - r.x), format!("{} + {} * {far}", r.w, w - r.w)]
}

impl Genie {
    /// `at` is all of the window, `seen` the part without its invisible edges, both on the desktop, `origin` where our
    /// window is there. `icon` is in pixels of our window. `behind`: what to show in the place of the window meanwhile.
    pub fn new(gfx: &Rc<Gfx>, ours: isize, at: Place, seen: [i32; 4], origin: (i32, i32), icon: Rect, behind: &[Place]) -> Result<Genie> {
        let c = &gfx.compositor;
        let r = Rect { x: (seen[0] - origin.0) as f32, y: (seen[1] - origin.1) as f32, w: (seen[2] - seen[0]) as f32, h: (seen[3] - seen[1]) as f32 };
        let up = icon.cy() < r.cy();
        let picture = Mirror::new(gfx, ours, at)?;
        picture.holder.SetOffset(Vector3 { X: (at.1[0] - seen[0]) as f32, Y: (at.1[1] - seen[1]) as f32, Z: 0.0 })?;
        let page = c.CreateContainerVisual()?;
        page.SetSize(Vector2 { X: r.w, Y: r.h })?;
        page.Children()?.InsertAtTop(&picture.holder)?;

        let root = c.CreateContainerVisual()?;
        let cover = match behind {
            [first, rest @ ..] => {
                let s = Scene::new(gfx, ours, origin, r, *first, None)?;
                s.show(&[&[*first], rest].concat());
                let v = c.CreateSpriteVisual()?;
                v.SetOffset(Vector3 { X: r.x, Y: r.y, Z: 0.0 })?;
                v.SetSize(Vector2 { X: r.w, Y: r.h })?;
                let of = Rc::new(Owner);
                v.SetBrush(&s.brush(&of)?)?;
                root.Children()?.InsertAtBottom(&v)?;
                Some((s, of))
            }
            [] => None,
        };

        let (ends, nodes) = (c.CreatePropertySet()?, c.CreatePropertySet()?);
        ends.InsertScalar(h!("a"), 0.0)?;
        ends.InsertScalar(h!("b"), 0.0)?;
        for i in 0..=SLICES {
            for (n, e) in ["y", "x", "w"].iter().zip(edge(i, r, icon, up)) {
                let name = HSTRING::from(format!("{n}{i}"));
                nodes.InsertScalar(&name, 0.0)?;
                let e = c.CreateExpressionAnimationWithExpression(&HSTRING::from(e))?;
                e.SetReferenceParameter(h!("p"), &ends)?;
                nodes.StartAnimation(&name, &e)?;
            }
        }
        let h = r.h / SLICES as f32;
        for i in 0..SLICES {
            // Each has a picture of its own part only: seen in perspective, all of what it has is drawn for every slice.
            let part = c.CreateVisualSurface()?;
            part.SetSourceVisual(&page)?;
            part.SetSourceOffset(Vector2 { X: 0.0, Y: i as f32 * h })?;
            part.SetSourceSize(Vector2 { X: r.w, Y: h + 1.0 })?;
            let b = c.CreateSurfaceBrushWithSurface(&part)?;
            b.SetStretch(CompositionStretch::None)?;
            b.SetHorizontalAlignmentRatio(0.0)?;
            b.SetVerticalAlignmentRatio(0.0)?;
            let v = c.CreateSpriteVisual()?;
            // One line of the next slice as well, so that no gap shows between them.
            v.SetSize(Vector2 { X: r.w, Y: h + (i + 1 < SLICES) as u8 as f32 })?;
            v.SetBrush(&b)?;
            // A rectangle becomes a trapezoid when it is seen in perspective.
            let (j, w, q) = (i + 1, r.w, format!("(n.w{i} / n.w{}) ", i + 1));
            let m = format!("Matrix4x4(n.w{i} / {w}, 0, 0, 0, (n.x{j} * {q} - n.x{i}) / {h}, (n.y{j} * {q} - n.y{i}) / {h}, 0, ({q} - 1) / {h}, 0, 0, 1, 0, n.x{i}, n.y{i}, 0, 1)");
            let m = c.CreateExpressionAnimationWithExpression(&HSTRING::from(m))?;
            m.SetReferenceParameter(h!("n"), &nodes)?;
            v.StartAnimation(h!("TransformMatrix"), &m)?;
            root.Children()?.InsertAtTop(&v)?;
        }
        Ok(Genie { root, ends, _nodes: nodes, _picture: picture, _cover: cover })
    }
    /// Into the icon, or out of it.
    pub fn run(&self, into: bool, time: Duration) -> Result<()> {
        let c = self.root.Compositor()?;
        let ease = |x1, y1, x2, y2| c.CreateCubicBezierEasingFunction(Vector2 { X: x1, Y: y1 }, Vector2 { X: x2, Y: y2 });
        // First it bends, then it runs down.
        for (name, from, to, e) in [(h!("a"), 0.0, 0.52, ease(0.4, 0.0, 0.35, 1.0)?), (h!("b"), 0.2, 1.0, ease(0.5, 0.0, 0.72, 0.9)?)] {
            let a = c.CreateScalarKeyFrameAnimation()?;
            a.InsertKeyFrame(0.0, 0.0)?;
            if from > 0.0 {
                a.InsertKeyFrame(from, 0.0)?;
            }
            a.InsertKeyFrameWithEasingFunction(to, 1.0, &e)?;
            if to < 1.0 {
                a.InsertKeyFrame(1.0, 1.0)?;
            }
            a.SetDuration(span(time))?;
            a.SetDirection(if into { AnimationDirection::Normal } else { AnimationDirection::Reverse })?;
            self.ends.StartAnimation(name, &a)?;
        }
        Ok(())
    }
}
