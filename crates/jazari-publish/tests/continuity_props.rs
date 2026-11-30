//! Random timelines against the invariants of instance continuity and depth
//! planning (`src/timeline/plan.rs`): every frame shows what the keyframes
//! say, in stacking order, on distinct depths; the display list is never
//! asked to place on an occupied depth or to move or remove an empty one;
//! an instance that Flash 8's walk continues keeps its depth and is not
//! placed again, and an instance it does not continue is placed anew; a
//! mask clips exactly the layers it masks, whatever the keyframes of the
//! group do. The documents mix movie clips (named or not), buttons, drawing
//! objects, graphics of one and of several keyframes, classic tweens, gaps
//! between keyframes and masks.

use std::collections::{BTreeMap, HashMap};

use jazari_publish::{BuildMode, PublishOptions, PublishOutput, Severity, publish};
use jazari_xfl::Document;
use jazari_xfl::model::{
    Edge, Element, FillStyle, Frame, GraphicPlayback, Layer, LayerKind, Matrix, MotionTween,
    PathCmd, Pt, Rgba, Shape, Symbol, SymbolInstance, SymbolKind, Timeline, Tween,
};
use swf::{PlaceObjectAction, Tag};

/// A filled square drawing object (baked into its character when placed).
fn square(size: f64, matrix: Matrix) -> Shape {
    Shape {
        matrix,
        fills: vec![FillStyle::Solid(Rgba::opaque(200, 0, 0))],
        edges: vec![Edge {
            fill0: 0,
            fill1: 1,
            stroke: 0,
            path: vec![
                PathCmd::MoveTo(Pt::new(0.0, 0.0)),
                PathCmd::LineTo(Pt::new(size, 0.0)),
                PathCmd::LineTo(Pt::new(size, size)),
                PathCmd::LineTo(Pt::new(0.0, size)),
                PathCmd::LineTo(Pt::new(0.0, 0.0)),
            ],
        }],
        is_drawing_object: true,
        ..Shape::default()
    }
}

fn inst(item: &str, kind: SymbolKind, matrix: Matrix) -> SymbolInstance {
    SymbolInstance {
        library_item: item.to_owned(),
        kind,
        matrix,
        graphic: (kind == SymbolKind::Graphic).then(GraphicPlayback::default),
        ..SymbolInstance::default()
    }
}

fn kf(index: u32, duration: u32, elements: Vec<Element>) -> Frame {
    Frame {
        index,
        duration,
        elements,
        ..Frame::default()
    }
}

fn layer(name: &str, frames: Vec<Frame>) -> Layer {
    Layer {
        name: name.to_owned(),
        frames,
        ..Layer::default()
    }
}

fn add_symbol(doc: &mut Document, name: &str, kind: SymbolKind, layers: Vec<Layer>) {
    std::sync::Arc::make_mut(&mut doc.library).symbols.insert(
        name.to_owned(),
        Symbol {
            name: name.to_owned(),
            kind,
            timeline: Timeline {
                name: name.to_owned(),
                layers,
            },
            ..Symbol::default()
        },
    );
}

struct Rng(u64);

impl Rng {
    fn next(&mut self) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0
    }

    fn below(&mut self, n: u64) -> u64 {
        self.next() % n
    }
}

/// What an element of a test document is.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Kind {
    /// A movie clip of a symbol, with an instance name or not.
    Clip(&'static str, Option<&'static str>),
    /// A button.
    Button,
    /// A graphic of one keyframe holding two clips.
    G0,
    /// A graphic of one keyframe holding one clip.
    G1,
    /// A looping graphic of three keyframes (five frames) whose clips
    /// continue one another in part.
    G2,
    /// A drawing object.
    Shape,
}

impl Kind {
    fn is_instance(self) -> bool {
        self != Kind::Shape
    }

    /// The continuity key of a top-level element (`None`: never continues).
    fn key(self) -> Option<(&'static str, Option<&'static str>)> {
        match self {
            Kind::Clip(item, name) => Some((item, name)),
            Kind::Button => Some(("B", None)),
            Kind::G0 => Some(("G0", None)),
            Kind::G1 => Some(("G1", None)),
            Kind::G2 => Some(("G2", None)),
            Kind::Shape => None,
        }
    }
}

/// The inner clips of G2 per inner frame, bottom first, as twip offsets
/// added to the instance's own `ty`.
const G2_FRAMES: [&[i32]; 5] = [&[3, 4], &[3, 4], &[4], &[5, 4, 6], &[5, 4, 6]];

/// Pixels between the layers' x positions (the x of a placement tells its
/// layer).
const LAYER_X: f64 = 1000.0;

fn element(kind: Kind, layer: usize, id: i32) -> Element {
    let m = Matrix::translate(LAYER_X * (layer + 1) as f64, f64::from(id));
    match kind {
        Kind::Clip(item, name) => {
            let mut i = inst(item, SymbolKind::MovieClip, m);
            i.name = name.map(str::to_owned);
            Element::Instance(i)
        }
        Kind::Button => Element::Instance(inst("B", SymbolKind::Button, m)),
        Kind::G0 => Element::Instance(inst("G0", SymbolKind::Graphic, m)),
        Kind::G1 => Element::Instance(inst("G1", SymbolKind::Graphic, m)),
        Kind::G2 => Element::Instance(inst("G2", SymbolKind::Graphic, m)),
        Kind::Shape => Element::Shape(square(50.0, m)),
    }
}

/// The sort keys (twips) of what an element shows at `elapsed` frames
/// after its keyframe, bottom first: an instance's `ty`, a shape's top.
fn shows(kind: Kind, id: i32, elapsed: u32) -> Vec<i32> {
    let base = id * 20;
    match kind {
        Kind::Clip(..) | Kind::Button | Kind::G1 | Kind::Shape => vec![base],
        Kind::G0 => vec![base + 1, base + 2],
        Kind::G2 => G2_FRAMES[elapsed as usize % 5]
            .iter()
            .map(|o| base + o)
            .collect(),
    }
}

/// The library every test document uses.
fn library(d: &mut Document) {
    for name in ["M0", "M1", "M2"] {
        add_symbol(
            d,
            name,
            SymbolKind::MovieClip,
            vec![layer(
                "l",
                vec![kf(
                    0,
                    1,
                    vec![Element::Shape(square(5.0, Matrix::IDENTITY))],
                )],
            )],
        );
    }
    add_symbol(
        d,
        "B",
        SymbolKind::Button,
        vec![layer(
            "l",
            vec![kf(
                0,
                4,
                vec![Element::Shape(square(7.0, Matrix::IDENTITY))],
            )],
        )],
    );
    let at = |item: &str, ty_twips: i32, name: Option<&str>| {
        let mut i = inst(
            item,
            SymbolKind::MovieClip,
            Matrix::translate(0.0, f64::from(ty_twips) / 20.0),
        );
        i.name = name.map(str::to_owned);
        Element::Instance(i)
    };
    add_symbol(
        d,
        "G0",
        SymbolKind::Graphic,
        vec![
            layer("top", vec![kf(0, 1, vec![at("M1", 2, None)])]),
            layer("bottom", vec![kf(0, 1, vec![at("M0", 1, None)])]),
        ],
    );
    add_symbol(
        d,
        "G1",
        SymbolKind::Graphic,
        vec![layer("only", vec![kf(0, 1, vec![at("M2", 0, None)])])],
    );
    add_symbol(
        d,
        "G2",
        SymbolKind::Graphic,
        vec![layer(
            "l",
            vec![
                kf(0, 2, vec![at("M0", 3, Some("a")), at("M1", 4, Some("b"))]),
                kf(2, 1, vec![at("M1", 4, Some("b"))]),
                kf(
                    3,
                    2,
                    vec![at("M2", 5, None), at("M1", 4, Some("b")), at("M0", 6, None)],
                ),
            ],
        )],
    );
}

/// One keyframe of the spec: index, duration, tween, elements.
type Key = (u32, u32, bool, Vec<(Kind, i32)>);

struct Case {
    doc: Document,
    /// Per layer (XFL order, top first), its keyframes.
    layers: Vec<Vec<Key>>,
    /// The mask layer and the layers it masks.
    mask: Option<(usize, Vec<usize>)>,
    frames: u32,
}

fn random_case(rng: &mut Rng) -> Case {
    const KINDS: [Kind; 10] = [
        Kind::Clip("M0", None),
        Kind::Clip("M0", Some("a")),
        Kind::Clip("M1", None),
        Kind::Clip("M1", Some("a")),
        Kind::Clip("M2", Some("b")),
        Kind::Button,
        Kind::G0,
        Kind::G1,
        Kind::G2,
        Kind::Shape,
    ];
    let mut id = 1;
    let n_layers = 1 + rng.below(5) as usize;
    let mask = (n_layers >= 2 && rng.below(2) == 0).then(|| {
        let at = if n_layers >= 3 {
            rng.below(2) as usize
        } else {
            0
        };
        let masked = 1 + rng.below((n_layers - at - 1).min(2) as u64) as usize;
        (at, (at + 1..=at + masked).collect::<Vec<_>>())
    });
    let mut layers = Vec::new();
    let mut spec = Vec::new();
    let mut frames = 0;
    for li in 0..n_layers {
        let is_mask = mask.as_ref().is_some_and(|(m, _)| *m == li);
        let total = 2 + rng.below(10) as u32;
        let mut t = 0;
        let mut kfs = Vec::new();
        let mut sp = Vec::new();
        while t < total {
            // Now and then a gap without a keyframe.
            if t > 0 && rng.below(6) == 0 {
                t += 1 + rng.below(2) as u32;
                continue;
            }
            let dur = 1 + rng.below(4) as u32;
            let n = rng.below(5) as usize;
            let mut els = Vec::new();
            let mut ks = Vec::new();
            for _ in 0..n {
                let k = if is_mask {
                    [Kind::Shape, Kind::Clip("M0", None), Kind::Clip("M1", None)]
                        [rng.below(3) as usize]
                } else {
                    KINDS[rng.below(KINDS.len() as u64) as usize]
                };
                els.push(element(k, li, id));
                ks.push((k, id));
                id += 1;
            }
            let tween = rng.below(3) == 0;
            let mut f = kf(t, dur, els);
            if tween {
                f.tween = Tween::Motion(MotionTween::default());
            }
            kfs.push(f);
            sp.push((t, dur, tween, ks));
            t += dur;
            frames = frames.max(t);
        }
        let mut l = layer(&format!("L{li}"), kfs);
        if let Some((m, masked)) = &mask {
            if *m == li {
                l.kind = LayerKind::Mask;
            } else if masked.contains(&li) {
                l.parent = Some(*m);
            }
        }
        layers.push(l);
        spec.push(sp);
    }
    let mut doc = Document {
        scenes: vec![Timeline {
            name: "Scene 1".into(),
            layers,
        }],
        ..Document::default()
    };
    library(&mut doc);
    Case {
        doc,
        layers: spec,
        mask,
        frames,
    }
}

/// Where an expected entry comes from: (layer, keyframe, element).
type Origin = (usize, usize, usize);

/// What the content layers (not the mask) show at frame `f`, bottom first:
/// per entry its layer, its sort key (`None`: a tweened lead, which moves)
/// and its origin.
fn expected(case: &Case, f: u32) -> Vec<(usize, Option<i32>, Origin)> {
    let mut out = Vec::new();
    for (li, kfs) in case.layers.iter().enumerate().rev() {
        if case.mask.as_ref().is_some_and(|(m, _)| *m == li) {
            continue;
        }
        let Some(ki) = kfs.iter().position(|k| k.0 <= f && f < k.0 + k.1) else {
            continue;
        };
        let (index, dur, tween, els) = &kfs[ki];
        let elapsed = f - index;
        let next = kfs.get(ki + 1).filter(|n| n.0 == index + dur);
        let tweening = *tween
            && elapsed > 0
            && els.first().is_some_and(|e| e.0.is_instance())
            && next.is_some_and(|n| n.3.first().is_some_and(|e| e.0.is_instance()));
        for (ei, (k, id)) in els.iter().enumerate() {
            if tweening && ei > 0 {
                continue;
            }
            // Consecutive drawing objects are one shape character.
            if *k == Kind::Shape && ei > 0 && els[ei - 1].0 == Kind::Shape {
                continue;
            }
            for key in shows(*k, *id, elapsed) {
                out.push((li, (!tweening).then_some(key), (li, ki, ei)));
            }
        }
    }
    out
}

fn run(doc: &Document) -> PublishOutput {
    let fonts = jazari_text::FontLibrary::embedded_only();
    let as2 = jazari_as2::Compiler::new(Default::default());
    publish(
        doc,
        &PublishOptions {
            mode: BuildMode::Release,
            compress: false,
        },
        &fonts,
        &as2,
    )
}

/// What is at one depth of the replayed display list.
#[derive(Debug, Clone, Copy)]
struct Placed {
    char: u16,
    tx: i32,
    ty: i32,
    clip: Option<u16>,
}

/// An item seen at a frame: its depth, layer and sort key.
#[derive(Debug, Clone, Copy)]
struct Seen {
    depth: u16,
    layer: usize,
    key: i32,
    clip: Option<u16>,
}

#[test]
fn random_timelines_keep_order_identity_masks_and_unique_depths() {
    let mut rng = Rng(0x2545_F491_4F6C_DD1D);
    let layer_of_x = |tx_twips: i32| (tx_twips as f64 / 20.0 / LAYER_X).round() as usize - 1;
    for case_no in 0..300 {
        let case = random_case(&mut rng);
        let out = run(&case.doc);
        let errs: Vec<String> = out
            .diagnostics
            .iter()
            .filter(|d| d.severity == Severity::Error)
            .map(ToString::to_string)
            .collect();
        assert!(errs.is_empty(), "case {case_no}: {errs:?}");
        let bytes = out.swf.as_ref().expect("swf");
        let buf = swf::decompress_swf(&bytes[..]).expect("decompress");
        let parsed = swf::parse_swf(&buf).expect("parse");
        let ctx = || format!("case {case_no}: {:?} mask {:?}", case.layers, case.mask);
        // Shape characters by id: their bounds' left and top (twips).
        let mut shapes: HashMap<u16, (i32, i32)> = HashMap::new();
        let mut dl: BTreeMap<u16, Placed> = BTreeMap::new();
        let mut frame = 0u32;
        let mut prev: Vec<(u16, Origin)> = Vec::new();
        let mut placed_now: Vec<u16> = Vec::new();
        for t in &parsed.tags {
            match t {
                Tag::DefineShape(s) => {
                    shapes.insert(
                        s.id,
                        (s.shape_bounds.x_min.get(), s.shape_bounds.y_min.get()),
                    );
                }
                Tag::RemoveObject(r) => {
                    assert!(
                        dl.remove(&r.depth).is_some(),
                        "frame {frame}: remove of empty depth {}\n{}",
                        r.depth,
                        ctx()
                    );
                }
                Tag::PlaceObject(p) => {
                    assert!(
                        (1..=16383).contains(&p.depth),
                        "frame {frame}: depth {}\n{}",
                        p.depth,
                        ctx()
                    );
                    match p.action {
                        PlaceObjectAction::Place(char) => {
                            let m = p.matrix.unwrap_or_default();
                            let new = Placed {
                                char,
                                tx: m.tx.get(),
                                ty: m.ty.get(),
                                clip: p.clip_depth,
                            };
                            assert!(
                                dl.insert(p.depth, new).is_none(),
                                "frame {frame}: place on occupied depth {}\n{}",
                                p.depth,
                                ctx()
                            );
                            placed_now.push(p.depth);
                        }
                        PlaceObjectAction::Modify | PlaceObjectAction::Replace(_) => {
                            let o = dl.get_mut(&p.depth).unwrap_or_else(|| {
                                panic!("frame {frame}: move of empty depth {}\n{}", p.depth, ctx())
                            });
                            if let PlaceObjectAction::Replace(c) = p.action {
                                o.char = c;
                            }
                            if let Some(m) = p.matrix {
                                o.tx = m.tx.get();
                                o.ty = m.ty.get();
                            }
                        }
                    }
                }
                Tag::ShowFrame => {
                    let seen: Vec<Seen> = dl
                        .iter()
                        .map(|(&depth, o)| match shapes.get(&o.char) {
                            Some(&(x, y)) => Seen {
                                depth,
                                layer: layer_of_x(x),
                                key: y,
                                clip: o.clip,
                            },
                            None => Seen {
                                depth,
                                layer: layer_of_x(o.tx),
                                key: o.ty,
                                clip: o.clip,
                            },
                        })
                        .collect();
                    // Masks clip exactly their group.
                    if let Some((m, masked)) = &case.mask {
                        for mk in seen.iter().filter(|s| s.clip.is_some()) {
                            let c = mk.clip.unwrap_or_default();
                            for s in seen.iter().filter(|s| s.clip.is_none()) {
                                let ok = if masked.contains(&s.layer) {
                                    mk.depth < s.depth && s.depth <= c
                                } else if s.layer < *m {
                                    s.depth > c
                                } else {
                                    s.depth < mk.depth
                                };
                                assert!(
                                    ok,
                                    "frame {frame}: {s:?} against the mask at {} clipping to \
                                     {c}\n{seen:?}\n{}",
                                    mk.depth,
                                    ctx()
                                );
                            }
                        }
                    }
                    // Content in stacking order, as the keyframes say.
                    let content: Vec<&Seen> = seen.iter().filter(|s| s.clip.is_none()).collect();
                    let exp = expected(&case, frame);
                    let got: Vec<(usize, i32)> = content.iter().map(|s| (s.layer, s.key)).collect();
                    let want: Vec<(usize, Option<i32>)> =
                        exp.iter().map(|(l, k, _)| (*l, *k)).collect();
                    let same = got.len() == want.len()
                        && got
                            .iter()
                            .zip(&want)
                            .all(|((gl, gk), (wl, wk))| gl == wl && wk.is_none_or(|k| k == *gk));
                    assert!(same, "frame {frame}: {got:?}\nvs {want:?}\n{}", ctx());
                    // Identity across the keyframes that start here.
                    let now: Vec<(u16, Origin)> = content
                        .iter()
                        .zip(&exp)
                        .map(|(s, (_, _, o))| (s.depth, *o))
                        .collect();
                    for (li, kfs) in case.layers.iter().enumerate() {
                        if case.mask.as_ref().is_some_and(|(m, _)| *m == li) {
                            continue;
                        }
                        let Some(ki) = kfs.iter().position(|k| k.0 == frame) else {
                            continue;
                        };
                        if ki == 0 || kfs[ki - 1].0 + kfs[ki - 1].1 != frame {
                            continue;
                        }
                        let (old, new) = (&kfs[ki - 1].3, &kfs[ki].3);
                        let mut from = 0;
                        let mut matched = vec![false; new.len()];
                        for (i, (k, _)) in old.iter().enumerate() {
                            let Some(kk) = k.key() else { continue };
                            let Some(j) = (from..new.len()).find(|&j| new[j].0.key() == Some(kk))
                            else {
                                continue;
                            };
                            matched[j] = true;
                            from = j + 1;
                            let olds: Vec<u16> = prev
                                .iter()
                                .filter(|(_, o)| *o == (li, ki - 1, i))
                                .map(|(d, _)| *d)
                                .collect();
                            let news: Vec<u16> = now
                                .iter()
                                .filter(|(_, o)| *o == (li, ki, j))
                                .map(|(d, _)| *d)
                                .collect();
                            // Hidden on the previous frame (a tween's other
                            // elements), or a graphic that changed frames.
                            if olds.is_empty() || !matches!(k, Kind::Clip(..) | Kind::Button) {
                                continue;
                            }
                            assert_eq!(
                                olds,
                                news,
                                "frame {frame}: layer {li} {i}->{j} changed depth\n{}",
                                ctx()
                            );
                            for d in &news {
                                assert!(
                                    !placed_now.contains(d),
                                    "frame {frame}: layer {li} {i}->{j} placed again at {d}\n{}",
                                    ctx()
                                );
                            }
                        }
                        for (j, (k, _)) in new.iter().enumerate() {
                            if matched[j] || !matches!(k, Kind::Clip(..) | Kind::Button) {
                                continue;
                            }
                            for (d, o) in &now {
                                if *o == (li, ki, j) {
                                    assert!(
                                        placed_now.contains(d),
                                        "frame {frame}: new layer {li} element {j} at {d} not \
                                         placed\n{}",
                                        ctx()
                                    );
                                }
                            }
                        }
                    }
                    prev = now;
                    placed_now.clear();
                    frame += 1;
                }
                _ => {}
            }
        }
        assert_eq!(frame, case.frames.max(1), "case {case_no}: frame count");
    }
}
