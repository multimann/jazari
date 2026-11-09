//! Opt-in check of click injection on Animate's own SWFs: for every `.fla`
//! archive directly inside the folder named by `JAZARI_SAMPLES` (skipped
//! when it is unset) that is an ActionScript 3 document and has a `.swf` of
//! the same name next to it (Animate's published movie, the behaviour
//! oracle), the SWF is played headless in Ruffle's AVM2 until its root
//! timeline stops; every button placed on the root frame where it stopped
//! is then clicked, in a run of its own, at the centre of its hit area
//! (taken from the document: the instance matrix and the button's shapes).
//! The test fails when the movie never stops, no button is found there, or
//! a click leaves the root frame unchanged.
//!
//! The samples may be private, so nothing names them: samples and buttons
//! are numbered, and only counts and frame numbers are printed.

use std::path::PathBuf;

use jazari_preview::{Click, RunInput, StepKind, run_headless_with};
use jazari_xfl::Document;
use jazari_xfl::model::{Element, LayerKind, Matrix, PathCmd, Pt, SymbolKind, Timeline};

/// Frames a movie must keep the same root frame to count as stopped.
const STOPPED_FOR: usize = 5;

/// Frames run after a click before the result is read.
const AFTER_CLICK: u32 = 10;

/// `(document, oracle SWF)` pairs in the samples folder.
fn samples() -> Vec<(PathBuf, PathBuf)> {
    let Some(root) = std::env::var_os("JAZARI_SAMPLES").map(PathBuf::from) else {
        return Vec::new();
    };
    let mut out: Vec<PathBuf> = std::fs::read_dir(root)
        .map(|entries| entries.flatten().map(|e| e.path()).collect())
        .unwrap_or_default();
    out.retain(|p| p.is_file() && p.extension().is_some_and(|e| e.eq_ignore_ascii_case("fla")));
    out.sort();
    out.into_iter()
        .map(|fla| {
            let swf = fla.with_extension("swf");
            (fla, swf)
        })
        .filter(|(_, swf)| swf.is_file())
        .collect()
}

/// Bounds (min x, min y, max x, max y) in symbol pixels of the shapes of
/// `elements`, groups included.
fn shape_bounds(elements: &[Element], bounds: &mut Option<(f64, f64, f64, f64)>) {
    for element in elements {
        match element {
            Element::Shape(shape) => {
                for edge in &shape.edges {
                    for cmd in &edge.path {
                        let points = match cmd {
                            PathCmd::MoveTo(p) | PathCmd::LineTo(p) => vec![*p],
                            PathCmd::QuadTo(c, p) => vec![*c, *p],
                        };
                        for p in points {
                            let p = shape
                                .matrix
                                .transform_point(Pt::new(p.x / 20.0, p.y / 20.0));
                            let b = bounds.get_or_insert((p.x, p.y, p.x, p.y));
                            *b = (b.0.min(p.x), b.1.min(p.y), b.2.max(p.x), b.3.max(p.y));
                        }
                    }
                }
            }
            Element::Group(group) => shape_bounds(&group.members, bounds),
            _ => {}
        }
    }
}

/// Where to click a button instance: the centre of the shapes of its Hit
/// frame (frame 4, or its Up frame when it has none), through the instance
/// matrix; the registration point when it has no shapes.
fn click_point(doc: &Document, library_item: &str, matrix: &Matrix) -> Pt {
    let mut bounds = None;
    if let Some(symbol) = doc.library.symbols.get(library_item) {
        let frame_at = |index: u32| -> Vec<Element> {
            symbol
                .timeline
                .layers
                .iter()
                .filter(|l| !matches!(l.kind, LayerKind::Guide | LayerKind::Folder))
                .flat_map(|l| l.frames.iter())
                .filter(|f| f.index <= index && index < f.index + f.duration)
                .flat_map(|f| f.elements.iter().cloned())
                .collect()
        };
        shape_bounds(&frame_at(3), &mut bounds);
        if bounds.is_none() {
            shape_bounds(&frame_at(0), &mut bounds);
        }
    }
    let centre = bounds.map_or(Pt::new(0.0, 0.0), |(x0, y0, x1, y1)| {
        Pt::new((x0 + x1) / 2.0, (y0 + y1) / 2.0)
    });
    matrix.transform_point(centre)
}

/// The button instances on the 0-based `frame` of `scene` (guide and folder
/// layers left out): library item and matrix.
fn buttons(scene: &Timeline, frame: u32) -> Vec<(String, Matrix)> {
    scene
        .layers
        .iter()
        .filter(|l| !matches!(l.kind, LayerKind::Guide | LayerKind::Folder))
        .flat_map(|l| l.frames.iter())
        .filter(|f| f.index <= frame && frame < f.index + f.duration)
        .flat_map(|f| f.elements.iter())
        .filter_map(|e| match e {
            Element::Instance(i) if i.kind == SymbolKind::Button => {
                Some((i.library_item.clone(), i.matrix))
            }
            _ => None,
        })
        .collect()
}

#[test]
fn clicks_navigate_animate_published_movies() {
    let samples = samples();
    if samples.is_empty() {
        eprintln!("skipping: JAZARI_SAMPLES is unset or holds no .fla with a .swf beside it");
        return;
    }
    let mut checked = 0;
    for (number, (fla, swf_path)) in samples.iter().enumerate() {
        let number = number + 1;
        // The error names the file; only the sample's number is printed.
        let Ok((doc, _)) = jazari_xfl::open(fla) else {
            panic!("sample {number}: does not open");
        };
        if doc.publish.actionscript_version < 3 {
            println!("sample {number}: not ActionScript 3, skipped");
            continue;
        }
        let swf = std::fs::read(swf_path).expect("the oracle SWF reads");
        let total: u32 = doc.scenes.iter().map(Timeline::frame_count).sum();
        let ticks = total + 2 * STOPPED_FOR as u32;
        let free = run_headless_with(&swf, ticks, &RunInput::default()).expect("plays");
        let roots: Vec<Option<u32>> = free
            .steps
            .iter()
            .filter(|s| s.kind == StepKind::Frame)
            .map(|s| s.root_frame)
            .collect();
        // The first tick from which the root frame stays put.
        let stop = (0..roots.len().saturating_sub(STOPPED_FOR)).find(|&t| {
            roots[t].is_some() && roots[t..=t + STOPPED_FOR].iter().all(|r| *r == roots[t])
        });
        let Some(stop_tick) = stop else {
            panic!("sample {number}: the root timeline never stops in {ticks} frames");
        };
        let stop_frame = roots[stop_tick].expect("a root frame");
        let table = doc.scene_table();
        let (scene, first) = table
            .iter()
            .enumerate()
            .rev()
            .find(|(_, (_, first))| *first < stop_frame)
            .map(|(i, (_, first))| (i, *first))
            .expect("a scene holds the frame");
        let local = stop_frame - 1 - first;
        let found = buttons(&doc.scenes[scene], local);
        println!(
            "sample {number}: stops at root frame {stop_frame} (scene {}, frame {}); {} button(s) there",
            scene + 1,
            local + 1,
            found.len()
        );
        assert!(
            !found.is_empty(),
            "sample {number}: no button on the stop frame"
        );
        let click_tick = u32::try_from(stop_tick).expect("few ticks") + 1 + STOPPED_FOR as u32;
        for (index, (item, matrix)) in found.iter().enumerate() {
            let at = click_point(&doc, item, matrix);
            let input = RunInput {
                clicks: vec![Click {
                    frame: click_tick,
                    x: at.x,
                    y: at.y,
                }],
            };
            let run = run_headless_with(&swf, click_tick + AFTER_CLICK, &input).expect("plays");
            let clicked = run
                .steps
                .iter()
                .find(|s| matches!(s.kind, StepKind::Click(_)))
                .expect("the click step");
            let after = clicked.root_frame.expect("a root frame");
            let later = run.steps.last().and_then(|s| s.root_frame);
            let scene_start = table.iter().position(|(_, first)| first + 1 == after);
            println!(
                "  button {}: root frame {stop_frame} -> {after}{} -> {} after {AFTER_CLICK} more frames",
                index + 1,
                scene_start.map_or_else(String::new, |s| format!(
                    " (first frame of scene {})",
                    s + 1
                )),
                later.map_or_else(|| "none".to_owned(), |f| f.to_string()),
            );
            assert_ne!(
                after,
                stop_frame,
                "sample {number}: button {} did not navigate",
                index + 1
            );
        }
        checked += 1;
    }
    println!("{checked} sample(s) checked");
}
