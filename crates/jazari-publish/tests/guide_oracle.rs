//! Motion guides against Flash 8, frame by frame.
//!
//! Each test publishes a fixture (`tests/fixtures/guides` and the
//! `guide-probes`), replays the root display list of our SWF and of Flash
//! 8's `flash8.swf`, and compares every named instance's matrix on every
//! frame: a..d in 1/65536, tx/ty in twips. Every instance must be within 1
//! twip and exact in a..d unless its case is listed with a looser bound;
//! the bounds and their reasons are in `tests/fixtures/MANIFEST.md` ("How
//! Flash 8 publishes motion guides", "Publisher coverage of the motion
//! guide fixtures"). Curved guides keep a timing residual: Flash 8's speed
//! along a curve is not its arc length, and nobody knows yet what it is.
//! The worst error per instance is printed (run with `--nocapture`).
//!
//! No Ruffle involved.

mod common;

use std::collections::BTreeMap;

use jazari_publish::BuildMode;

/// The worst differences of one named instance.
#[derive(Debug, Default, Clone, Copy)]
struct Worst {
    /// a..d, 1/65536.
    linear: i64,
    /// tx/ty, twips.
    translate: i64,
    /// 1-based frame of the worst translation.
    at: usize,
}

/// Publishes `fixture`, compares it with `flash8.swf` and checks the bounds
/// `(name, linear, translate)`; every other named instance is held to
/// `(0, 1)`. Returns the number of instance frames compared.
fn check(fixture: &str, bounds: &[(&str, i64, i64)]) -> usize {
    let doc = common::open(fixture);
    let out = common::publish_doc(&doc, BuildMode::Release);
    let errors = common::errors(&out);
    assert!(errors.is_empty(), "{fixture}: {errors:?}");
    let (ours, _) = common::root_states(&out.swf.expect("a SWF"));
    let (flash, _) = common::root_states(&common::flash8(fixture));
    assert_eq!(ours.len(), flash.len(), "{fixture}: frame count");
    let named = |dl: &BTreeMap<u16, common::Placed>| -> BTreeMap<String, swf::Matrix> {
        dl.values()
            .filter_map(|p| Some((p.name.clone()?, p.matrix)))
            .collect()
    };
    let mut worst: BTreeMap<String, Worst> = BTreeMap::new();
    let mut compared = 0;
    for (f, (o, e)) in ours.iter().zip(&flash).enumerate() {
        let (o, e) = (named(o), named(e));
        assert_eq!(
            o.keys().collect::<Vec<_>>(),
            e.keys().collect::<Vec<_>>(),
            "{fixture}: named instances at frame {}",
            f + 1
        );
        for (name, a) in &o {
            let b = &e[name];
            let w = worst.entry(name.clone()).or_default();
            let lin = [
                a.a.get() - b.a.get(),
                a.b.get() - b.b.get(),
                a.c.get() - b.c.get(),
                a.d.get() - b.d.get(),
            ]
            .into_iter()
            .map(|d| i64::from(d).abs())
            .max()
            .unwrap_or(0);
            let tr = i64::from((a.tx.get() - b.tx.get()).abs())
                .max(i64::from((a.ty.get() - b.ty.get()).abs()));
            w.linear = w.linear.max(lin);
            if tr > w.translate {
                w.translate = tr;
                w.at = f + 1;
            }
            compared += 1;
        }
    }
    assert!(!worst.is_empty(), "{fixture}: no named instances");
    for (name, w) in &worst {
        eprintln!(
            "{fixture}/{name}: worst a..d {}, tx/ty {} twips (frame {})",
            w.linear, w.translate, w.at
        );
    }
    for (name, w) in &worst {
        let (lin, tr) = bounds
            .iter()
            .find(|(n, _, _)| n == name)
            .map_or((0, 1), |(_, l, t)| (*l, *t));
        assert!(
            w.linear <= lin && w.translate <= tr,
            "{fixture}/{name}: a..d off by {} (bound {lin}), tx/ty by {} twips at frame {} \
             (bound {tr})",
            w.linear,
            w.translate,
            w.at
        );
    }
    for (name, ..) in bounds {
        assert!(worst.contains_key(*name), "{fixture}: no instance {name}");
    }
    compared
}

/// Keyframes 0.5-15 px off a straight guide, snap on and off, before and
/// beyond the ends, backwards, a diagonal and an off-centre transformation
/// point: under 80 twips the instance sits on the guide, from 80 the guide
/// is ignored (a straight tween). Within 1 twip everywhere.
#[test]
fn offpath_probe_matches_flash_8() {
    check("guide-probes/offpath", &[]);
}

/// The 80-twip threshold (75 is used, 80 is not), large end offsets, an
/// eased tween: within 1 twip.
#[test]
fn snapdist_probe_matches_flash_8() {
    check("guide-probes/snapdist", &[]);
}

/// One keyframe off a bent guide: Flash 8 ignores the guide, and so do we.
#[test]
fn offset_probe_matches_flash_8() {
    check("guide-probes/offset", &[]);
}

/// T junctions, forks, gaps, touching strokes: the walk from the start
/// keyframe decides which branch is the path, and a keyframe on a branch it
/// does not reach makes the tween straight.
#[test]
fn attach_probe_matches_flash_8() {
    check("guide-probes/attach", &[]);
}

/// Self-crossing polylines, branches, closed squares (the shorter way) and
/// circles: polylines within 1 twip, the circles (eight quadratics) within
/// 2 twips of curve timing residual.
#[test]
fn graph_probe_matches_flash_8() {
    check(
        "guide-probes/graph",
        &[
            ("circle_cw", 0, 2),
            ("circle_ccw", 0, 2),
            ("circle_far", 0, 2),
        ],
    );
}

/// Orient to path with every rotate mode, offsets, a spiral, scale, ease
/// and an off-centre transformation point. Rotated instances keep the
/// residuals of unguided tweens (`tween-probes/tpoint`: 1-2 twips with the
/// transformation point off the registration point; keyframes at angles
/// that are not axis-aligned decompose slightly differently in Flash 8, up
/// to ~400/65536 in `tween-probes/matrices`). `curve_orient` follows a
/// curve: its timing residual moves the point and, through orient, the
/// angle.
#[test]
fn orient_probe_matches_flash_8() {
    let rotated = 400;
    check(
        "guide-probes/orient",
        &[
            ("poly", 2, 1),
            ("poly_rev", 2, 1),
            ("poly_rot", 2, 2),
            ("poly_rot_big", 2, 1),
            ("poly_cw", 2, 1),
            ("poly_none", 2, 1),
            ("poly_scale", 2, 1),
            ("poly_ease", 2, 1),
            ("poly_corner", 2, 2),
            ("spiral", 2, 1),
            ("line_rot", rotated, 1),
            ("line_rot_plain", rotated, 2),
            ("line_flip", 2, 1),
            ("curve_orient", 3200, 40),
        ],
    );
}

/// The `guides` fixture: straight and polyline guides, ease, two layers on
/// one guide, a guide that changes mid-tween, a scaled, rotated and faded
/// instance and an off-centre transformation point are within 1 twip; the
/// curved cases keep the curve timing residual.
#[test]
fn guides_fixture_matches_flash_8() {
    let curve = 55;
    check(
        "guides",
        &[
            ("quad", 0, curve),
            ("circle", 0, 2),
            ("orient", 12000, curve),
            ("two_a", 0, curve),
            ("two_b", 0, curve),
            ("chg_a", 0, curve),
            ("combo", 0, curve),
            ("combo_orient", 2600, curve),
        ],
    );
}

/// Single quadratics, a cubic, an S, reversed and backwards travel: the
/// instance stays on the curve, but Flash 8's timing along it is not arc
/// length. These bounds are today's residual (the open question in the
/// MANIFEST), kept so that a better model shows up as a smaller number.
#[test]
fn curves_probe_keeps_its_known_residual() {
    check(
        "guide-probes/curves",
        &[
            ("q_sym", 0, 50),
            ("q_shallow", 0, 10),
            ("q_left", 0, 35),
            ("q_right", 0, 60),
            ("q_flat", 0, 40),
            ("q_hairpin", 0, 105),
            ("cubic", 0, 25),
            ("s_curve", 0, 65),
            ("q_left_drawn_rev", 0, 35),
            ("q_left_back", 0, 60),
            ("line_then_q", 0, 50),
            ("q_left_off", 0, 1),
        ],
    );
}
