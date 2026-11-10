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
            let tr = i64::from((a.matrix.tx.get() - b.matrix.tx.get()).abs())
                .max(i64::from((a.matrix.ty.get() - b.matrix.ty.get()).abs()));
            w.translate = w.translate.max(tr);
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
            "{name}/{layer}: worst a..d {} (frame {}), tx/ty {} twips, colour {}, filter frames {}",
            w.linear, w.at, w.translate, w.color, w.filter_frames
        );
    }
    out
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
/// the registration point at the end keyframes). Exact: `r42_48` (a
/// turned start keyframe), the axis-aligned layers and the eased, scaled
/// and multi-turn ones. The rest keep the residuals documented in
/// `src/tween/matrix.rs`: a frame next to a sine table entry can land on
/// its other side for a turned keyframe (about 200/65536 at scale 1, up to
/// 340 at larger scales), the scale Flash 8 takes for a truncated 6°
/// keyframe (`r0_6`, `r84_90`: 1/65536 on most frames, 7/65536 where that
/// moves an angle across a table entry) and the 16.16 undo of a turned
/// start keyframe (`r10_100`, `r170_m170`, `ccw_long`: 1-2/65536).
/// Translations are within 1 twip (2 on `r10_100` and `skew_xy`). Two of
/// them are worse than with the rule before the fixed-point products, and
/// are pinned below as known regressions.
#[test]
fn matrices_probe_matches_flash_8() {
    let (doc, ours, flash) = load(&probes_dir().join("matrices"));
    let r = compare("matrices", &doc, &ours, &flash);
    check(
        "matrices",
        &r,
        &[
            ("r0_6", 7, 1),
            ("r84_90", 7, 1),
            ("r10_100", 2, 2),
            ("skew_x", 199, 1),
            ("skew_y", 199, 1),
            ("skew_xy", 285, 2),
            ("no_scale", 316, 1),
            ("aniso", 340, 1),
            ("ccw_long", 190, 1),
            ("r170_m170", 2, 1),
        ],
    );
    // Known regressions, pinned (not bounds): the rule of e8586bc put
    // `r0_6` exactly and `r10_100` within 1 twip; the fixed-point products
    // move them by 1 more twip (from the scale near 1 and the undo rounding
    // that the rule does not reproduce), while no other layer's translation
    // got worse (`no_scale`'s a..d did, 299 to 316/65536, within the bound
    // it had). A change of either value, better or worse, must update this
    // pin and the residuals in `src/tween/matrix.rs` and the MANIFEST.
    for (layer, before, pinned) in [("r0_6", 0, 1), ("r10_100", 1, 2)] {
        let w = &r.iter().find(|(l, _)| l == layer).expect("probe layer").1;
        assert_eq!(
            w.translate, pinned,
            "matrices/{layer}: tx/ty {} twips ({before} before the fixed-point rule, {pinned} \
             pinned)",
            w.translate
        );
    }
}

/// The transformation point moves in a straight line and the fixed-point
/// products put the clip where Flash 8 does to the twip, rotated, scaled,
/// eased or about a corner. `tp_corner_cw` ends turned 45° and scaled 1.5,
/// a keyframe whose angle Flash 8 decomposes slightly differently (one
/// frame across a table entry, 97/65536) and translations within 1 twip.
#[test]
fn tpoint_probe_matches_flash_8() {
    let (doc, ours, flash) = load(&probes_dir().join("tpoint"));
    let r = compare("tpoint", &doc, &ours, &flash);
    check("tpoint", &r, &[("tp_corner_cw", 97, 1)]);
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
