//! Motion tweens against Flash 8, frame by frame.
//!
//! Each test publishes a fixture (the `tweens` and `smoke` fixtures and the
//! probes in `tests/fixtures/tween-probes`), simulates the root display
//! list of our SWF and of Flash 8's `flash8.swf`, pairs the movie clips of
//! both by depth order (one per tweened layer) and compares, per frame,
//! the matrix (Fixed16 units of a..d, twips of tx/ty), the colour transform
//! and the filters. The worst error per layer is printed (run with
//! `--nocapture`) and checked against the bound that layer is known to
//! meet; the bounds and the reasons for the non-zero ones are documented in
//! `tests/fixtures/MANIFEST.md` (section "tween-probes") and in
//! `src/tween/matrix.rs`.
//!
//! No Ruffle involved.

mod common;

use std::collections::BTreeMap;
use std::path::PathBuf;

use jazari_publish::BuildMode;
use jazari_xfl::model::{Element, SymbolKind};
use swf::{CharacterId, ColorTransform, Filter, Matrix, PlaceObjectAction, Tag};

/// What one depth holds after a frame.
#[derive(Debug, Clone, PartialEq)]
struct State {
    char: CharacterId,
    matrix: Matrix,
    cxform: ColorTransform,
    filters: Vec<Filter>,
}

/// The root display list after every frame, the sprites, and the width (in
/// twips) of every shape.
struct Movie {
    frames: Vec<BTreeMap<u16, State>>,
    sprites: Vec<CharacterId>,
    shape_width: BTreeMap<CharacterId, i32>,
}

fn simulate(bytes: &[u8]) -> Movie {
    common::with_parsed(bytes, |swf| {
        let mut movie = Movie {
            frames: Vec::new(),
            sprites: Vec::new(),
            shape_width: BTreeMap::new(),
        };
        let mut dl: BTreeMap<u16, State> = BTreeMap::new();
        for t in &swf.tags {
            match t {
                Tag::DefineShape(s) => {
                    movie.shape_width.insert(s.id, s.shape_bounds.width().get());
                }
                Tag::DefineSprite(s) => movie.sprites.push(s.id),
                Tag::RemoveObject(r) => {
                    dl.remove(&r.depth);
                }
                Tag::PlaceObject(p) => {
                    if let PlaceObjectAction::Place(id) = p.action {
                        dl.insert(
                            p.depth,
                            State {
                                char: id,
                                matrix: Matrix::IDENTITY,
                                cxform: ColorTransform::IDENTITY,
                                filters: Vec::new(),
                            },
                        );
                    }
                    if let Some(e) = dl.get_mut(&p.depth) {
                        if let PlaceObjectAction::Replace(id) = p.action {
                            e.char = id;
                        }
                        if let Some(m) = p.matrix {
                            e.matrix = m;
                        }
                        if let Some(c) = p.color_transform {
                            e.cxform = c;
                        }
                        if let Some(f) = &p.filters {
                            e.filters = f.clone();
                        }
                    }
                }
                Tag::ShowFrame => movie.frames.push(dl.clone()),
                _ => {}
            }
        }
        movie
    })
}

/// `tests/fixtures/tween-probes`.
fn probes_dir() -> PathBuf {
    common::fixtures_dir().join("tween-probes")
}

/// Opens, publishes and reads a fixture (`dir` holds `xfl/` and
/// `flash8.swf`); returns the document, ours and Flash's.
fn load(dir: &std::path::Path) -> (jazari_xfl::Document, Movie, Movie) {
    let (doc, _) = jazari_xfl::open(&dir.join("xfl"))
        .unwrap_or_else(|e| panic!("open {}: {e}", dir.display()));
    let out = common::publish_doc(&doc, BuildMode::Release);
    let errors = common::errors(&out);
    assert!(errors.is_empty(), "{}: {errors:?}", dir.display());
    let ours = simulate(&out.swf.expect("swf"));
    let flash = std::fs::read(dir.join("flash8.swf")).expect("flash8.swf");
    (doc, ours, simulate(&flash))
}

/// The root layers that hold a movie clip, bottom first: the order of the
/// sprites in the display list.
fn clip_layers(doc: &jazari_xfl::Document) -> Vec<String> {
    let Some(tl) = doc.scenes.first() else {
        return Vec::new();
    };
    tl.layers
        .iter()
        .rev()
        .filter(|l| {
            l.frames.iter().any(|f| {
                f.elements
                    .iter()
                    .any(|e| matches!(e, Element::Instance(i) if i.kind == SymbolKind::MovieClip))
            })
        })
        .map(|l| l.name.clone())
        .collect()
}

/// The worst differences seen on one layer.
#[derive(Debug, Default, Clone, Copy, PartialEq)]
struct Worst {
    /// a..d, in 1/65536.
    linear: i64,
    /// tx/ty, in twips.
    translate: i64,
    /// Colour transform numbers (multipliers in 1/256, offsets).
    color: i64,
    /// Frames whose filter lists differ (colour matrices within 1e-3).
    filter_frames: usize,
    /// Frame (1-based) of the worst linear difference.
    at: usize,
    /// Frames whose a..d differ.
    linear_frames: usize,
    /// Frames whose tx/ty differ.
    translate_frames: usize,
}

fn cx(c: &ColorTransform) -> [i64; 8] {
    [
        c.r_multiply.get().into(),
        c.g_multiply.get().into(),
        c.b_multiply.get().into(),
        c.a_multiply.get().into(),
        c.r_add.into(),
        c.g_add.into(),
        c.b_add.into(),
        c.a_add.into(),
    ]
}

/// Filter lists equal; colour matrices (Adjust Color) within 1e-3 of each
/// entry, relative for the offsets: Flash computes them in its own float
/// order and stores f32.
fn filters_match(a: &[Filter], b: &[Filter]) -> bool {
    a.len() == b.len()
        && a.iter().zip(b).all(|(x, y)| match (x, y) {
            (Filter::ColorMatrixFilter(p), Filter::ColorMatrixFilter(q)) => p
                .matrix
                .iter()
                .zip(&q.matrix)
                .all(|(u, v)| (u - v).abs() <= 1e-3 * v.abs().max(1.0)),
            _ => x == y,
        })
}

/// Compares the sprites of both movies frame by frame, per layer.
fn compare(
    name: &str,
    doc: &jazari_xfl::Document,
    ours: &Movie,
    flash: &Movie,
) -> Vec<(String, Worst)> {
    assert_eq!(ours.frames.len(), flash.frames.len(), "{name}: frame count");
    let layers = clip_layers(doc);
    let mut worst = vec![Worst::default(); layers.len()];
    for (f, (o, e)) in ours.frames.iter().zip(&flash.frames).enumerate() {
        let pick = |m: &Movie, dl: &BTreeMap<u16, State>| -> Vec<State> {
            dl.values()
                .filter(|s| m.sprites.contains(&s.char))
                .cloned()
                .collect()
        };
        let (o, e) = (pick(ours, o), pick(flash, e));
        assert_eq!(o.len(), e.len(), "{name}: sprites at frame {}", f + 1);
        assert!(
            o.len() <= layers.len(),
            "{name}: more sprites than clip layers"
        );
        for (i, (a, b)) in o.iter().zip(&e).enumerate() {
            let w = &mut worst[i];
            let lin = [
                a.matrix.a.get() - b.matrix.a.get(),
                a.matrix.b.get() - b.matrix.b.get(),
                a.matrix.c.get() - b.matrix.c.get(),
                a.matrix.d.get() - b.matrix.d.get(),
            ]
            .iter()
            .map(|d| i64::from(*d).abs())
            .max()
            .unwrap_or(0);
            if lin > w.linear {
                w.linear = lin;
                w.at = f + 1;
            }
            w.linear_frames += usize::from(lin > 0);
            let tr = i64::from((a.matrix.tx.get() - b.matrix.tx.get()).abs())
                .max(i64::from((a.matrix.ty.get() - b.matrix.ty.get()).abs()));
            w.translate = w.translate.max(tr);
            w.translate_frames += usize::from(tr > 0);
            let col = cx(&a.cxform)
                .iter()
                .zip(cx(&b.cxform))
                .map(|(x, y)| (x - y).abs())
                .max()
                .unwrap_or(0);
            w.color = w.color.max(col);
            if !filters_match(&a.filters, &b.filters) {
                if w.filter_frames == 0 {
                    eprintln!(
                        "{name}/{}: first filter difference at frame {}:\n  ours  {:?}\n  flash {:?}",
                        layers[i],
                        f + 1,
                        a.filters,
                        b.filters
                    );
                }
                w.filter_frames += 1;
            }
        }
    }
    let out: Vec<(String, Worst)> = layers.into_iter().zip(worst).collect();
    for (layer, w) in &out {
        eprintln!(
            "{name}/{layer}: worst a..d {} (frame {}, {} frames off), tx/ty {} twips ({} frames \
             off), colour {}, filter frames {}",
            w.linear,
            w.at,
            w.linear_frames,
            w.translate,
            w.translate_frames,
            w.color,
            w.filter_frames
        );
    }
    let (lin, tr) = frames_off(&out);
    eprintln!("{name}: {lin} frames with a..d off, {tr} with tx/ty off");
    out
}

/// The frames, summed over the layers, whose a..d and whose tx/ty differ
/// from Flash 8's.
fn frames_off(results: &[(String, Worst)]) -> (usize, usize) {
    results.iter().fold((0, 0), |(l, t), (_, w)| {
        (l + w.linear_frames, t + w.translate_frames)
    })
}

/// Asserts a layer's worst a..d, its frames with a..d off, its worst tx/ty
/// and its frames with tx/ty off, exactly: a known regression, pinned so
/// that any change to it, better or worse, shows.
fn pinned(
    name: &str,
    results: &[(String, Worst)],
    layer: &str,
    expected: (i64, usize, i64, usize),
) {
    let w = &results
        .iter()
        .find(|(l, _)| l == layer)
        .unwrap_or_else(|| panic!("{name}: no layer {layer}"))
        .1;
    assert_eq!(
        (w.linear, w.linear_frames, w.translate, w.translate_frames),
        expected,
        "{name}/{layer}: (worst a..d, frames off, worst tx/ty, frames off), pinned"
    );
}

/// Asserts per-layer bounds: `(layer, linear, translate)`; every layer not
/// listed must be exact. Colours and filters must always be exact.
fn check(name: &str, results: &[(String, Worst)], bounds: &[(&str, i64, i64)]) {
    for (layer, w) in results {
        let (lin, tr) = bounds
            .iter()
            .find(|(l, _, _)| l == layer)
            .map(|(_, a, b)| (*a, *b))
            .unwrap_or((0, 0));
        assert!(
            w.linear <= lin && w.translate <= tr,
            "{name}/{layer}: a..d off by {} (bound {lin}), tx/ty by {} twips (bound {tr})",
            w.linear,
            w.translate
        );
        assert_eq!(w.color, 0, "{name}/{layer}: colour transform differs");
        assert_eq!(w.filter_frames, 0, "{name}/{layer}: filters differ");
    }
}

/// The `tweens` fixture: CW/CCW/auto rotation, eased scale, alpha and
/// consecutive eased tweens: exact, including the eased move of
/// `consecutive` and the 1 twip Flash 8 moves the still `scale_ease` clip
/// by on frame 36 (both come from the fixed-point matrix products, see
/// `src/tween/matrix.rs`).
#[test]
fn tweens_fixture_matches_flash_8() {
    let dir = common::fixtures_dir().join("tweens");
    let (doc, ours, flash) = load(&dir);
    let r = compare("tweens", &doc, &ours, &flash);
    check("tweens", &r, &[]);
}

/// The `smoke` fixture's linear tween is exact.
#[test]
fn smoke_fixture_matches_flash_8() {
    let dir = common::fixtures_dir().join("smoke");
    let (doc, ours, flash) = load(&dir);
    let r = compare("smoke", &doc, &ours, &flash);
    check("smoke", &r, &[]);
}

/// Rotation, scale, skew, mirroring, rotate modes and "scale" off. The
/// probe set its matrices through JSFL, which truncates them to 16.16 and
/// left the transformation point where it was on the stage (so it is off
/// the registration point at the end keyframes). Exact: every layer whose
/// keyframes are plain turns (`r0_6`, `r42_48`, `r84_90`, `r10_100`,
/// `r170_m170`, `ccw_long`: the lengths and angles of `decompose`, the
/// undo of `undo`), the axis-aligned layers and the eased, scaled and
/// multi-turn ones. The skewed, anisotropic and "scale off" layers keep the
/// residual documented in `src/tween/matrix.rs`: Flash 8's arctangent is a
/// few 1/65536 degree off the exact one, so a frame next to a sine table
/// entry can land on its other side (about 200/65536 at scale 1, up to 321
/// at larger scales), translations within 1 twip. One of them is worse than
/// with the rule before the 16.16 angles, pinned below.
#[test]
fn matrices_probe_matches_flash_8() {
    let (doc, ours, flash) = load(&probes_dir().join("matrices"));
    let r = compare("matrices", &doc, &ours, &flash);
    check(
        "matrices",
        &r,
        &[
            ("skew_x", 199, 1),
            ("skew_y", 199, 1),
            ("skew_xy", 272, 1),
            ("no_scale", 321, 1),
            ("aniso", 314, 1),
        ],
    );
    // A known regression, pinned (not a bound): with angles in 1/65536
    // degree, `no_scale` (1.5 at 30° -> 0.5 at 120°, "scale" off) lands on
    // the wrong side of a table entry on 4 frames instead of 2 (frames 22
    // and 73 are new, 232 and 321/65536; frames 44 and 95 stay at 285 and
    // 316) and frame 20 is 2/65536 and 1 twip off (5 frames off, 2 before),
    // while the probe's frames with a..d off fell from 624 to 46 and those
    // with tx/ty off from 126 to 16 (`skew_xy` 78 -> 15, `aniso` 58 -> 6).
    // A change of this value, better or worse, must update this pin and the
    // residuals in `src/tween/matrix.rs` and the MANIFEST.
    let w = &r
        .iter()
        .find(|(l, _)| l == "no_scale")
        .expect("probe layer")
        .1;
    assert_eq!(
        w.linear, 321,
        "matrices/no_scale: a..d {} (316 before the 16.16 angles, 321 pinned)",
        w.linear
    );
}

/// The transformation point moves in a straight line and the fixed-point
/// products put the clip where Flash 8 does to the twip, rotated, scaled,
/// eased or about a corner: exact, `tp_corner_cw` (turned 45° and scaled
/// 1.5, a y axis one unit off the diagonal) included (97/65536 on one frame
/// and 1/65536 elsewhere before the keyframe lengths and angles were taken
/// Flash 8's way).
#[test]
fn tpoint_probe_matches_flash_8() {
    let (doc, ours, flash) = load(&probes_dir().join("tpoint"));
    let r = compare("tpoint", &doc, &ours, &flash);
    check("tpoint", &r, &[]);
}

/// How Flash 8 takes a keyframe's lengths and angles from its matrix
/// (MANIFEST, tween-probes/decompose): identity start keyframes, so the
/// in-betweens show the end keyframe's own decomposition. Exact but where
/// the residual arctangent puts a frame on the other side of a table entry
/// (`d30`, `d40t`, `d40r`, `d2x30`: 30° and 40° turns over 60 frames land
/// on an entry every frame or every third frame) or is a few units off
/// (`d42t`, `d42r`, `dgen2`: 1/65536).
///
/// A known regression, pinned: `d30` ends on the truncated 30° vector
/// (56755, 32768), 50 under a table entry, which Flash 8 takes from that
/// entry down and the length table does not (65535 against 65536,
/// `src/tween/matrix.rs`): a..d off on 32 frames instead of 7 (worst 196
/// both) and 1 twip on one frame. The near-entry window of 128 that gave it
/// lost on the held-out probes (all the tween probes: 1880 frames with a..d
/// off against 1596).
#[test]
fn decompose_probe_matches_flash_8() {
    let (doc, ours, flash) = load(&probes_dir().join("decompose"));
    let r = compare("decompose", &doc, &ours, &flash);
    check(
        "decompose",
        &r,
        &[
            ("d30", 196, 1),
            ("d40t", 199, 1),
            ("d40r", 209, 1),
            ("d42t", 1, 0),
            ("d42r", 1, 0),
            ("d2x30", 369, 1),
            ("dgen2", 1, 1),
        ],
    );
    pinned("decompose", &r, "d30", (196, 32, 1, 1));
    assert_eq!(
        frames_off(&r),
        (51, 9),
        "decompose: frames off (a..d, tx/ty)"
    );
}

/// How Flash 8 undoes a start keyframe (MANIFEST, tween-probes/undo): turns
/// set with `element.matrix` and made with `rotateSelection`, rounded
/// turns, axis-aligned scales, scaled, skewed and mirrored keyframes, each
/// tweened back to the identity. Exact but the arctangent residual on the
/// layers whose turn lands on table entries (`ut30`, `ur30`, `ut37`,
/// `ut240`, `ur240`, `uc*` at 30° and 50°) and a few units elsewhere.
///
/// A known regression, pinned: `ut240` starts on the same truncated vector
/// as `decompose` `d30` (cos and sin of 240° set raw), so its undo and
/// lengths are one unit off: a..d off on 29 frames instead of 1 (worst 24,
/// 23 before) and 1 twip on 4 frames. `ur240`, turned by `rotateSelection`,
/// is unchanged.
#[test]
fn undo_probe_matches_flash_8() {
    let (doc, ours, flash) = load(&probes_dir().join("undo"));
    let r = compare("undo", &doc, &ours, &flash);
    check(
        "undo",
        &r,
        &[
            ("ut30", 197, 1),
            ("ut37", 191, 1),
            ("ut42", 1, 0),
            ("ut150", 1, 1),
            ("ut240", 24, 1),
            ("ur30", 196, 2),
            ("ur37", 1, 1),
            ("ur150", 1, 1),
            ("ur240", 199, 1),
            ("uc15_30", 277, 1),
            ("uc08_50", 152, 2),
            ("uc_sk30_10", 198, 1),
            ("uc_sel15_30", 278, 1),
        ],
    );
    pinned("undo", &r, "ut240", (24, 29, 1, 4));
    assert_eq!(frames_off(&r), (71, 26), "undo: frames off (a..d, tx/ty)");
}

/// Held out (MANIFEST, tween-probes/heldout): random start and end
/// keyframes, pure turns, anisotropic and skewed ones, identity starts and
/// ends, and end axes `(65536, 1024·i − k)` next to a table entry. No rule
/// of `src/tween/matrix.rs` was fitted on it before it was built (the
/// length table's near-entry window was afterwards); it scores them. The
/// bounds are the measured worsts and the frames off are pinned, so a
/// change of the rules shows here, better or worse. Within 173/65536
/// (`kb1`; 4 elsewhere) and 2 twips. `kb6`, a skewed keyframe turning
/// about 176°, was off on every in-between (131371/65536) before each
/// axis turned its own way.
#[test]
fn heldout_probe_scores_the_rules() {
    let (doc, ours, flash) = load(&probes_dir().join("heldout"));
    let r = compare("heldout", &doc, &ours, &flash);
    check(
        "heldout",
        &r,
        &[
            ("ra3", 4, 1),
            ("ra4", 2, 1),
            ("ra5", 4, 1),
            ("ra7", 2, 1),
            ("ra9", 1, 0),
            ("ra12", 1, 1),
            ("kb0", 3, 1),
            ("kb1", 173, 1),
            ("kb2", 2, 1),
            ("kb3", 3, 0),
            ("kb4", 3, 1),
            ("kb5", 2, 1),
            ("kb7", 2, 1),
            ("kb8", 3, 2),
            ("kb9", 3, 1),
            ("kb12", 2, 2),
            ("kb13", 3, 2),
            ("ia0", 2, 2),
            ("ia2", 1, 1),
            ("ia3", 1, 2),
            ("ui1", 3, 1),
            ("ui2", 2, 1),
            ("ui4", 4, 2),
            ("ne0", 1, 0),
            ("ne1", 1, 2),
            ("ne2", 2, 1),
            ("ne6", 1, 0),
            ("ne7", 1, 2),
            ("ne8", 1, 2),
            ("ne10", 1, 1),
            ("ne13", 2, 1),
        ],
    );
    assert_eq!(
        frames_off(&r),
        (649, 242),
        "heldout: frames off (a..d, tx/ty)"
    );
}

/// The second held-out probe (MANIFEST, tween-probes/heldout2): mirrored
/// and scaled axis-aligned start keyframes, end axes just under a table
/// entry, skewed keyframes turning about 180°. The length table's
/// near-entry window was fitted on its `nf*` layers. Within 2/65536 and 1
/// twip; the mirrored start keyframes tweened to the identity (`ax3`,
/// `ax7`, `ax11`) and the skewed keyframes turning 180° ± 8° (`sk*`) were
/// off on every in-between (up to 223700/65536) before each axis turned
/// its own way.
#[test]
fn heldout2_probe_scores_the_rules() {
    let (doc, ours, flash) = load(&probes_dir().join("heldout2"));
    let r = compare("heldout2", &doc, &ours, &flash);
    check(
        "heldout2",
        &r,
        &[
            ("ax2", 2, 1),
            ("ax10", 2, 1),
            ("nf5", 2, 1),
            ("nf8", 1, 1),
            ("nf13", 1, 1),
            ("nf14", 2, 0),
            ("nf15", 1, 1),
            ("sk0", 2, 1),
            ("sk3", 2, 1),
        ],
    );
    assert_eq!(
        frames_off(&r),
        (183, 59),
        "heldout2: frames off (a..d, tx/ty)"
    );
}

/// The third held-out probe (MANIFEST, tween-probes/heldout3), built after
/// the near-entry window was fitted, to choose it: random turns with two
/// scales, end axes 1 to 60 under a table entry with any larger component,
/// random starts tweened to the identity, random pure turns. Within
/// 3/65536 and 2 twips; a window of 128 left 512 frames with a..d off and
/// 208 with tx/ty off where this rule leaves the pinned 417 and 149.
#[test]
fn heldout3_probe_scores_the_rules() {
    let (doc, ours, flash) = load(&probes_dir().join("heldout3"));
    let r = compare("heldout3", &doc, &ours, &flash);
    check(
        "heldout3",
        &r,
        &[
            ("la1", 2, 1),
            ("la2", 1, 0),
            ("la7", 1, 1),
            ("la9", 1, 1),
            ("la13", 1, 2),
            ("la14", 1, 0),
            ("la15", 1, 1),
            ("la18", 1, 0),
            ("la19", 1, 1),
            ("nm2", 2, 1),
            ("nm5", 2, 1),
            ("nm6", 2, 0),
            ("nm7", 1, 1),
            ("nm8", 1, 1),
            ("nm9", 1, 0),
            ("nm11", 1, 1),
            ("nm12", 1, 1),
            ("nm13", 1, 2),
            ("nm15", 1, 0),
            ("ui7", 2, 1),
            ("ra5", 3, 1),
            ("ra7", 2, 2),
        ],
    );
    assert_eq!(
        frames_off(&r),
        (417, 149),
        "heldout3: frames off (a..d, tx/ty)"
    );
}

/// How each axis turns (MANIFEST, tween-probes/halfturns): exact half
/// turns in auto, CW and CCW modes, mirrored start and end keyframes,
/// skewed keyframes turning 180° ± 8° with a skew change of ±12°, a 20°
/// turn with a skew change of ±170°, and CW and CCW tweens whose y axis
/// turns a few degrees against the x axis. Exact but the arctangent
/// residual of `src/tween/matrix.rs` (about 200/65536 where a frame lands
/// next to a sine table entry: `msx_s_a`, `mb_a`, `sa1p`, `sa4p`, `kzp`)
/// and a few units on the skewed CW/CCW layers. With the y axis turned by
/// the x axis's turn plus the skew change, 20 of the 43 layers were off on
/// every in-between (1327 frames with a..d off, 778 with tx/ty off).
#[test]
fn halfturns_probe_matches_flash_8() {
    let (doc, ours, flash) = load(&probes_dir().join("halfturns"));
    let r = compare("halfturns", &doc, &ours, &flash);
    check(
        "halfturns",
        &r,
        &[
            ("msx_s_a", 179, 1),
            ("mb_a", 196, 0),
            ("sa1p", 196, 1),
            ("sa3p", 3, 1),
            ("sa4p", 223, 0),
            ("sc1pcw", 2, 1),
            ("sc1pccw", 1, 1),
            ("sc1ncw", 2, 2),
            ("sc1nccw", 2, 1),
            ("kzp", 203, 1),
        ],
    );
    assert_eq!(
        frames_off(&r),
        (179, 47),
        "halfturns: frames off (a..d, tx/ty)"
    );
}

/// Translations that land on or next to a half twip (MANIFEST,
/// tween-probes/halves): Flash 8 rounds some of them the other way, the
/// same frames with and without a guide that Flash ignores (a residual of
/// `src/tween/matrix.rs`), 1 twip at most. Exact: the moves of 1 and 3
/// twips over 2 frames and the eased-in one; along a straight guide all
/// but three of the guided moves.
#[test]
fn halves_probe_matches_flash_8() {
    let (doc, ours, flash) = load(&probes_dir().join("halves"));
    let r = compare("halves", &doc, &ours, &flash);
    let moves = [
        "y500m", "y500", "x500m", "x500", "diag", "s15", "e5", "n10_5", "n10_25", "n6_3", "n12_6",
        "n40_20", "n40_60", "ease",
    ];
    let names: Vec<String> = ["p_", "g_"]
        .iter()
        .flat_map(|p| moves.iter().map(move |m| format!("{p}{m}")))
        .chain(["f_x500", "f_diag", "f_s15"].map(String::from))
        .collect();
    let bounds: Vec<(&str, i64, i64)> = names.iter().map(|n| (n.as_str(), 0, 1)).collect();
    check("halves", &r, &bounds);
}

/// More plain moves onto exact half twips (MANIFEST, tween-probes/halves2):
/// axis moves of -100 to -2500 twips and of +700 and +2500, moves with
/// dy = -500 and dx from 100 to 3200 twips, and the same moves per frame
/// over 20 and 80 frames. Every layer is 1 twip off on some of its
/// half-twip frames (the residual of `src/tween/matrix.rs`); the frames
/// off are pinned, so that a rule for them shows here, better or worse.
#[test]
fn halves2_probe_scores_the_rounding() {
    let (doc, ours, flash) = load(&probes_dir().join("halves2"));
    let r = compare("halves2", &doc, &ours, &flash);
    let bounds: Vec<(&str, i64, i64)> = r.iter().map(|(n, _)| (n.as_str(), 0, 1)).collect();
    check("halves2", &r, &bounds);
    assert_eq!(
        frames_off(&r),
        (0, 155),
        "halves2: frames off (a..d, tx/ty)"
    );
}

/// What `halves2` shows of Flash 8's own rounding, read from `flash8.swf`
/// alone (MANIFEST, "Translations next to a half twip"; numbers there are
/// these steps). A layer moves by `d` twips over `n` frames; its step `k`
/// is the root's frame `k + 1`. Against `P0 + d·k/n` rounded half up,
/// Flash 8 differs only where `d·k/n` is an exact half twip, and then by
/// rounding it down; the steps depend on the move, so they are pinned.
#[test]
fn halves2_flash_8_rounds_some_half_twips_down() {
    let (doc, _, flash) = load(&probes_dir().join("halves2"));
    let layers = clip_layers(&doc);
    let scene = doc.scenes.first().expect("a scene");
    let at = |f: usize, i: usize| -> (i64, i64) {
        let s = flash.frames[f]
            .values()
            .filter(|s| flash.sprites.contains(&s.char))
            .nth(i)
            .expect("the layer's clip");
        (i64::from(s.matrix.tx.get()), i64::from(s.matrix.ty.get()))
    };
    let mut steps: BTreeMap<&str, Vec<i64>> = BTreeMap::new();
    let mut values = 0;
    for (i, layer) in layers.iter().enumerate() {
        let tween = scene
            .layers
            .iter()
            .find(|l| &l.name == layer)
            .expect("the layer");
        let n = i64::from(tween.frames[1].index);
        let p0 = at(0, i);
        let p1 = at(usize::try_from(n).expect("a frame"), i);
        let mut off = Vec::new();
        for k in 1..n {
            let f = at(usize::try_from(k).expect("a frame"), i);
            let axes = [(p0.0, p1.0, f.0), (p0.1, p1.1, f.1)];
            for (a0, a1, got) in axes {
                let dk = (a1 - a0) * k;
                let exact = a0 + (2 * dk + n).div_euclid(2 * n);
                if got != exact {
                    assert_eq!(
                        (2 * dk).rem_euclid(2 * n),
                        n,
                        "{layer} step {k}: off where d·k/n is not a half twip"
                    );
                    assert_eq!(
                        got,
                        exact - 1,
                        "{layer} step {k}: a half twip not rounded down"
                    );
                    values += 1;
                    if off.last() != Some(&k) {
                        off.push(k);
                    }
                }
            }
        }
        steps.insert(layer.as_str(), off);
    }
    eprintln!("halves2: Flash 8 against exact k/n: {values} values; steps {steps:?}");
    let count = |l: &str| steps[l].len();
    assert_eq!(
        steps["a_y500m"],
        [9, 19],
        "a_y500m: steps (root frames 10, 20)"
    );
    assert_eq!(steps["a_y700m"], [7, 19, 29, 39], "a_y700m: steps");
    assert_eq!(steps["b_100"], [9], "b_100: steps");
    assert!(
        steps["a_y700"].contains(&5),
        "a_y700: step 5, where k/n = 1/8"
    );
    let counts = [
        ("a_y100m", 0),
        ("a_y300m", 0),
        ("a_y2500m", 7),
        ("a_y700", 9),
        ("b_400", 7),
        ("b_800", 13),
        ("b_1600", 16),
        ("b_3200", 15),
        ("b_1600p", 0),
        ("c_n20", 0),
        ("c_n20d", 0),
        ("c_n80", 13),
        ("c_n80d", 35),
    ];
    for (layer, expected) in counts {
        assert_eq!(count(layer), expected, "{layer}: steps off");
    }
    assert_eq!(steps["b_m1600"], steps["b_1600"], "b_m1600: as b_1600");
    assert_eq!(steps["b_swap"], steps["b_1600"], "b_swap: as b_1600");
    let frames: usize = steps.values().map(Vec::len).sum();
    assert_eq!(
        (frames, values),
        (177, 177),
        "halves2: frames and values off"
    );
}

/// Classic ease at ±30/±70/±100 on moves, ±50/±100 on scales, ease 60 on
/// a turning, growing and fading clip, and custom ease curves: exact
/// (`scaleSelection` nudged the transformation point of the scaled clips
/// by 0.05 px, which the fixed-point products reproduce), except
/// `custom_and_classic` (a custom curve with a classic ease also set: the
/// curve wins), 1 twip off on two frames.
#[test]
fn ease_probe_matches_flash_8() {
    let (doc, ours, flash) = load(&probes_dir().join("ease"));
    let r = compare("ease", &doc, &ours, &flash);
    check("ease", &r, &[("custom_and_classic", 0, 1)]);
}

/// Colour effects and filter lists: exact (Adjust Color matrices to f32
/// precision).
#[test]
fn color_probe_matches_flash_8() {
    let (doc, ours, flash) = load(&probes_dir().join("color"));
    let r = compare("color", &doc, &ours, &flash);
    check("color", &r, &[]);
}

/// The flattened `Counter` graphic shows the same frame as Flash 8 in and
/// after motion tweens, for every loop mode, sync on and off.
#[test]
fn graphics_probe_matches_flash_8() {
    let (_, ours, flash) = load(&probes_dir().join("graphics"));
    let bars = |m: &Movie| -> Vec<Vec<(i32, i32, i32)>> {
        m.frames
            .iter()
            .map(|f| {
                let mut v: Vec<(i32, i32, i32)> = f
                    .values()
                    .filter_map(|s| {
                        let w = m.shape_width.get(&s.char)?;
                        Some((s.matrix.ty.get(), s.matrix.tx.get(), *w))
                    })
                    .collect();
                v.sort_unstable();
                v
            })
            .collect()
    };
    let (o, e) = (bars(&ours), bars(&flash));
    assert_eq!(o.len(), e.len());
    for (f, (a, b)) in o.iter().zip(&e).enumerate() {
        assert_eq!(a, b, "graphics: frame {}", f + 1);
    }
}

/// One visible object of the root, whatever its depth and character id: a
/// shape by its bounds on the stage (so a drawing object baked into its
/// edges equals one placed with its matrix), a sprite by its matrix; both
/// with their colour transform.
#[derive(Debug, PartialEq)]
enum Seen {
    Shape([i64; 4], [i64; 8]),
    Sprite(Matrix, [i64; 8]),
}

/// The root's visible objects after every frame, bottom first.
fn seen(bytes: &[u8]) -> Vec<Vec<Seen>> {
    let (frames, chars) = common::root_states(bytes);
    frames
        .iter()
        .map(|dl| {
            dl.values()
                .filter_map(|p| match chars.get(&p.char)? {
                    common::CharInfo::Shape(r) => {
                        let m = &p.matrix;
                        let (a, b, c, d) = (
                            f64::from(m.a.get()) / 65536.0,
                            f64::from(m.b.get()) / 65536.0,
                            f64::from(m.c.get()) / 65536.0,
                            f64::from(m.d.get()) / 65536.0,
                        );
                        let mut bounds = [i64::MAX, i64::MAX, i64::MIN, i64::MIN];
                        for x in [r.x_min.get(), r.x_max.get()] {
                            for y in [r.y_min.get(), r.y_max.get()] {
                                let (x, y) = (f64::from(x), f64::from(y));
                                let sx = (a * x + c * y).round() as i64 + i64::from(m.tx.get());
                                let sy = (b * x + d * y).round() as i64 + i64::from(m.ty.get());
                                bounds = [
                                    bounds[0].min(sx),
                                    bounds[1].min(sy),
                                    bounds[2].max(sx),
                                    bounds[3].max(sy),
                                ];
                            }
                        }
                        Some(Seen::Shape(bounds, cx(&p.cxform)))
                    }
                    common::CharInfo::Sprite => Some(Seen::Sprite(p.matrix, cx(&p.cxform))),
                    common::CharInfo::Other => None,
                })
                .collect()
        })
        .collect()
}

/// Classic tweens between keyframes that do not hold one instance of the
/// same symbol (MANIFEST, tween-probes/swap): graphic -> another graphic
/// (the inner clip moves), a fading graphic swap, clip -> another clip with
/// an ease, multi-element keyframes (only the bottom element moves, the
/// others are hidden), ends that are a shape or blank (nothing moves), and
/// the `Tween N` graphics `createMotionTween` makes. Every frame shows the
/// same objects as Flash 8, in the same stacking order, at the same place,
/// to the twip.
#[test]
fn swap_probe_matches_flash_8() {
    let dir = probes_dir().join("swap");
    let (doc, _) = jazari_xfl::open(&dir.join("xfl")).expect("open swap");
    let out = common::publish_doc(&doc, BuildMode::Release);
    let errors = common::errors(&out);
    assert!(errors.is_empty(), "{errors:?}");
    let ours = seen(&out.swf.expect("swf"));
    let flash = seen(&std::fs::read(dir.join("flash8.swf")).expect("flash8.swf"));
    assert_eq!(ours.len(), flash.len(), "frame count");
    for (f, (o, e)) in ours.iter().zip(&flash).enumerate() {
        assert_eq!(o, e, "swap: frame {}", f + 1);
    }
}
