//! Opt-in comparison with Animate's own SWFs: every `.fla` directly inside
//! the folder named by `JAZARI_SAMPLES` (skipped when it is unset) that has
//! a SWF of the same name beside it, published by the authoring tool. The
//! samples may be private, so nothing is named or printed but counts.
//!
//! Per root frame, both SWFs must agree on how many movie clips and buttons
//! are placed as new instances, removed, moved by a tween (a PlaceObject
//! move with a matrix) and present. This checks, on a real Animate file,
//! instance continuity (`[A, B] -> [B]` keeps B), classic tweens toward
//! another symbol (the IDE's per-keyframe `Tween N` graphics), and that
//! new buttons carry their frame as `ratio`, as movie clips do. Root clips
//! and the clips inside sprites must also sit within 1 twip of Animate's.

mod common;

use std::collections::BTreeMap;
use std::path::PathBuf;

use jazari_publish::BuildMode;
use swf::{CharacterId, PlaceObjectAction, Tag};

/// `(sample.fla, animate.swf)` pairs, sorted.
fn samples() -> Vec<(PathBuf, PathBuf)> {
    let Some(root) = std::env::var_os("JAZARI_SAMPLES").map(PathBuf::from) else {
        return Vec::new();
    };
    let mut out: Vec<(PathBuf, PathBuf)> = std::fs::read_dir(root)
        .map(|entries| entries.flatten().map(|e| e.path()).collect::<Vec<_>>())
        .unwrap_or_default()
        .into_iter()
        .filter(|p| p.is_file() && p.extension().is_some_and(|e| e.eq_ignore_ascii_case("fla")))
        .filter_map(|fla| {
            let swf = fla.with_extension("swf");
            swf.is_file().then_some((fla, swf))
        })
        .collect();
    out.sort();
    out
}

/// What the root timeline does with clips and buttons in one frame.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
struct Census {
    /// New placements of a clip or button.
    placed: u32,
    /// New buttons placed after frame 1 that carry their frame as ratio.
    button_ratios: u32,
    /// Clips or buttons removed (or replaced by a new placement).
    removed: u32,
    /// Clips or buttons moved with a new matrix.
    moved: u32,
    /// Clips or buttons on the stage after the frame.
    present: u32,
}

fn census(bytes: &[u8]) -> Vec<Census> {
    common::with_parsed(bytes, |swf| {
        let mut kinds: BTreeMap<CharacterId, bool> = BTreeMap::new(); // true = button
        let mut dl: BTreeMap<u16, CharacterId> = BTreeMap::new();
        let mut frames = Vec::new();
        let mut cur = Census::default();
        let is_instance = |kinds: &BTreeMap<CharacterId, bool>, id: Option<&CharacterId>| {
            id.is_some_and(|id| kinds.contains_key(id))
        };
        for t in &swf.tags {
            match t {
                Tag::DefineSprite(s) => {
                    kinds.insert(s.id, false);
                }
                Tag::DefineButton(b) => {
                    kinds.insert(b.id, true);
                }
                Tag::DefineButton2(b) => {
                    kinds.insert(b.id, true);
                }
                Tag::RemoveObject(r) => {
                    if is_instance(&kinds, dl.get(&r.depth)) {
                        cur.removed += 1;
                    }
                    dl.remove(&r.depth);
                }
                Tag::PlaceObject(p) => match p.action {
                    PlaceObjectAction::Place(id) => {
                        if is_instance(&kinds, dl.get(&p.depth)) {
                            cur.removed += 1;
                        }
                        dl.insert(p.depth, id);
                        if let Some(&button) = kinds.get(&id) {
                            cur.placed += 1;
                            let frame = u16::try_from(frames.len()).unwrap_or(u16::MAX);
                            if button && frame > 0 && p.ratio == Some(frame) {
                                cur.button_ratios += 1;
                            }
                        }
                    }
                    PlaceObjectAction::Replace(id) => {
                        dl.insert(p.depth, id);
                    }
                    PlaceObjectAction::Modify => {
                        if p.matrix.is_some() && is_instance(&kinds, dl.get(&p.depth)) {
                            cur.moved += 1;
                        }
                    }
                },
                Tag::ShowFrame => {
                    cur.present = dl.values().filter(|id| kinds.contains_key(id)).count() as u32;
                    frames.push(cur);
                    cur = Census::default();
                }
                _ => {}
            }
        }
        frames
    })
}

#[test]
fn root_clips_and_buttons_match_animate() {
    let list = samples();
    if list.is_empty() {
        eprintln!("JAZARI_SAMPLES is unset or holds no .fla with its .swf: skipped");
        return;
    }
    for (n, (fla, swf)) in list.iter().enumerate() {
        let (doc, _) = jazari_xfl::open(fla).unwrap_or_else(|_| panic!("sample {n}: open failed"));
        let out = common::publish_doc(&doc, BuildMode::Release);
        let ours = census(&out.swf.unwrap_or_else(|| panic!("sample {n}: no SWF")));
        let theirs = census(&std::fs::read(swf).unwrap_or_else(|_| panic!("sample {n}: read")));
        assert_eq!(ours.len(), theirs.len(), "sample {n}: root frame count");
        let differing: Vec<usize> = ours
            .iter()
            .zip(&theirs)
            .enumerate()
            .filter(|(_, (a, b))| a != b)
            .map(|(f, _)| f + 1)
            .collect();
        let total = |c: &[Census], f: fn(&Census) -> u32| c.iter().map(f).sum::<u32>();
        eprintln!(
            "sample {n}: {} root frames; new clips/buttons {} (Animate {}), buttons with ratio {} \
             ({}), moves {} ({}); frames that differ: {}",
            ours.len(),
            total(&ours, |c| c.placed),
            total(&theirs, |c| c.placed),
            total(&ours, |c| c.button_ratios),
            total(&theirs, |c| c.button_ratios),
            total(&ours, |c| c.moved),
            total(&theirs, |c| c.moved),
            differing.len()
        );
        assert!(
            differing.is_empty(),
            "sample {n}: root frames {differing:?} differ from Animate's SWF"
        );
    }
}

/// One sprite timeline replayed: per frame, the matrices of the movie
/// clips it shows, in depth order. Shapes are left out: Animate and we
/// place the same drawing differently (a matrix or baked edges, a new depth
/// or a replace) for the same pixels.
type Track = Vec<Vec<swf::Matrix>>;

/// Every DefineSprite's track.
fn sprite_tracks(bytes: &[u8]) -> Vec<Track> {
    common::with_parsed(bytes, |swf| {
        let sprites: std::collections::BTreeSet<CharacterId> = swf
            .tags
            .iter()
            .filter_map(|t| match t {
                Tag::DefineSprite(s) => Some(s.id),
                _ => None,
            })
            .collect();
        let mut out = Vec::new();
        for t in &swf.tags {
            let Tag::DefineSprite(s) = t else { continue };
            let mut dl: BTreeMap<u16, (CharacterId, swf::Matrix)> = BTreeMap::new();
            let mut frames = Vec::new();
            for t in &s.tags {
                match t {
                    Tag::RemoveObject(r) => {
                        dl.remove(&r.depth);
                    }
                    Tag::PlaceObject(p) => {
                        match p.action {
                            PlaceObjectAction::Place(id) => {
                                dl.insert(p.depth, (id, swf::Matrix::IDENTITY));
                            }
                            PlaceObjectAction::Replace(id) => {
                                if let Some(e) = dl.get_mut(&p.depth) {
                                    e.0 = id;
                                }
                            }
                            PlaceObjectAction::Modify => {}
                        }
                        if let (Some(m), Some(e)) = (p.matrix, dl.get_mut(&p.depth)) {
                            e.1 = m;
                        }
                    }
                    Tag::ShowFrame => frames.push(
                        dl.values()
                            .filter(|(id, _)| sprites.contains(id))
                            .map(|(_, m)| *m)
                            .collect(),
                    ),
                    _ => {}
                }
            }
            out.push(frames);
        }
        out
    })
}

/// The largest tx/ty difference (twips) between two tracks with the same
/// shape (frames and objects per frame), or `None`.
fn track_error(a: &Track, b: &Track) -> Option<i32> {
    if a.len() != b.len() || a.iter().zip(b).any(|(x, y)| x.len() != y.len()) {
        return None;
    }
    let worst = a
        .iter()
        .zip(b)
        .flat_map(|(x, y)| x.iter().zip(y))
        .map(|(m, n)| {
            (m.tx.get() - n.tx.get())
                .abs()
                .max((m.ty.get() - n.ty.get()).abs())
        })
        .max()
        .unwrap_or(0);
    Some(worst)
}

/// Motion guides on a real Animate file: every sprite of Animate's SWF that
/// has a counterpart of the same shape in ours (frames, movie clips per
/// frame) is paired with the closest one, and every clip on every frame
/// must sit within 1 twip of Animate's. The lesson's guided clips (on
/// self-crossing polyline guides) are among them: before the publisher
/// followed guides they were off by up to 177 px.
#[test]
fn sprite_motion_matches_animate() {
    let list = samples();
    if list.is_empty() {
        eprintln!("JAZARI_SAMPLES is unset or holds no .fla with its .swf: skipped");
        return;
    }
    for (n, (fla, swf)) in list.iter().enumerate() {
        let (doc, _) = jazari_xfl::open(fla).unwrap_or_else(|_| panic!("sample {n}: open failed"));
        let guided = doc
            .scenes
            .iter()
            .chain(doc.library.symbols.values().map(|s| &s.timeline))
            .flat_map(|tl| (0..tl.layers.len()).map(move |i| (tl, i)))
            .filter(|(tl, i)| tl.guide_of(*i).is_some())
            .flat_map(|(tl, i)| &tl.layers[i].frames)
            .filter(|f| matches!(f.tween, jazari_xfl::model::Tween::Motion(_)) && f.duration > 1)
            .count();
        let out = common::publish_doc(&doc, BuildMode::Release);
        let ours = sprite_tracks(&out.swf.unwrap_or_else(|| panic!("sample {n}: no SWF")));
        let theirs = sprite_tracks(&std::fs::read(swf).unwrap_or_else(|_| panic!("sample {n}")));
        let (mut paired, mut moving, mut worst, mut objects) = (0, 0, 0, 0usize);
        for t in &theirs {
            let Some(err) = ours.iter().filter_map(|o| track_error(t, o)).min() else {
                continue;
            };
            paired += 1;
            objects += t.iter().map(Vec::len).sum::<usize>();
            let first = t.first().cloned().unwrap_or_default();
            if t.iter().any(|f| *f != first) {
                moving += 1;
            }
            worst = worst.max(err);
        }
        eprintln!(
            "sample {n}: {guided} guided classic tweens; {} of Animate's {} sprites paired ({moving} \
             with moving clips), {objects} clip-frames, worst tx/ty difference {worst} twips",
            paired,
            theirs.len()
        );
        assert!(paired > 0, "sample {n}: no sprite paired");
        assert!(
            worst <= 1,
            "sample {n}: a clip in a sprite is {worst} twips off Animate's"
        );
    }
}

/// Classic tweens on a real Animate file, at the root: on every frame each
/// of Animate's root movie clips is paired with the nearest of ours (by
/// matrix: depths and ids differ between the two SWFs) and must sit within
/// 1 twip of it. Turning tweens with an off-centre transformation point
/// and a turned, scaled start keyframe were 1-3 twips off before the
/// in-betweens were built with Flash's fixed-point matrix products
/// (`src/tween/matrix.rs`). Every placement must pair: a clip of ours more
/// than 10 px away from Animate's would otherwise go uncounted. The a..d
/// residual (a few 1/65536) is printed; for the lesson these tests were
/// written against (told by its count of root clip placements) it is
/// pinned, so that it changes only on purpose.
#[test]
fn root_clips_sit_where_animate_puts_them() {
    let list = samples();
    if list.is_empty() {
        eprintln!("JAZARI_SAMPLES is unset or holds no .fla with its .swf: skipped");
        return;
    }
    let clips = |bytes: &[u8]| -> Vec<Vec<swf::Matrix>> {
        let (frames, chars) = common::root_states(bytes);
        frames
            .iter()
            .map(|dl| {
                dl.values()
                    .filter(|p| matches!(chars.get(&p.char), Some(common::CharInfo::Sprite)))
                    .map(|p| p.matrix)
                    .collect()
            })
            .collect()
    };
    let diff = |m: &swf::Matrix, n: &swf::Matrix| {
        let lin = [
            m.a.get() - n.a.get(),
            m.b.get() - n.b.get(),
            m.c.get() - n.c.get(),
            m.d.get() - n.d.get(),
        ]
        .iter()
        .map(|v| v.abs())
        .max()
        .unwrap_or(0);
        let tr = (m.tx.get() - n.tx.get())
            .abs()
            .max((m.ty.get() - n.ty.get()).abs());
        (lin, tr)
    };
    for (n, (fla, swf)) in list.iter().enumerate() {
        let (doc, _) = jazari_xfl::open(fla).unwrap_or_else(|_| panic!("sample {n}: open failed"));
        let out = common::publish_doc(&doc, BuildMode::Release);
        let ours = clips(&out.swf.unwrap_or_else(|| panic!("sample {n}: no SWF")));
        let theirs = clips(&std::fs::read(swf).unwrap_or_else(|_| panic!("sample {n}: read")));
        assert_eq!(ours.len(), theirs.len(), "sample {n}: root frame count");
        let (mut paired, mut differing, mut worst_lin, mut worst_tr) = (0, 0, 0, 0);
        for (o, t) in ours.iter().zip(&theirs) {
            // Nearest pairs first; a clip more than 10 px or 1/32 of a unit
            // away from all of ours is not counted (another object).
            let mut cands: Vec<(i32, i32, usize, usize)> = Vec::new();
            for (i, a) in o.iter().enumerate() {
                for (j, b) in t.iter().enumerate() {
                    let (lin, tr) = diff(a, b);
                    if lin <= 2048 && tr <= 200 {
                        cands.push((tr, lin, i, j));
                    }
                }
            }
            cands.sort_unstable();
            let (mut used_o, mut used_t) = (vec![false; o.len()], vec![false; t.len()]);
            for (tr, lin, i, j) in cands {
                if used_o[i] || used_t[j] {
                    continue;
                }
                used_o[i] = true;
                used_t[j] = true;
                paired += 1;
                if tr > 0 || lin > 0 {
                    differing += 1;
                }
                worst_lin = worst_lin.max(lin);
                worst_tr = worst_tr.max(tr);
            }
        }
        let placed: usize = theirs.iter().map(Vec::len).sum();
        let ours_placed: usize = ours.iter().map(Vec::len).sum();
        eprintln!(
            "sample {n}: {paired} of {placed} root clip placements paired ({ours_placed} of \
             ours), {differing} differ; worst a..d {worst_lin}/65536, worst tx/ty {worst_tr} \
             twips"
        );
        assert!(paired > 0, "sample {n}: no root clip paired");
        assert_eq!(
            (paired, ours_placed),
            (placed, placed),
            "sample {n}: root clip placements paired, and ours, against Animate's"
        );
        assert!(
            worst_tr <= 1,
            "sample {n}: a root clip is {worst_tr} twips off Animate's"
        );
        if placed == 2446 {
            // 19 placements differed at 0c91446 (worst 4/65536), 21 with
            // the length table's near-entry window of 128 (5/65536), 16
            // with the window of 8. Animate takes lengths as `|v|` where
            // Flash 8 uses its table, so Flash 8 parity, the target, need
            // not lower this count.
            assert_eq!(
                (differing, worst_lin),
                (16, 5),
                "sample {n}: root clip placements differing from Animate's, worst a..d (pinned)"
            );
        }
    }
}
