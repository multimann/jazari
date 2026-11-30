//! Opt-in check of the shape tweens in external samples: every `.fla`
//! archive directly inside the folder named by `JAZARI_SAMPLES` (skipped
//! when it is unset). The samples may be private, so nothing names them:
//! archives and timelines are numbered, and the renders go to
//! `JAZARI_SAMPLE_OUT` (default `target/private/shape`, outside version
//! control).
//!
//! Each timeline that holds a shape tween is shown alone (a scene as it
//! is, a symbol as one instance at the stage centre) and published twice:
//! as it is, and with its shape tweens removed (keyframes only, as
//! milestone 1 published them). The frames of every tween span are
//! rendered on the software adapter and written side by side, before |
//! after, for review by eye. The test fails when a shape tween is not
//! published from its stored correspondence, or when an in-between frame
//! looks the same as with keyframes only.

use std::path::{Path, PathBuf};

use jazari_cli::commands::software_renderer;
use jazari_cli::{imagediff, publishing};
use jazari_publish::BuildMode;
use jazari_xfl::Document;
use jazari_xfl::model::{
    Element, Frame, Layer, Matrix, SymbolInstance, SymbolKind, Timeline, Tween,
};

fn sample_archives() -> Vec<PathBuf> {
    let Some(root) = std::env::var_os("JAZARI_SAMPLES").map(PathBuf::from) else {
        return Vec::new();
    };
    let mut out: Vec<PathBuf> = std::fs::read_dir(root)
        .map(|entries| entries.flatten().map(|e| e.path()).collect())
        .unwrap_or_default();
    out.retain(|p| p.is_file() && p.extension().is_some_and(|e| e.eq_ignore_ascii_case("fla")));
    out.sort();
    out
}

fn output_dir() -> PathBuf {
    std::env::var_os("JAZARI_SAMPLE_OUT")
        .map(PathBuf::from)
        .unwrap_or_else(|| Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target/private/shape"))
}

/// The 0-based start and length of every shape tween span of a timeline.
fn spans(tl: &Timeline) -> Vec<(u32, u32)> {
    tl.layers
        .iter()
        .flat_map(|l| l.frames.iter())
        .filter(|f| matches!(f.tween, Tween::Shape(_)))
        .map(|f| (f.index, f.duration))
        .collect()
}

/// A one-scene document showing `tl`: a scene as it is, or symbol `name`
/// as one instance at the stage centre.
fn showing(doc: &Document, tl: &Timeline, symbol: Option<(&str, SymbolKind)>) -> Document {
    let scene = match symbol {
        None => tl.clone(),
        Some((name, kind)) => Timeline {
            name: "Scene 1".into(),
            layers: vec![Layer {
                name: "view".into(),
                frames: vec![Frame {
                    index: 0,
                    duration: tl.frame_count().max(1),
                    elements: vec![Element::Instance(SymbolInstance {
                        library_item: name.to_owned(),
                        kind,
                        matrix: Matrix::translate(doc.width / 2.0, doc.height / 2.0),
                        ..SymbolInstance::default()
                    })],
                    ..Frame::default()
                }],
                ..Layer::default()
            }],
        },
    };
    Document {
        scenes: vec![scene],
        ..doc.clone()
    }
}

/// `doc` with every shape tween removed.
fn keyframes_only(doc: &Document) -> Document {
    let mut doc = doc.clone();
    let strip = |tl: &mut Timeline| {
        for f in tl.layers.iter_mut().flat_map(|l| l.frames.iter_mut()) {
            if matches!(f.tween, Tween::Shape(_)) {
                f.tween = Tween::None;
            }
        }
    };
    doc.scenes.iter_mut().for_each(strip);
    for sym in std::sync::Arc::make_mut(&mut doc.library)
        .symbols
        .values_mut()
    {
        strip(&mut sym.timeline);
    }
    doc
}

#[test]
fn sample_shape_tweens_publish_as_stored() {
    let archives = sample_archives();
    if archives.is_empty() {
        return;
    }
    let renderer = software_renderer().expect("a software renderer");
    let out_dir = output_dir();
    std::fs::create_dir_all(&out_dir).expect("output folder");
    let mut failures = Vec::new();
    for (n, archive) in archives.iter().enumerate() {
        let Ok((doc, _)) = publishing::open(archive) else {
            continue;
        };
        let mut views: Vec<(Timeline, Option<(String, SymbolKind)>)> =
            doc.scenes.iter().map(|s| (s.clone(), None)).collect();
        views.extend(
            doc.library
                .symbols
                .values()
                .map(|s| (s.timeline.clone(), Some((s.name.clone(), s.kind)))),
        );
        for (t, (tl, symbol)) in views.iter().enumerate() {
            let tweens = spans(tl);
            if tweens.is_empty() {
                continue;
            }
            let view = showing(&doc, tl, symbol.as_ref().map(|(s, k)| (s.as_str(), *k)));
            let mut fonts = publishing::system_fonts();
            let after = publishing::publish_doc(&view, &mut fonts, BuildMode::Release, true);
            let before = publishing::publish_doc(
                &keyframes_only(&view),
                &mut fonts,
                BuildMode::Release,
                true,
            );
            for d in &after.diagnostics {
                if d.message.contains("shape tween") {
                    failures.push(format!("archive {n} timeline {t}: {}", d.message));
                }
            }
            let (Some(after), Some(before)) = (after.swf, before.swf) else {
                failures.push(format!("archive {n} timeline {t}: no SWF"));
                continue;
            };
            let mut frames: Vec<u32> = Vec::new();
            for &(start, len) in &tweens {
                frames.extend([start + 1, start + 1 + len / 2, start + len, start + len + 1]);
            }
            frames.sort_unstable();
            frames.dedup();
            frames.truncate(40);
            let shown_after = renderer
                .render(&after, &frames, 1.0)
                .expect("render")
                .images;
            let shown_before = renderer
                .render(&before, &frames, 1.0)
                .expect("render")
                .images;
            for ((f, a), b) in frames.iter().zip(&shown_after).zip(&shown_before) {
                let path = out_dir.join(format!("archive{n}-timeline{t}-frame{f:03}.png"));
                let composite = imagediff::side_by_side(&[b, a]);
                composite.save(&path).expect("write a render");
                let middle = tweens
                    .iter()
                    .any(|&(start, len)| len >= 2 && *f == start + 1 + len / 2);
                let (diff, _) = imagediff::compare(a, b, 16);
                if middle && diff.differing == 0 {
                    failures.push(format!(
                        "archive {n} timeline {t} frame {f}: the in-between frame equals the keyframe"
                    ));
                }
            }
            println!(
                "archive {n} timeline {t}: {} shape tween(s), frames {frames:?} in {}",
                tweens.len(),
                out_dir.display()
            );
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}
