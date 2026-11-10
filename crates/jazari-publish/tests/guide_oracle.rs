//! Motion guides against Flash 8, frame by frame.
//!
//! Each test publishes a fixture (`tests/fixtures/guides` and the
//! `guide-probes`), replays the root display list of our SWF and of Flash
//! 8's `flash8.swf`, and compares every named instance's matrix on every
//! frame: a..d in 1/65536, tx/ty in twips. Every instance must be within 1
//! twip and exact in a..d unless its case is listed with a looser bound;
//! the bounds and their reasons are in `tests/fixtures/MANIFEST.md` ("How
//! Flash 8 publishes motion guides", "Publisher coverage of the motion
//! guide fixtures"). Curved guides are timed as Flash 8 times them (a
//! walker over Riemann cells, `src/tween/guide.rs`), so they are held to
//! the same twip. The worst error per instance is printed (run with
//! `--nocapture`).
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
/// circles (eight quadratics): within 1 twip.
#[test]
fn graph_probe_matches_flash_8() {
    check("guide-probes/graph", &[]);
}

/// Orient to path with every rotate mode, offsets, a spiral, scale, ease,
/// an off-centre transformation point and a curve: within 1 twip. Rotated
/// instances keep the residual of unguided tweens whose keyframes are
/// turned (`tween-probes/matrices`): `line_rot` and `line_rot_plain` land
/// on the other side of a sine table entry on one frame (205/65536).
#[test]
fn orient_probe_matches_flash_8() {
    let rotated = 205;
    check(
        "guide-probes/orient",
        &[
            ("poly", 2, 1),
            ("poly_rev", 2, 1),
            ("poly_rot", 2, 1),
            ("poly_rot_big", 2, 1),
            ("poly_cw", 2, 1),
            ("poly_none", 2, 1),
            ("poly_scale", 2, 1),
            ("poly_ease", 2, 1),
            ("poly_corner", 2, 1),
            ("spiral", 2, 1),
            ("line_rot", rotated, 1),
            ("line_rot_plain", rotated, 1),
            ("line_flip", 2, 1),
            ("curve_orient", 2, 1),
        ],
    );
}

/// The `guides` fixture: straight, polyline and curved guides, ease, two
/// layers on one guide, a guide that changes mid-tween, a scaled, rotated
/// and faded instance and an off-centre transformation point are within 1
/// twip. With orient to path along curves, `orient` lands on the other side
/// of a sine table entry on one frame (frame 16: 89 against 89.19 degrees)
/// and `combo_orient`, turned and scaled, is 2/65536 off.
#[test]
fn guides_fixture_matches_flash_8() {
    check("guides", &[("orient", 216, 1), ("combo_orient", 2, 1)]);
}

/// Single quadratics (symmetric, shallow, a control point near either end,
/// almost straight, a hairpin), a cubic, an S, drawn reversed, travelled
/// backwards, a line then a curve: Flash 8's timing along a curve (up to
/// 101 twips off arc length) to the twip.
#[test]
fn curves_probe_matches_flash_8() {
    check("guide-probes/curves", &[]);
}
