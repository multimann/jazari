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
//! the same twip; on the six probes of that timing (`g6a` to `g6g`) the
//! number of instance frames a twip off is bounded too, and the walker's
//! cases (the progress going back, a plateau, an end keyframe in the
//! middle of the guide) are checked frame by frame. The worst error per
//! instance is printed (run with `--nocapture`).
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

/// What [`check`] compared: instance frames, and how many of them have a
/// translation off (by the bounds, a twip at most unless listed).
#[derive(Debug, Default, Clone, Copy)]
struct Tally {
    compared: usize,
    moved: usize,
}

/// The named instances after one frame, with their matrices.
type Named = BTreeMap<String, swf::Matrix>;

/// Publishes `fixture` and replays the root of our SWF and of `flash8.swf`:
/// the named instances after every frame, ours then Flash 8's. Both have
/// the same frames and the same names on each.
fn replay(fixture: &str) -> (Vec<Named>, Vec<Named>) {
    let doc = common::open(fixture);
    let out = common::publish_doc(&doc, BuildMode::Release);
    let errors = common::errors(&out);
    assert!(errors.is_empty(), "{fixture}: {errors:?}");
    let named = |swf: &[u8]| -> Vec<Named> {
        let (frames, _) = common::root_states(swf);
        frames
            .iter()
            .map(|dl| {
                dl.values()
                    .filter_map(|p| Some((p.name.clone()?, p.matrix)))
                    .collect()
            })
            .collect()
    };
    let ours = named(&out.swf.expect("a SWF"));
    let flash = named(&common::flash8(fixture));
    assert_eq!(ours.len(), flash.len(), "{fixture}: frame count");
    for (f, (o, e)) in ours.iter().zip(&flash).enumerate() {
        assert_eq!(
            o.keys().collect::<Vec<_>>(),
            e.keys().collect::<Vec<_>>(),
            "{fixture}: named instances at frame {}",
            f + 1
        );
    }
    (ours, flash)
}

/// How far apart two matrices are: a..d in 1/65536, tx/ty in twips.
fn apart(a: &swf::Matrix, b: &swf::Matrix) -> (i64, i64) {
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
    let tr =
        i64::from((a.tx.get() - b.tx.get()).abs()).max(i64::from((a.ty.get() - b.ty.get()).abs()));
    (lin, tr)
}

/// Publishes `fixture`, compares it with `flash8.swf` and checks the bounds
/// `(name, linear, translate)`; every other named instance is held to
/// `(0, 1)`.
fn check(fixture: &str, bounds: &[(&str, i64, i64)]) -> Tally {
    let (ours, flash) = replay(fixture);
    let mut worst: BTreeMap<String, Worst> = BTreeMap::new();
    let mut tally = Tally::default();
    for (f, (o, e)) in ours.iter().zip(&flash).enumerate() {
        for (name, a) in o {
            let (lin, tr) = apart(a, &e[name]);
            let w = worst.entry(name.clone()).or_default();
            w.linear = w.linear.max(lin);
            if tr > w.translate {
                w.translate = tr;
                w.at = f + 1;
            }
            tally.compared += 1;
            tally.moved += usize::from(tr > 0);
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
    tally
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
/// an off-centre transformation point and a curve: within 1 twip and
/// 2/65536. `line_rot` and `line_rot_plain` (turned keyframes) are exact
/// since keyframe angles and turns are taken in 1/65536 degree (205/65536
/// on one frame before, a sine table entry).
#[test]
fn orient_probe_matches_flash_8() {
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
            ("line_rot", 0, 0),
            ("line_rot_plain", 0, 0),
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

/// [`check`] for a probe of Flash 8's timing along curves (`g6a` to `g6g`,
/// MANIFEST "How Flash 8 publishes motion guides", the timing): every
/// instance within 1 twip and a..d exact on every frame, and no more
/// instance frames a twip off than `moved`, the rounding next to a half
/// twip that is not pinned down.
fn check_timing(fixture: &str, moved: usize) {
    let t = check(fixture, &[]);
    eprintln!(
        "{fixture}: {} of {} instance frames a twip off",
        t.moved, t.compared
    );
    assert!(
        t.moved <= moved,
        "{fixture}: {} instance frames a twip off (at most {moved})",
        t.moved
    );
}

/// Symmetric, flat, hairpin, lopsided and straight quadratics over 10, 20,
/// 40, 80 and 160 frames: a frame walks on from the one before, so the
/// frame count matters a little.
#[test]
fn g6a_frame_counts_probe_matches_flash_8() {
    check_timing("guide-probes/g6a", 23);
}

/// Quadratics scaled 0.5-3 times, and turned by 30 degrees and by steps of
/// 45: the timing scales with the curve and does not depend on its
/// direction.
#[test]
fn g6b_scaled_and_turned_probe_matches_flash_8() {
    check_timing("guide-probes/g6b", 19);
}

/// Straight quadratics whose control point sits at 1/16 to 15/16 of the
/// chord, travelled both ways, longer, over other frame counts and upright:
/// the timing follows the curve's parameter, not its shape.
#[test]
fn g6c_straight_quadratics_probe_matches_flash_8() {
    check_timing("guide-probes/g6c", 22);
}

/// Classic eases, keyframes in the middle of a curve, backwards, a start
/// keyframe off the path, a quadratic then a line, 3- and 5-frame tweens,
/// an end keyframe scaled and turned, a cubic and an S over 160 frames.
#[test]
fn g6d_eases_and_mid_path_probe_matches_flash_8() {
    check_timing("guide-probes/g6d", 24);
}

/// Custom eases whose progress dips back or starts steeply, backwards
/// across two quadratics, end keyframes in the middle of a cubic and of an
/// S.
#[test]
fn g6f_custom_eases_probe_matches_flash_8() {
    check_timing("guide-probes/g6f", 9);
}

/// Custom eases with a plateau at 0.5 on five curves, and dips from a
/// start keyframe in the middle of the curve.
#[test]
fn g6g_plateaus_probe_matches_flash_8() {
    check_timing("guide-probes/g6g", 6);
}

/// One named instance's translation (tx, ty in twips) after every frame.
fn track(frames: &[Named], name: &str) -> Vec<(i32, i32)> {
    frames
        .iter()
        .map(|dl| {
            let m = dl.get(name).unwrap_or_else(|| panic!("no instance {name}"));
            (m.tx.get(), m.ty.get())
        })
        .collect()
}

/// The 1-based frames on which `name`'s translation is not Flash 8's.
fn frames_off(ours: &[Named], flash: &[Named], name: &str) -> Vec<usize> {
    let (o, e) = (track(ours, name), track(flash, name));
    (0..o.len())
        .filter(|&f| o[f] != e[f])
        .map(|f| f + 1)
        .collect()
}

/// Custom eases whose progress goes back (`g6f`): along these guides x only
/// grows, so a frame whose x is smaller than the one before went back.
/// Flash 8 does so on 13 of frames 12-25 of `left_bigdip` and on 4 frames
/// of `left_dip`, where our walker has less left than the frame asks for and
/// starts again from the start keyframe (`src/tween/guide.rs`, rule 5); the
/// instance is where Flash 8 puts it on every frame, before, during and
/// after.
#[test]
fn the_walker_starts_again_where_the_progress_goes_back() {
    let (ours, flash) = replay("guide-probes/g6f");
    for name in ["left_dip", "left_bigdip"] {
        let e = track(&flash, name);
        let back: Vec<usize> = (1..e.len()).filter(|&f| e[f].0 < e[f - 1].0).collect();
        assert!(!back.is_empty(), "{name}: Flash 8 never goes back");
        assert_eq!(track(&ours, name), e, "{name}");
    }
}

/// Distance between two translations, twips.
fn dist(a: (i32, i32), b: (i32, i32)) -> f64 {
    f64::from(a.0 - b.0).hypot(f64::from(a.1 - b.1))
}

/// A custom ease that stays at 0.5 from 0.3 to 0.6 of a 40-frame tween
/// (`g6g`, frames 13-25 of the movie). Over a hairpin, where the parameter
/// speeds up after the walker, each frame on the plateau walks on a little
/// from a place with too much left and the next finds too little and starts
/// again: Flash 8 swings between two points 29 twips apart from frame 15 to
/// 25. Over a straight quadratic whose control point is at 3/4 of the chord,
/// where it slows down, the second frame starts again and lands 21 twips
/// further on, and the instance rests there to the plateau's end; the other
/// two curves rest likewise. Ours does the same on every frame.
#[test]
fn a_plateau_of_the_progress_swings_or_rests_as_in_flash_8() {
    let (ours, flash) = replay("guide-probes/g6g");
    let hairpin = track(&flash, "hair_plateau");
    // `hairpin[f - 1]` is frame f.
    for f in 15..=25 {
        assert!(dist(hairpin[f - 1], hairpin[f - 2]) > 20.0, "frame {f}");
        if f >= 17 {
            assert_eq!(hairpin[f - 1], hairpin[f - 3], "frame {f}");
        }
    }
    let line = track(&flash, "c7500_plateau");
    assert!(dist(line[13], line[12]) > 20.0);
    assert!(line[13..25].iter().all(|&p| p == line[13]));
    for name in ["c2500_plateau", "left_plateau"] {
        let e = track(&flash, name);
        assert!(e[13..25].iter().all(|&p| p == e[13]), "{name}");
    }
    for name in [
        "hair_plateau",
        "c7500_plateau",
        "c2500_plateau",
        "left_plateau",
    ] {
        assert_eq!(track(&ours, name), track(&flash, name), "{name}");
    }
}

/// End keyframes in the middle of the guide rather than at its end
/// (`g6d`, a quadratic; `g6f`, a cubic and an S): the way ends there, its
/// last segment cut at the end keyframe's point and measured afresh, which
/// moves every frame (`src/tween/guide.rs`, rule 4). Every frame is where
/// Flash 8 puts it but one per case, a twip off (rounding next to a half
/// twip, as everywhere on curves).
#[test]
fn the_way_ends_where_an_end_keyframe_in_the_middle_sits() {
    let (ours, flash) = replay("guide-probes/g6d");
    assert_eq!(frames_off(&ours, &flash, "left_mid_end"), [30]);
    assert_eq!(frames_off(&ours, &flash, "left_mid_both"), [30]);
    let (ours, flash) = replay("guide-probes/g6f");
    assert_eq!(frames_off(&ours, &flash, "cubic_to_mid"), [6]);
    assert_eq!(frames_off(&ours, &flash, "s_mid_mid"), [2]);
}
