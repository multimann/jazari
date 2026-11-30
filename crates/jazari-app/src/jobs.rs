//! Work that can take long runs on background threads: reading a document
//! (with its fonts and the stage build) and publishing. Results come back
//! through a channel and are applied on the UI thread, which owns the
//! players.
//!
//! The publisher and the reader are called inside `catch_unwind`: while
//! `jazari-publish` is unfinished it may stop with `todo!()`, and a bug on
//! hostile input must not take the editor down.
//!
//! An ActionScript 3 document is lowered once, when it is opened: its frame
//! scripts are translated to AS2 (`jazari-as3`), and every build publishes
//! the lowered copy with the runtime class `jazari.as3.Runtime` on the
//! compiler. Compile errors of a build are mapped back to the AS3 scripts.

use std::any::Any;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::mpsc::{self, Receiver, Sender};
use std::time::{Duration, Instant};

use eframe::egui;
use jazari_as2::{Compiler, CompilerOptions, Diagnostic, Origin, Severity};
use jazari_as3::{Lowered, Summary};
use jazari_publish::{BuildMode, PublishOptions, PublishOutput};
use jazari_text::FontLibrary;
use jazari_xfl::ImportReport;
use jazari_xfl::model::Document;

/// How a publish ended.
#[derive(Debug)]
pub enum PublishOutcome {
    /// The publisher returned (with or without a SWF).
    Finished(PublishOutput),
    /// The publisher panicked; the message.
    Panicked(String),
}

impl PublishOutcome {
    /// The SWF, if one was produced.
    pub fn swf(&self) -> Option<&[u8]> {
        match self {
            PublishOutcome::Finished(out) => out.swf.as_deref(),
            PublishOutcome::Panicked(_) => None,
        }
    }

    /// Why there is no SWF, for the stage and Test Movie panels.
    pub fn failure(&self) -> Option<String> {
        match self {
            PublishOutcome::Finished(out) if out.swf.is_some() => None,
            PublishOutcome::Finished(out) => {
                Some(tr!("publish.no_swf", count = out.diagnostics.len()))
            }
            PublishOutcome::Panicked(message) => Some(tr!("publish.panicked", message = message)),
        }
    }
}

/// A document read in the background.
pub struct OpenedDoc {
    /// The model.
    pub doc: Arc<Document>,
    /// The reader's warnings.
    pub report: ImportReport,
    /// Fonts for publishing.
    pub fonts: Arc<FontLibrary>,
    /// The compiler.
    pub compiler: Arc<Compiler>,
    /// The lowered copy of an ActionScript 3 document.
    pub as3: Option<Arc<Lowered>>,
    /// The stage build.
    pub stage: PublishOutcome,
}

/// What a publish is for.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Purpose {
    /// Rebuild the stage view.
    Stage,
    /// Test Movie.
    TestMovie,
    /// File › Publish to this path.
    File(PathBuf),
}

/// A finished job.
pub enum JobResult {
    /// A document was read (or could not be), or a new one was made.
    Opened {
        /// What was asked for; `None` for File › New.
        path: Option<PathBuf>,
        /// The document, or why it could not be read.
        outcome: Result<Box<OpenedDoc>, String>,
        /// Time taken.
        elapsed: Duration,
        /// The open request's number.
        generation: u64,
    },
    /// A publish finished.
    Published {
        /// The document generation it was made from.
        generation: u64,
        /// What it was for.
        purpose: Purpose,
        /// The result.
        outcome: PublishOutcome,
        /// For [`Purpose::File`]: bytes written, or the write error.
        written: Option<Result<usize, String>>,
        /// Time taken.
        elapsed: Duration,
    },
}

/// The background job runner.
pub struct Jobs {
    tx: Sender<JobResult>,
    rx: Receiver<JobResult>,
    ctx: egui::Context,
    running: usize,
}

impl Jobs {
    /// A runner that wakes `ctx` whenever a job finishes.
    pub fn new(ctx: egui::Context) -> Self {
        let (tx, rx) = mpsc::channel();
        Self {
            tx,
            rx,
            ctx,
            running: 0,
        }
    }

    /// Whether any job is still running.
    pub fn busy(&self) -> bool {
        self.running > 0
    }

    /// Reads a document, builds its font library and compiler, and makes
    /// the stage build.
    pub fn open(&mut self, path: PathBuf, generation: u64) {
        let fallback_path = path.clone();
        self.spawn(
            "jazari-open",
            move || {
                let start = Instant::now();
                let outcome = guarded(|| open_document(&path)).unwrap_or_else(Err);
                JobResult::Opened {
                    path: Some(path),
                    outcome,
                    elapsed: start.elapsed(),
                    generation,
                }
            },
            move |message| JobResult::Opened {
                path: Some(fallback_path.clone()),
                outcome: Err(message),
                elapsed: Duration::ZERO,
                generation,
            },
        );
    }

    /// Prepares a new document (File › New) as [`open`](Self::open) does a
    /// read one: its font library, compiler and first stage build.
    pub fn create(&mut self, generation: u64, doc: Document) {
        self.spawn(
            "jazari-new",
            move || {
                let start = Instant::now();
                let outcome =
                    guarded(|| Box::new(prepare(doc, ImportReport::new(), FontLibrary::new())));
                JobResult::Opened {
                    path: None,
                    outcome,
                    elapsed: start.elapsed(),
                    generation,
                }
            },
            move |message| JobResult::Opened {
                path: None,
                outcome: Err(message),
                elapsed: Duration::ZERO,
                generation,
            },
        );
    }

    /// Publishes `doc` for `purpose` (the release build, except for
    /// [`Purpose::Stage`]); for a file, writes it too. For an ActionScript 3
    /// document, `as3` is its lowered copy, which is published instead.
    pub fn publish(
        &mut self,
        generation: u64,
        doc: Arc<Document>,
        as3: Option<Arc<Lowered>>,
        fonts: Arc<FontLibrary>,
        compiler: Arc<Compiler>,
        purpose: Purpose,
    ) {
        let fallback_purpose = purpose.clone();
        self.spawn(
            "jazari-publish",
            move || {
                let start = Instant::now();
                let opts = match purpose {
                    Purpose::Stage => stage_options(),
                    _ => PublishOptions {
                        mode: BuildMode::Release,
                        compress: doc.publish.compress,
                    },
                };
                let outcome = run_build(&doc, as3.as_deref(), &opts, &fonts, &compiler);
                let written = match (&purpose, outcome.swf()) {
                    (Purpose::File(path), Some(swf)) => Some(
                        write_file(path, swf)
                            .map(|()| swf.len())
                            .map_err(|e| e.to_string()),
                    ),
                    _ => None,
                };
                JobResult::Published {
                    generation,
                    purpose,
                    outcome,
                    written,
                    elapsed: start.elapsed(),
                }
            },
            move |message| JobResult::Published {
                generation,
                purpose: fallback_purpose.clone(),
                outcome: PublishOutcome::Panicked(message),
                written: None,
                elapsed: Duration::ZERO,
            },
        );
    }

    /// The jobs that finished since the last call.
    pub fn poll(&mut self) -> Vec<JobResult> {
        let done: Vec<JobResult> = self.rx.try_iter().collect();
        self.running = self.running.saturating_sub(done.len());
        done
    }

    /// Runs `work` on a named thread. If the thread cannot be started, or
    /// the work panics outside the guarded calls, the job ends with
    /// `on_error`'s result instead, so no job is ever left running.
    fn spawn(
        &mut self,
        name: &str,
        work: impl FnOnce() -> JobResult + Send + 'static,
        on_error: impl Fn(String) -> JobResult + Send + Sync + 'static,
    ) {
        let tx = self.tx.clone();
        let ctx = self.ctx.clone();
        let on_error = Arc::new(on_error);
        let thread_on_error = Arc::clone(&on_error);
        self.running += 1;
        let spawned = std::thread::Builder::new()
            .name(name.to_owned())
            .spawn(move || {
                let result = guarded(work).unwrap_or_else(|message| thread_on_error(message));
                let _ = tx.send(result);
                ctx.request_repaint();
            });
        if let Err(e) = spawned {
            let _ = self.tx.send(on_error(tr!("jobs.no_thread", error = e)));
        }
    }
}

/// Options of the stage build: uncompressed, since it never leaves memory.
pub fn stage_options() -> PublishOptions {
    PublishOptions {
        mode: BuildMode::Stage,
        compress: false,
    }
}

/// Calls the publisher inside `catch_unwind`.
pub fn run_publish(
    doc: &Document,
    opts: &PublishOptions,
    fonts: &FontLibrary,
    compiler: &Compiler,
) -> PublishOutcome {
    match guarded(|| jazari_publish::publish(doc, opts, fonts, compiler)) {
        Ok(out) => PublishOutcome::Finished(out),
        Err(message) => PublishOutcome::Panicked(message),
    }
}

/// Publishes `doc`, or for an ActionScript 3 document its lowered copy,
/// whose compile errors are then mapped back to the AS3 scripts.
pub fn run_build(
    doc: &Document,
    as3: Option<&Lowered>,
    opts: &PublishOptions,
    fonts: &FontLibrary,
    compiler: &Compiler,
) -> PublishOutcome {
    let Some(lowered) = as3 else {
        return run_publish(doc, opts, fonts, compiler);
    };
    match run_publish(&lowered.doc, opts, fonts, compiler) {
        PublishOutcome::Finished(mut out) => {
            out.diagnostics = lowered.remap(std::mem::take(&mut out.diagnostics));
            PublishOutcome::Finished(out)
        }
        panicked => panicked,
    }
}

/// Reads the document and prepares everything a publish needs.
fn open_document(path: &std::path::Path) -> Result<Box<OpenedDoc>, String> {
    let (doc, report) = jazari_xfl::open(path).map_err(|e| e.to_string())?;
    let mut fonts = FontLibrary::new();
    fonts.add_document_fonts(&doc.source.base_dir);
    Ok(Box::new(prepare(doc, report, fonts)))
}

/// Everything a publish of a read document needs: the compiler, the
/// lowered copy of an ActionScript 3 document, and the stage build.
pub(crate) fn prepare(doc: Document, report: ImportReport, fonts: FontLibrary) -> OpenedDoc {
    let mut options = compiler_options(&doc);
    let as3 = (doc.publish.actionscript_version >= 3).then(|| {
        let mut lowered = lower(&doc);
        // The runtime class shadows any class file of the same name; say
        // so with the document-level notes, after the summary.
        let shadowed = jazari_as3::add_runtime(&mut options);
        let rest = lowered
            .diagnostics
            .split_off(lowered.diagnostics.len().min(1));
        lowered.diagnostics.extend(shadowed);
        lowered.diagnostics.extend(rest);
        Arc::new(lowered)
    });
    let compiler = Compiler::new(options);
    let stage = run_build(&doc, as3.as_deref(), &stage_options(), &fonts, &compiler);
    OpenedDoc {
        doc: Arc::new(doc),
        report,
        fonts: Arc::new(fonts),
        compiler: Arc::new(compiler),
        as3,
        stage,
    }
}

/// The AS2 compiler's options for `doc`: the document folder and its
/// `PackagePaths` as class path (as Flash 8's default class path has `.`,
/// and as `jazari-cli` does), `#include` relative to the document folder.
/// A new document, which has no folder yet, has neither.
fn compiler_options(doc: &Document) -> CompilerOptions {
    let base = doc.source.base_dir.clone();
    if base.as_os_str().is_empty() {
        return CompilerOptions::default();
    }
    CompilerOptions {
        class_paths: std::iter::once(base.clone())
            .chain(doc.publish.package_paths.iter().map(|p| base.join(p)))
            .collect(),
        include_base: Some(base),
        ..CompilerOptions::default()
    }
}

/// Lowers an ActionScript 3 document. The translator catches a failure in
/// any one script itself; should it fail as a whole, no frame script is
/// published (compiling the AS3 as AS2 is never a fallback: such code
/// misbehaves silently) and one error says so.
fn lower(doc: &Document) -> Lowered {
    guarded(|| jazari_as3::lower_document(doc)).unwrap_or_else(|message| {
        let mut copy = doc.clone();
        copy.publish.actionscript_version = 2;
        let frames = strip_scripts(&mut copy);
        Lowered {
            doc: copy,
            translations: Vec::new(),
            diagnostics: vec![Diagnostic {
                severity: Severity::Error,
                message: tr!("as3.lowering_failed", count = frames, error = message),
                origin: Origin::default(),
                line: 0,
                column: 0,
            }],
            summary: Summary {
                scripts: frames,
                not_published: frames,
                ..Summary::default()
            },
        }
    })
}

/// Removes every frame and instance script of `doc`; returns how many frame
/// scripts there were.
fn strip_scripts(doc: &mut Document) -> usize {
    fn instances(elements: &mut [jazari_xfl::model::Element]) {
        for element in elements {
            match element {
                jazari_xfl::model::Element::Instance(i) => i.script = None,
                jazari_xfl::model::Element::Group(g) => instances(&mut g.members),
                _ => {}
            }
        }
    }
    let mut frames = 0;
    let timelines = doc.scenes.iter_mut().chain(
        std::sync::Arc::make_mut(&mut doc.library)
            .symbols
            .values_mut()
            .map(|s| &mut s.timeline),
    );
    for layer in timelines.flat_map(|t| t.layers.iter_mut()) {
        for frame in &mut layer.frames {
            frames += usize::from(frame.script.take().is_some());
            instances(&mut frame.elements);
        }
    }
    frames
}

/// Writes through a temporary file next to the target.
fn write_file(path: &std::path::Path, bytes: &[u8]) -> std::io::Result<()> {
    let mut tmp = path.as_os_str().to_owned();
    tmp.push(".part");
    let tmp = PathBuf::from(tmp);
    std::fs::write(&tmp, bytes)?;
    std::fs::rename(&tmp, path).inspect_err(|_| {
        let _ = std::fs::remove_file(&tmp);
    })
}

/// Runs `f`, turning a panic into its message.
pub fn guarded<T>(f: impl FnOnce() -> T) -> Result<T, String> {
    catch_unwind(AssertUnwindSafe(f)).map_err(|payload| panic_text(&*payload))
}

/// The message of a panic payload.
pub fn panic_text(payload: &(dyn Any + Send)) -> String {
    if let Some(s) = payload.downcast_ref::<&str>() {
        (*s).to_owned()
    } else if let Some(s) = payload.downcast_ref::<String>() {
        s.clone()
    } else {
        tr!("jobs.unknown_panic").to_owned()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn panics_become_messages() {
        let hook = std::panic::take_hook();
        std::panic::set_hook(Box::new(|_| {}));
        let a = guarded(|| -> u32 { panic!("boom {}", 1) });
        let b = guarded(|| -> u32 { std::panic::panic_any(7u8) });
        std::panic::set_hook(hook);
        assert_eq!(a, Err("boom 1".to_owned()));
        assert!(b.is_err());
        assert_eq!(guarded(|| 5), Ok(5));
    }

    /// Waits for `n` results.
    fn wait(jobs: &mut Jobs, n: usize) -> Vec<JobResult> {
        let mut done = Vec::new();
        let start = Instant::now();
        while done.len() < n && start.elapsed() < Duration::from_secs(120) {
            done.extend(jobs.poll());
            std::thread::sleep(Duration::from_millis(20));
        }
        assert!(!jobs.busy());
        done
    }

    #[test]
    fn a_new_document_is_prepared_with_a_stage_build() {
        let mut jobs = Jobs::new(egui::Context::default());
        jobs.create(3, Document::blank());
        let results = wait(&mut jobs, 1);
        match &results[..] {
            [
                JobResult::Opened {
                    path: None,
                    outcome: Ok(opened),
                    generation: 3,
                    ..
                },
            ] => {
                assert!(opened.stage.swf().is_some(), "{:?}", opened.stage.failure());
                assert!(opened.as3.is_none());
            }
            _ => panic!("a blank document is prepared"),
        }
        let options = compiler_options(&Document::blank());
        assert!(options.class_paths.is_empty() && options.include_base.is_none());
    }

    fn fixture(name: &str) -> PathBuf {
        PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("../../tests/fixtures")
            .join(name)
    }

    #[test]
    fn documents_open_and_publish_off_the_ui_thread() {
        let smoke = fixture("smoke").join("xfl");
        if !smoke.is_dir() {
            return; // fixtures not checked out
        }
        let mut jobs = Jobs::new(egui::Context::default());
        jobs.open(smoke.clone(), 7);
        jobs.open(fixture("smoke").join("smoke.fla"), 8);
        assert!(jobs.busy());
        let mut results = wait(&mut jobs, 2);
        results.sort_by_key(|r| match r {
            JobResult::Opened { generation, .. } => *generation,
            JobResult::Published { generation, .. } => *generation,
        });
        let opened = match results.remove(0) {
            JobResult::Opened {
                outcome: Ok(doc),
                generation: 7,
                ..
            } => doc,
            _ => panic!("the XFL folder should open"),
        };
        assert!(!opened.doc.scenes.is_empty());
        match &results[0] {
            JobResult::Opened {
                outcome: Err(message),
                generation: 8,
                ..
            } => assert!(message.contains("JPEXS"), "{message}"),
            _ => panic!("a Flash 8 binary FLA is refused"),
        }

        // File > Publish: whatever the publisher does today, the job ends,
        // and a produced SWF is on disk.
        let dir = crate::paths::tests::scratch("jobs-publish");
        let out = dir.join("smoke.swf");
        assert!(opened.as3.is_none(), "an AS2 document is not lowered");
        jobs.publish(
            7,
            Arc::clone(&opened.doc),
            None,
            Arc::clone(&opened.fonts),
            Arc::clone(&opened.compiler),
            Purpose::File(out.clone()),
        );
        match wait(&mut jobs, 1).pop() {
            Some(JobResult::Published {
                purpose: Purpose::File(_),
                outcome,
                written,
                ..
            }) => match (outcome.swf(), written) {
                (Some(swf), Some(Ok(n))) => {
                    assert_eq!(n, swf.len());
                    let bytes = std::fs::read(&out).expect("written");
                    assert!(bytes.starts_with(b"CWS") || bytes.starts_with(b"FWS"));
                }
                (None, None) => assert!(outcome.failure().is_some()),
                (swf, written) => panic!("unexpected: {:?} {written:?}", swf.map(<[u8]>::len)),
            },
            _ => panic!("no publish result"),
        }
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn an_as3_document_is_lowered_and_its_builds_publish_the_lowered_copy() {
        let mut doc = crate::doc::tests::as3_doc();
        doc.source.base_dir = PathBuf::from("docs").join("as3");
        let base = doc.source.base_dir.clone();
        let opened = prepare(doc, ImportReport::new(), FontLibrary::embedded_only());
        let lowered = opened.as3.as_deref().expect("lowered");
        assert_eq!((lowered.summary.scripts, lowered.summary.published), (2, 1));
        assert!(
            lowered.diagnostics[0]
                .message
                .starts_with("ActionScript 3: 1 of 2"),
            "the translator's summary comes first: {:?}",
            lowered.diagnostics[0]
        );
        let options = opened.compiler.options();
        assert!(
            options
                .virtual_classes
                .contains_key(jazari_as3::RUNTIME_CLASS)
        );
        assert_eq!(
            options.class_paths.first(),
            Some(&base),
            "the document folder"
        );
        assert_eq!(
            opened.doc.publish.actionscript_version, 3,
            "the original stays"
        );

        // Neither build reports the publisher's own AS3 summary (the copy
        // says ActionScript 2), and the release build has a movie.
        let stage = match &opened.stage {
            PublishOutcome::Finished(out) => out,
            PublishOutcome::Panicked(m) => panic!("stage build: {m}"),
        };
        let release = run_build(
            &opened.doc,
            opened.as3.as_deref(),
            &PublishOptions {
                mode: BuildMode::Release,
                compress: false,
            },
            &opened.fonts,
            &opened.compiler,
        );
        let PublishOutcome::Finished(out) = &release else {
            panic!("release build panicked");
        };
        assert!(out.swf.is_some());
        for d in stage.diagnostics.iter().chain(&out.diagnostics) {
            assert!(!d.message.contains("compiles ActionScript 2 only"), "{d}");
            assert_ne!(d.severity, Severity::Error, "{d}");
        }
    }

    #[test]
    fn stripping_scripts_counts_frame_scripts() {
        let mut doc = crate::doc::tests::as3_doc();
        assert_eq!(strip_scripts(&mut doc), 2);
        assert_eq!(strip_scripts(&mut doc), 0);
    }

    #[test]
    fn outcome_messages() {
        let none = PublishOutcome::Finished(PublishOutput::default());
        assert!(none.swf().is_none());
        assert!(none.failure().is_some());
        let some = PublishOutcome::Finished(PublishOutput {
            swf: Some(vec![1, 2, 3]),
            ..PublishOutput::default()
        });
        assert_eq!(some.swf(), Some(&[1u8, 2, 3][..]));
        assert!(some.failure().is_none());
        let panicked = PublishOutcome::Panicked("not yet implemented".into());
        assert!(
            panicked
                .failure()
                .is_some_and(|m| m.contains("not yet implemented"))
        );
    }
}
