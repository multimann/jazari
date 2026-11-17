//! Classic motion tweens: the state of a tweened instance between two
//! keyframes, as the Flash 8 IDE bakes it.
//!
//! The timeline code calls [`tweened_state`] for every in-between frame of a
//! keyframe whose tween is [`Tween::Motion`](jazari_xfl::model::Tween) when
//! the bottom element of that keyframe and the bottom element of the next
//! keyframe (starting right where this one ends) are both symbol instances,
//! of any symbols, behaviours or names (`tween-probes/swap`, `continuity`
//! c20-c23; Animate CC agrees). The in-between frames show the start
//! instance only, its other elements are hidden, and the result is placed
//! with one PlaceObject2 *Modify* per frame (Flash 8 bakes tweens the same
//! way). The end keyframe is then placed from its own elements, with the
//! usual identity rules (a new instance when the symbol changed).
//!
//! # What Flash 8 does (and this module reproduces)
//!
//! Every rule below was read off SWFs the Flash 8 IDE published: the
//! `tweens` and `smoke` fixtures and the probes in
//! `tests/fixtures/tween-probes` (see their MANIFEST section).
//!
//! - **Progress** ([`ease`]): step `k` of `n` is `round(k·65536/n)/65536`,
//!   eased by the classic quadratic ease (or a custom ease curve), in 16.16.
//!   The same progress drives the matrix, the colour and the filters.
//! - **Matrix** ([`matrix`]): decomposed into scales (from a table of
//!   `√(1 + r²)`) and two angles (each from a 16.16-rounded component
//!   ratio, in 1/65536 degree), interpolated with the rotate mode, rebuilt
//!   with Flash's quarter-degree sine table ([`trig`]) and
//!   fixed-point matrix products about the start keyframe's transformation
//!   point, which moves on a straight line. Rotate "none" keeps the start
//!   angle.
//! - **Colour**: both keyframes' colour transforms are first rounded to what
//!   the SWF stores (multipliers in 1/256, offsets in whole units); each of
//!   the eight numbers then moves linearly and is rounded half up.
//! - **Filters** ([`filters`]): aligned by kind, faded in and out from
//!   neutral filters, interpolated with Flash's integer truncations.
//! - **Graphic symbols** inside a tween keep playing from the start
//!   keyframe's first frame (`crate::graphic::inner_frame`, unchanged:
//!   the `tween-probes/graphics` probe confirms it, "sync" included, since
//!   the IDE already stores the synchronised first frame at each keyframe).
//! - **Motion guides** ([`guide`]): on a guided layer the transformation
//!   point follows the guide's path, as far along it as the progress asks
//!   by Flash 8's own measure (arc length on lines, Riemann cells on
//!   curves, walked from frame to frame), and orient to path turns the
//!   instance with the path; everything else interpolates as without a
//!   guide (`guides`, `guide-probes`). When Flash ignores the guide (a
//!   keyframe 80 twips or more off it, or on a branch the path does not
//!   reach), so do we.

mod ease;
mod filters;
mod guide;
mod matrix;
mod trig;

pub(crate) use guide::{GuidePlan, GuideWalks};

#[cfg(test)]
mod tests;

use jazari_xfl::model::{ColorEffect, Filter, Matrix, MotionTween, Pt, SymbolInstance};

use crate::units;

/// The tweened properties of an instance at one frame.
#[derive(Debug, Clone, PartialEq)]
pub struct TweenedState {
    /// Placement matrix (pixels). Exact in Fixed16 and twips.
    pub matrix: Matrix,
    /// Colour effect. Exact in the SWF's units.
    pub color: ColorEffect,
    /// Filters.
    pub filters: Vec<Filter>,
}

/// The state of a tweened instance `step` frames after its keyframe, where
/// the next keyframe is `steps` frames after it (`0 < step < steps`).
/// `guide` is the tween's motion guide plan when its layer is guided and
/// Flash follows the guide ([`GuidePlan::plan_on`]).
pub fn tweened_state(
    tween: &MotionTween,
    from: &SymbolInstance,
    to: &SymbolInstance,
    step: u32,
    steps: u32,
    guide: Option<&GuidePlan>,
) -> TweenedState {
    if steps == 0 || step == 0 {
        return TweenedState {
            matrix: from.matrix,
            color: from.color,
            filters: from.filters.clone(),
        };
    }
    let q = ease::progress(tween, step, steps);
    let guided = guide.map(|g| {
        let pose = g.pose(step, |k| ease::progress(tween, k, steps));
        matrix::Guided {
            point: Pt::new(pose.point.x / 20.0, pose.point.y / 20.0),
            orient: tween.orient_to_path.then_some(matrix::Orient {
                tau: pose.tau,
                tau0: g.tau0,
                tau1: g.tau1,
            }),
        }
    });
    TweenedState {
        matrix: matrix::interpolate_guided(
            tween,
            &from.matrix,
            &to.matrix,
            from.transformation_point,
            to.transformation_point,
            q,
            guided.as_ref(),
        ),
        color: interpolate_color(&from.color, &to.color, q),
        filters: filters::interpolate_list(&from.filters, &to.filters, q),
    }
}

/// The motion guide plan of a tween from `from` to `to` on a layer guided
/// by `guide` (the guide keyframe at the tween's first frame), or `None`
/// when Flash 8 ignores the guide. Positions are the keyframes'
/// transformation points in the guide's timeline.
pub(crate) fn guide_plan(
    guide: &mut GuideWalks,
    from: &SymbolInstance,
    to: &SymbolInstance,
) -> Option<GuidePlan> {
    let twips = |i: &SymbolInstance| {
        let p = i.matrix.transform_point(i.transformation_point);
        Pt::new(p.x * 20.0, p.y * 20.0)
    };
    GuidePlan::plan_on(guide, twips(from), twips(to))
}

/// The PlaceObject2 `ratio` of a shape tween's morph `step` frames after its
/// keyframe, where the next keyframe is `steps` frames after it.
///
/// Flash 8 uses the motion tween's progress for shape tweens too: the 16.16
/// value of [`ease`]'s classic ease (or custom curve) over `round(k·65536/n)`,
/// with the same XFL ease sign ([`ease::ide_ease`]). All 365 ratios of the
/// `shapetweens` and `shapetween-probes` fixtures agree. `timing` carries
/// the shape tween's `ease` and `custom_ease`; its other fields are unused.
/// Step 0 gives 0; the result is clamped to the `u16` the tag stores.
pub fn shape_ratio(timing: &MotionTween, step: u32, steps: u32) -> u16 {
    if steps == 0 || step == 0 {
        return 0;
    }
    let r = ease::progress(timing, step, steps) * 65536.0;
    if r.is_finite() {
        // Clamped to the u16 range first, so the cast is exact.
        r.round().clamp(0.0, f64::from(u16::MAX)) as u16
    } else {
        0
    }
}

/// Interpolates two colour effects at progress `q`, in the SWF's own units
/// (multipliers in 1/256, offsets in whole colour units), rounding halves
/// up. The result converts back to exactly those numbers.
fn interpolate_color(a: &ColorEffect, b: &ColorEffect, q: f64) -> ColorEffect {
    let ca = units::color_transform(a);
    let cb = units::color_transform(b);
    let mults = |c: &swf::ColorTransform| {
        [
            c.r_multiply.get(),
            c.g_multiply.get(),
            c.b_multiply.get(),
            c.a_multiply.get(),
        ]
    };
    let adds = |c: &swf::ColorTransform| [c.r_add, c.g_add, c.b_add, c.a_add];
    let step = |x: i16, y: i16| {
        let v = f64::from(x) + (f64::from(y) - f64::from(x)) * q;
        if v.is_finite() {
            ease::round_half_up(v).clamp(f64::from(i16::MIN), f64::from(i16::MAX))
        } else {
            f64::from(x)
        }
    };
    let (ma, mb, aa, ab) = (mults(&ca), mults(&cb), adds(&ca), adds(&cb));
    let mut out = ColorEffect::IDENTITY;
    for i in 0..4 {
        out.mult[i] = step(ma[i], mb[i]) / 256.0;
        out.add[i] = step(aa[i], ab[i]);
    }
    out
}
