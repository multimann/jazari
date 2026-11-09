//! Opt-in, end to end: every ActionScript 3 sample in the folder named by
//! `JAZARI_SAMPLES` that has the author's own published SWF beside it (a
//! `.fla` directly inside the folder and a `.swf` of the same name, the
//! behaviour oracle) is translated, published to SWF 8 as `jazari-cli
//! publish` does, and played in Ruffle beside the oracle: our SWF in the
//! AVM1, the oracle in the AVM2. Skips when the variable is unset.
//!
//! 1. Without clicks both movies must give the same root frame after every
//!    frame, and stop where the oracle stops instead of playing on (the
//!    complaint that started the translator: played as AS2, an AS3 lesson
//!    ran like a continuous movie).
//! 2. The navigation is explored breadth first from that stop: every
//!    button, and every named movie clip with a button or listener target
//!    inside, placed on the root frame where the movie stopped, is clicked
//!    in a run of its own at the centre of its hit shapes (from the
//!    document's instance matrices), after the click path that first led to
//!    that frame. Both movies get the same clicks after the same frames;
//!    the root frame after every frame and every click must be the same. A
//!    new stop frame is explored in turn, up to [`MAX_STOPS`] stop frames.
//!
//! The samples may be private: only counts, frame numbers and diagnostic
//! codes are printed, never names, code, strings or coordinates. Set
//! `JAZARI_SAMPLES_OUT` to a git-ignored folder (under `target/private/`)
//! to get each run's root frames and the click paths there.

use std::collections::{BTreeMap, BTreeSet, VecDeque};
use std::path::{Path, PathBuf};

use jazari_preview::{Click, RunInput, StepKind, run_headless_with};
use jazari_publish::{BuildMode, PublishOptions, Severity};
use jazari_xfl::Document;
use jazari_xfl::model::{Element, LayerKind, Matrix, PathCmd, Pt, SymbolKind, Timeline};

/// Frames the root must stay on one frame to count as stopped.
const STOPPED_FOR: u32 = 5;

/// Frames a run may play after its last click before the movie must have
/// stopped (a scene of the private lesson is 50 frames long).
const SETTLE: u32 = 120;

/// Stop frames explored at most per sample.
const MAX_STOPS: usize = 40;

/// `(document, oracle SWF)` pairs in the samples folder, sorted.
fn samples(root: &Path) -> Vec<(PathBuf, PathBuf)> {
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

/// Publishes `doc` as `jazari-cli publish` does: lowered, with the runtime
/// class as a virtual class. Returns the SWF and the publish diagnostics,
/// remapped to the AS3 scripts.
fn publish_lowered(doc: &Document, lowered: &jazari_as3::Lowered) -> (Vec<u8>, Vec<String>) {
    let base = doc.source.base_dir.clone();
    let mut options = jazari_as2::CompilerOptions {
        class_paths: std::iter::once(base.clone())
            .chain(doc.publish.package_paths.iter().map(|p| base.join(p)))
            .collect(),
        include_base: Some(base),
        ..Default::default()
    };
    let shadowed = jazari_as3::add_runtime(&mut options);
    assert!(
        shadowed.is_empty(),
        "a class file shadows the runtime class"
    );
    let fonts = jazari_text::FontLibrary::embedded_only();
    let out = jazari_publish::publish(
        &lowered.doc,
        &PublishOptions {
            mode: BuildMode::Release,
            compress: true,
        },
        &fonts,
        &jazari_as2::Compiler::new(options),
    );
    let diagnostics = lowered
        .remap(out.diagnostics)
        .into_iter()
        .filter(|d| d.severity == Severity::Error)
        .map(|d| d.message)
        .collect();
    (
        out.swf.expect("the lowered document publishes"),
        diagnostics,
    )
}

/// The same document published as plain ActionScript 2 (what Al-Jazari did
/// before the translator).
fn publish_untranslated(doc: &Document) -> Vec<u8> {
    let mut doc = doc.clone();
    doc.publish.actionscript_version = 2;
    let fonts = jazari_text::FontLibrary::embedded_only();
    jazari_publish::publish(
        &doc,
        &PublishOptions {
            mode: BuildMode::Release,
            compress: true,
        },
        &fonts,
        &jazari_as2::Compiler::new(Default::default()),
    )
    .swf
    .expect("the untranslated document publishes")
}

/// One run: the root frame after every frame and after every click, as
/// `tick N: F` and `click after tick N: F` lines, plus the root frame after
/// each frame alone.
struct Run {
    lines: Vec<String>,
    frames: Vec<Option<u32>>,
}

fn play(swf: &[u8], clicks: &[Click], ticks: u32) -> Run {
    let out = run_headless_with(
        swf,
        ticks,
        &RunInput {
            clicks: clicks.to_vec(),
        },
    )
    .expect("the movie plays");
    assert!(!out.halted, "the AVM halted");
    let show = |f: Option<u32>| f.map_or_else(|| "none".to_owned(), |f| f.to_string());
    let lines = out
        .steps
        .iter()
        .map(|s| match s.kind {
            StepKind::Frame => format!("tick {}: {}", s.tick, show(s.root_frame)),
            StepKind::Click(_) => format!("click after tick {}: {}", s.tick, show(s.root_frame)),
        })
        .collect();
    let frames = out
        .steps
        .iter()
        .filter(|s| s.kind == StepKind::Frame)
        .map(|s| s.root_frame)
        .collect();
    Run { lines, frames }
}

/// The first tick (1-based) from which the root frame stays the same for
/// [`STOPPED_FOR`] frames, at or after tick `from`, with that frame.
fn stop_after(frames: &[Option<u32>], from: u32) -> Option<(u32, u32)> {
    let n = STOPPED_FOR as usize;
    let start = from.saturating_sub(1) as usize;
    (start..frames.len().saturating_sub(n)).find_map(|t| {
        let f = frames[t]?;
        frames[t..=t + n]
            .iter()
            .all(|x| *x == Some(f))
            .then_some((t as u32 + 1, f))
    })
}

/// Bounds (min x, min y, max x, max y), in the coordinates of `matrix`'s
/// parent, of the shapes of `elements` and of the symbols they place
/// (frame 1 of a movie clip, the Hit frame of a button), to `depth` levels.
fn bounds(
    doc: &Document,
    elements: &[Element],
    matrix: &Matrix,
    depth: u32,
    out: &mut Option<(f64, f64, f64, f64)>,
) {
    fn add(out: &mut Option<(f64, f64, f64, f64)>, p: Pt) {
        let b = out.get_or_insert((p.x, p.y, p.x, p.y));
        *b = (b.0.min(p.x), b.1.min(p.y), b.2.max(p.x), b.3.max(p.y));
    }
    for element in elements {
        match element {
            Element::Shape(shape) => {
                let m = matrix.multiply(&shape.matrix);
                for edge in &shape.edges {
                    for cmd in &edge.path {
                        let points = match cmd {
                            PathCmd::MoveTo(p) | PathCmd::LineTo(p) => vec![*p],
                            PathCmd::QuadTo(c, p) => vec![*c, *p],
                        };
                        for p in points {
                            add(out, m.transform_point(Pt::new(p.x / 20.0, p.y / 20.0)));
                        }
                    }
                }
            }
            Element::Group(group) => bounds(doc, &group.members, matrix, depth, out),
            Element::Instance(inst) if depth > 0 => {
                let m = matrix.multiply(&inst.matrix);
                bounds(
                    doc,
                    &symbol_frame(doc, &inst.library_item),
                    &m,
                    depth - 1,
                    out,
                );
            }
            _ => {}
        }
    }
}

/// The elements a symbol shows for hit testing: a button's Hit frame (its
/// Up frame when the Hit frame is empty), a movie clip's frame 1.
fn symbol_frame(doc: &Document, item: &str) -> Vec<Element> {
    let Some(symbol) = doc.library.symbols.get(item) else {
        return Vec::new();
    };
    let at = |index: u32| -> Vec<Element> { elements_at(&symbol.timeline, index) };
    if symbol.kind == SymbolKind::Button {
        let hit = at(3);
        if !hit.is_empty() {
            return hit;
        }
    }
    at(0)
}

/// The elements on the 0-based `frame` of `tl` (guide and folder layers
/// left out), back to front.
fn elements_at(tl: &Timeline, frame: u32) -> Vec<Element> {
    tl.layers
        .iter()
        .rev()
        .filter(|l| !matches!(l.kind, LayerKind::Guide | LayerKind::Folder))
        .flat_map(|l| l.frames.iter())
        .filter(|f| f.index <= frame && frame < f.index + f.duration)
        .flat_map(|f| f.elements.iter().cloned())
        .collect()
}

/// Where to click on the 1-based root frame `root_frame`: the centre of
/// each button instance placed there, and of each button inside a named
/// movie clip placed there (frame 1 of the clip), in stage pixels.
fn targets(doc: &Document, root_frame: u32) -> Vec<Pt> {
    let table = doc.scene_table();
    let Some(scene) = table.iter().rposition(|(_, first)| *first < root_frame) else {
        return Vec::new();
    };
    let local = root_frame - 1 - table[scene].1;
    let centre = |elements: &[Element], m: &Matrix| -> Option<Pt> {
        let mut b = None;
        bounds(doc, elements, m, 2, &mut b);
        b.map(|(x0, y0, x1, y1)| Pt::new((x0 + x1) / 2.0, (y0 + y1) / 2.0))
    };
    let mut out = Vec::new();
    for element in elements_at(&doc.scenes[scene], local) {
        let Element::Instance(inst) = element else {
            continue;
        };
        match inst.kind {
            SymbolKind::Button => {
                out.extend(centre(&symbol_frame(doc, &inst.library_item), &inst.matrix));
            }
            SymbolKind::MovieClip if inst.name.as_deref().is_some_and(|n| !n.is_empty()) => {
                for inner in symbol_frame(doc, &inst.library_item) {
                    if let Element::Instance(child) = inner
                        && child.kind == SymbolKind::Button
                    {
                        let m = inst.matrix.multiply(&child.matrix);
                        out.extend(centre(&symbol_frame(doc, &child.library_item), &m));
                    }
                }
            }
            _ => {}
        }
    }
    out.retain(|p| p.x.is_finite() && p.y.is_finite());
    out
}

/// A click path waiting to be explored: its clicks, and the stop it led to.
struct Pending {
    clicks: Vec<Click>,
    stop_tick: u32,
    stop_frame: u32,
}

#[test]
fn translated_lessons_navigate_like_the_originals() {
    let Some(root) = std::env::var_os("JAZARI_SAMPLES").map(PathBuf::from) else {
        println!("JAZARI_SAMPLES is not set; skipped");
        return;
    };
    let out_dir = std::env::var_os("JAZARI_SAMPLES_OUT").map(PathBuf::from);
    let mut checked = 0;
    let mut failures = Vec::new();
    for (number, (fla, oracle_path)) in samples(&root).iter().enumerate() {
        let number = number + 1;
        let Ok((doc, _)) = jazari_xfl::open(fla) else {
            println!("sample {number}: does not open; skipped");
            continue;
        };
        if doc.publish.actionscript_version < 3 {
            println!("sample {number}: not ActionScript 3; skipped");
            continue;
        }
        let lowered = jazari_as3::lower_document(&doc);
        let s = lowered.summary;
        let mut codes: BTreeMap<String, usize> = BTreeMap::new();
        for t in &lowered.translations {
            for d in &t.diagnostics {
                *codes
                    .entry(format!("{} {}", d.severity, d.code))
                    .or_default() += 1;
            }
        }
        println!(
            "sample {number}: {} frame scripts, {} published, {} errors, {} warnings; codes {codes:?}",
            s.scripts, s.published, s.errors, s.warnings
        );
        if s.errors > 0 {
            failures.push(format!("sample {number}: {} translation errors", s.errors));
        }
        let (ours, errors) = publish_lowered(&doc, &lowered);
        if !errors.is_empty() {
            failures.push(format!("sample {number}: {} publish errors", errors.len()));
        }
        let oracle = std::fs::read(oracle_path).expect("the oracle SWF reads");
        let total: u32 = doc.scenes.iter().map(Timeline::frame_count).sum();
        println!(
            "sample {number}: ours {} bytes; {} root frames in {} scenes",
            ours.len(),
            total,
            doc.scenes.len()
        );
        let dir = out_dir.as_ref().map(|d| {
            let dir = d.join(format!("sample{number}"));
            std::fs::create_dir_all(&dir).expect("output folder");
            std::fs::write(dir.join("ours.swf"), &ours).expect("write SWF");
            dir
        });
        let mut paths_file = String::new();

        // 1. No clicks: the same frames, and a stop.
        let ticks = total + SETTLE;
        let free_ours = play(&ours, &[], ticks);
        let free_oracle = play(&oracle, &[], ticks);
        let untranslated = play(&publish_untranslated(&doc), &[], ticks);
        let stop = stop_after(&free_oracle.frames, 1);
        let our_stop = stop_after(&free_ours.frames, 1);
        let max_frame = |r: &Run| r.frames.iter().flatten().max().copied().unwrap_or(0);
        println!(
            "sample {number}: no clicks, {ticks} frames: the original stops at {:?} (tick, root \
             frame), ours at {our_stop:?}, highest root frame {} and {}; untranslated AS2 stops \
             at {:?}, highest root frame {}",
            stop,
            max_frame(&free_oracle),
            max_frame(&free_ours),
            stop_after(&untranslated.frames, 1),
            max_frame(&untranslated)
        );
        if free_ours.lines != free_oracle.lines {
            failures.push(format!(
                "sample {number}: without clicks the root frames differ"
            ));
        }
        let Some((stop_tick, stop_frame)) = stop else {
            failures.push(format!("sample {number}: the original never stops"));
            continue;
        };
        if our_stop != Some((stop_tick, stop_frame)) {
            failures.push(format!(
                "sample {number}: ours does not stop where the original does"
            ));
        }
        if let Some(dir) = &dir {
            std::fs::write(dir.join("free-ours.txt"), free_ours.lines.join("\n"))
                .expect("write run");
            std::fs::write(dir.join("free-original.txt"), free_oracle.lines.join("\n"))
                .expect("write run");
        }

        // 2. Breadth first over the stop frames.
        let mut queue = VecDeque::from([Pending {
            clicks: Vec::new(),
            stop_tick,
            stop_frame,
        }]);
        let mut seen: BTreeSet<u32> = BTreeSet::from([stop_frame]);
        let (mut runs, mut compared, mut differing, mut no_stop) = (0, 0, 0, 0);
        let mut stops_reached = 0;
        let mut edges: BTreeSet<(u32, u32)> = BTreeSet::new();
        while let Some(p) = queue.pop_front() {
            stops_reached += 1;
            if stops_reached > MAX_STOPS {
                break;
            }
            let after = p.stop_tick + STOPPED_FOR;
            for at in targets(&doc, p.stop_frame) {
                let mut clicks = p.clicks.clone();
                clicks.push(Click {
                    frame: after,
                    x: at.x,
                    y: at.y,
                });
                let ticks = after + SETTLE;
                let a = play(&ours, &clicks, ticks);
                let b = play(&oracle, &clicks, ticks);
                runs += 1;
                compared += a.lines.len();
                paths_file.push_str(&format!(
                    "{ticks} {}\n",
                    clicks
                        .iter()
                        .map(|c| format!("{}:{},{}", c.frame, c.x, c.y))
                        .collect::<Vec<_>>()
                        .join(" ")
                ));
                if let Some(dir) = &dir {
                    let name = format!("run{runs:03}");
                    std::fs::write(dir.join(format!("{name}-ours.txt")), a.lines.join("\n"))
                        .expect("write run");
                    std::fs::write(dir.join(format!("{name}-original.txt")), b.lines.join("\n"))
                        .expect("write run");
                }
                if a.lines != b.lines {
                    differing += 1;
                    let first = a
                        .lines
                        .iter()
                        .zip(&b.lines)
                        .position(|(x, y)| x != y)
                        .unwrap_or(0);
                    println!(
                        "sample {number}: run {runs} (from root frame {}) differs from line {}",
                        p.stop_frame,
                        first + 1
                    );
                    continue;
                }
                match stop_after(&b.frames, after + 1) {
                    Some((tick, frame)) => {
                        edges.insert((p.stop_frame, frame));
                        if seen.insert(frame) {
                            queue.push_back(Pending {
                                clicks,
                                stop_tick: tick,
                                stop_frame: frame,
                            });
                        }
                    }
                    None => no_stop += 1,
                }
            }
        }
        println!(
            "sample {number}: {} stop frames found ({:?}), {runs} click runs, {compared} root \
             frames compared, {differing} runs differ, {no_stop} runs end without a stop",
            seen.len(),
            seen
        );
        println!("sample {number}: navigation edges (stop frame -> stop frame): {edges:?}");
        if differing > 0 {
            failures.push(format!("sample {number}: {differing} click runs differ"));
        }
        if runs == 0 {
            failures.push(format!("sample {number}: nothing to click"));
        }
        // A click must have moved the playhead to another stop at least
        // once, or the comparison checked no navigation at all.
        if seen.len() < 2 {
            failures.push(format!(
                "sample {number}: no click reached another stop frame"
            ));
        }
        if let Some(dir) = &dir {
            std::fs::write(dir.join("paths.txt"), paths_file).expect("write paths");
        }
        checked += 1;
    }
    println!("{checked} sample(s) checked");
    assert!(failures.is_empty(), "{failures:#?}");
}
