//! The ActionScript 3 document fixtures ("expected trace" rows,
//! `docs/research/as3-to-as2.md`, section 6.5).
//!
//! Every `tests/fixtures/as3/<name>` holds `xfl/` (an ActionScript 3
//! document written by hand), `expected-trace.txt` (the `trace()` lines
//! the AS3 gives, written by hand), `NOTES.md` (the AS3 rule behind each
//! line) and `input.txt` (clicks, `<frame>:<x>,<y>` after that frame, in
//! stage pixels). For each row of [`TABLE`]:
//!
//! 1. the document is published as `jazari-cli publish` publishes it: the
//!    AS3 is lowered to AS2 (`publishing::publish_with_lowering`);
//! 2. the SWF runs headless for the row's frames with the clicks injected
//!    as real mouse events, so they go through Ruffle's hit testing and the
//!    runtime's `onRelease` slots, as `jazari-cli render --click` does;
//! 3. its `trace()` lines must equal `expected-trace.txt`, apart from the
//!    row's [`Gap`]s: known differences between AS3 and the translation,
//!    asserted as they are, so that a fix shows up as a failure.
//!
//! The `unsupported` fixture also compares its diagnostics (codes, lines and
//! columns) with `expected-diagnostics.txt`; `as2-silent` publishes the same
//! document as plain ActionScript 2 to show what the AS3 lines do there;
//! `links` reads the `getURL` targets in the disassembly. The last test runs
//! the `jazari-cli` binary itself: `publish`, `render --click` and `dump
//! --as2`.
//!
//! The expected traces were also checked against the AS3 twin
//! (`tools/as3-oracle`, Ruffle's AVM2); each `NOTES.md` says where the twin
//! agrees and why it does not where it does not. Runs are written to
//! `target/as3-golden/<name>/`.

use std::path::{Path, PathBuf};
use std::process::{Command, Output};

use jazari_as2::LineIndex;
use jazari_cli::args::parse_click;
use jazari_cli::publishing;
use jazari_cli::swfdump::{self, SwfDumpOptions};
use jazari_preview::{
    Click, LogKind, LogLine, PlayerSettings, RunInput, RunStep, run_headless_with,
};
use jazari_publish::{BuildMode, Severity};
use jazari_xfl::Document;

/// A known difference between AS3 and the translation: line `line`
/// (1-based) of `expected-trace.txt` comes out as `now`, or not at all
/// (`None`).
#[derive(Debug, Clone, Copy)]
struct Gap {
    line: usize,
    now: Option<&'static str>,
    why: &'static str,
}

/// One fixture.
#[derive(Debug, Clone, Copy)]
struct Row {
    /// Folder name under `tests/fixtures/as3`.
    name: &'static str,
    /// Frames to run headless.
    frames: u32,
    /// Frame scripts the translation must leave out (scripts with errors).
    not_published: usize,
    /// Known differences from the AS3 trace.
    gaps: &'static [Gap],
}

const TABLE: &[Row] = &[
    Row {
        name: "nav-basic",
        frames: 22,
        not_published: 0,
        gaps: &[],
    },
    Row {
        name: "scenes",
        frames: 25,
        not_published: 0,
        gaps: &[],
    },
    Row {
        name: "listeners",
        frames: 14,
        not_published: 0,
        gaps: &[
            Gap {
                line: 29,
                now: Some("after on 4"),
                why: "a goto in a listener runs the target frame's script inside the call in \
                      AS3, before the next listener of the same click; AS2 runs it after the \
                      whole dispatch (section 2.6 of the design note: left unchanged)",
            },
            Gap {
                line: 30,
                now: Some("frame 4"),
                why: "the other half of the swap above",
            },
        ],
    },
    Row {
        name: "links",
        frames: 5,
        not_published: 0,
        gaps: &[],
    },
    Row {
        name: "props",
        frames: 3,
        not_published: 0,
        gaps: &[],
    },
    Row {
        name: "scope",
        frames: 4,
        not_published: 0,
        gaps: &[],
    },
    Row {
        name: "defaults",
        frames: 6,
        not_published: 0,
        gaps: &[],
    },
    Row {
        name: "typed-stores",
        frames: 2,
        not_published: 0,
        gaps: &[],
    },
    Row {
        name: "operands",
        frames: 2,
        not_published: 0,
        gaps: &[Gap {
            line: 11,
            now: Some("left true NaN false"),
            why: "left as they are (section 9.4 of the design note): NaN == NaN between two \
                  Number variables is true in AS2 (numbers are never converted), and an \
                  untyped \"\" reads as NaN, not 0",
        }],
    },
    Row {
        name: "unsupported",
        frames: 3,
        not_published: 2,
        gaps: &[],
    },
    Row {
        name: "as2-silent",
        frames: 8,
        not_published: 0,
        gaps: &[],
    },
];

fn repo_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../..")
        .canonicalize()
        .expect("the repository root")
}

fn fixture_dir(name: &str) -> PathBuf {
    repo_root().join("tests/fixtures/as3").join(name)
}

fn output_dir(name: &str) -> PathBuf {
    let dir = repo_root().join("target/as3-golden").join(name);
    std::fs::create_dir_all(&dir).expect("output folder");
    dir
}

/// The lines of a text file, without a byte order mark, line breaks or
/// trailing empty lines.
fn read_lines(path: &Path) -> Vec<String> {
    let text =
        std::fs::read_to_string(path).unwrap_or_else(|e| panic!("reading {}: {e}", path.display()));
    let mut lines: Vec<String> = text
        .trim_start_matches('\u{feff}')
        .lines()
        .map(str::to_owned)
        .collect();
    while lines.last().is_some_and(String::is_empty) {
        lines.pop();
    }
    lines
}

/// The clicks of `input.txt` (none when there is no such file).
fn clicks(dir: &Path) -> Vec<Click> {
    let path = dir.join("input.txt");
    if !path.is_file() {
        return Vec::new();
    }
    read_lines(&path)
        .iter()
        .map(|l| l.trim())
        .filter(|l| !l.is_empty() && !l.starts_with('#'))
        .map(|l| parse_click(l).unwrap_or_else(|e| panic!("{}: {e}", path.display())))
        .collect()
}

fn open(dir: &Path) -> Document {
    publishing::open(&dir.join("xfl"))
        .unwrap_or_else(|e| panic!("{}: {e}", dir.display()))
        .0
}

fn traces(log: &[LogLine]) -> Vec<String> {
    log.iter()
        .filter(|l| l.kind == LogKind::Trace)
        .map(|l| l.text.clone())
        .collect()
}

/// The run as `jazari-cli render --frames-log` prints it.
fn run_report(steps: &[RunStep], log: &[LogLine]) -> String {
    jazari_cli::commands::steps_report(steps, log, true).join("\n") + "\n"
}

/// `expected` with the gaps applied: what the translation prints today.
fn with_gaps(expected: &[String], gaps: &[Gap]) -> Vec<String> {
    let mut out = Vec::new();
    for (i, line) in expected.iter().enumerate() {
        match gaps.iter().find(|g| g.line == i + 1) {
            Some(Gap { now: Some(now), .. }) => out.push((*now).to_owned()),
            Some(Gap { now: None, .. }) => {}
            None => out.push(line.clone()),
        }
    }
    out
}

/// Publishes `doc` as the CLI does, with lowering.
fn publish(doc: &Document) -> (Vec<u8>, jazari_publish::PublishOutput, jazari_as3::Lowered) {
    let mut fonts = jazari_text::FontLibrary::embedded_only();
    let (out, lowered) =
        publishing::publish_with_lowering(doc, &mut fonts, BuildMode::Release, true);
    let swf = out.swf.clone().expect("the document publishes");
    (
        swf,
        out,
        lowered.expect("an ActionScript 3 document is lowered"),
    )
}

#[test]
fn every_fixture_folder_is_in_the_table() {
    let mut names: Vec<String> = std::fs::read_dir(repo_root().join("tests/fixtures/as3"))
        .expect("tests/fixtures/as3")
        .flatten()
        .filter(|e| e.path().join("xfl").is_dir())
        .filter_map(|e| e.file_name().into_string().ok())
        .collect();
    names.sort();
    let mut listed: Vec<&str> = TABLE.iter().map(|r| r.name).collect();
    listed.sort_unstable();
    assert_eq!(names, listed);
    for row in TABLE {
        let dir = fixture_dir(row.name);
        for file in ["expected-trace.txt", "NOTES.md"] {
            assert!(dir.join(file).is_file(), "{}: no {file}", row.name);
        }
        let doc = open(&dir);
        assert!(
            doc.publish.actionscript_version >= 3,
            "{}: not an ActionScript 3 document",
            row.name
        );
        // A gap names a line of the expected trace and changes it.
        let expected = read_lines(&dir.join("expected-trace.txt"));
        for gap in row.gaps {
            let line = gap.line.checked_sub(1).and_then(|i| expected.get(i));
            assert!(
                line.is_some() && gap.now != line.map(String::as_str) && !gap.why.is_empty(),
                "{}: {gap:?}",
                row.name
            );
        }
    }
}

#[test]
fn fixtures_give_the_expected_traces() {
    let mut failures = Vec::new();
    for row in TABLE {
        let dir = fixture_dir(row.name);
        let doc = open(&dir);
        let (swf, out, lowered) = publish(&doc);
        let out_dir = output_dir(row.name);
        std::fs::write(out_dir.join("ours.swf"), &swf).expect("write SWF");
        assert_eq!(
            lowered.summary.not_published, row.not_published,
            "{}: scripts left out",
            row.name
        );
        assert!(
            !out.diagnostics
                .iter()
                .any(|d| d.message.starts_with("internal translation error")),
            "{}: an internal translation error",
            row.name
        );
        let run = run_headless_with(
            &swf,
            row.frames,
            &RunInput {
                clicks: clicks(&dir),
            },
        )
        .unwrap_or_else(|e| panic!("{}: {e:#}", row.name));
        std::fs::write(out_dir.join("run.txt"), run_report(&run.steps, &run.log))
            .expect("write run");
        assert!(!run.halted, "{}: the AVM halted", row.name);
        let warnings: Vec<&LogLine> = run
            .log
            .iter()
            .filter(|l| matches!(l.kind, LogKind::AvmWarning | LogKind::Preview))
            .collect();
        assert!(warnings.is_empty(), "{}: {warnings:?}", row.name);

        let expected = read_lines(&dir.join("expected-trace.txt"));
        let want = with_gaps(&expected, row.gaps);
        let got = traces(&run.log);
        let gaps = if row.gaps.is_empty() {
            String::new()
        } else {
            format!(" ({} known gap{})", row.gaps.len(), plural(row.gaps.len()))
        };
        if got == want {
            println!(
                "{:<12} {} trace lines as expected{gaps}",
                row.name,
                got.len()
            );
        } else {
            println!("{:<12} FAIL", row.name);
            if got == expected {
                println!("  the trace is now exactly AS3's: remove the row's gaps");
            }
            for line in diff(&want, &got) {
                println!("  {line}");
            }
            failures.push(row.name);
        }
        for gap in row.gaps {
            println!("  gap at line {}: {}", gap.line, gap.why);
        }
    }
    assert!(failures.is_empty(), "traces differ: {failures:?}");
}

/// A minimal line diff for the test output: the lines only in `want`
/// (`-`) and only in `got` (`+`), around the first difference.
fn diff(want: &[String], got: &[String]) -> Vec<String> {
    let first = want
        .iter()
        .zip(got)
        .position(|(a, b)| a != b)
        .unwrap_or(want.len().min(got.len()));
    let mut out = vec![format!("first difference at line {}", first + 1)];
    out.extend(want[first..].iter().take(8).map(|l| format!("- {l}")));
    out.extend(got[first..].iter().take(8).map(|l| format!("+ {l}")));
    out
}

fn plural(n: usize) -> &'static str {
    if n == 1 { "" } else { "s" }
}

#[test]
fn unsupported_constructs_are_reported_at_their_place() {
    let dir = fixture_dir("unsupported");
    let doc = open(&dir);
    let lowered = jazari_as3::lower_document(&doc);
    let mut got = vec!["# document".to_owned()];
    got.extend(
        lowered
            .diagnostics
            .iter()
            .filter(|d| d.line == 0)
            .map(ToString::to_string),
    );
    got.push("# scripts".to_owned());
    for t in &lowered.translations {
        let index = LineIndex::new(&t.as3);
        for d in &t.diagnostics {
            let (line, column) = index.position(d.span.start);
            got.push(format!(
                "{}, line {line}, column {column}: {} {}",
                t.origin, d.severity, d.code
            ));
        }
    }
    let expected = read_lines(&dir.join("expected-diagnostics.txt"));
    assert_eq!(got, expected, "\n{}", got.join("\n"));
    // The scripts with errors are left out, the others are published.
    let published: Vec<(&str, bool)> = lowered
        .translations
        .iter()
        .map(|t| (t.origin.layer.as_deref().unwrap_or(""), t.published))
        .collect();
    assert_eq!(
        published,
        [
            ("actions", true),
            ("actions", true),
            ("more", false),
            ("broken", false)
        ]
    );
}

/// The `as2-silent` document published as plain ActionScript 2: the three
/// AS3 lines of section 1.1 compile without an error and do nothing, the
/// lint notes two of them, and the hidden clip stays visible.
#[test]
fn as3_lines_compile_silently_as_as2() {
    let dir = fixture_dir("as2-silent");
    let mut doc = open(&dir);
    let (lowered_swf, _, _) = publish(&doc);
    doc.publish.actionscript_version = 2;
    let mut fonts = jazari_text::FontLibrary::embedded_only();
    let (out, lowered) =
        publishing::publish_with_lowering(&doc, &mut fonts, BuildMode::Release, true);
    assert!(
        lowered.is_none(),
        "an ActionScript 2 document is not lowered"
    );
    let errors: Vec<String> = out
        .diagnostics
        .iter()
        .filter(|d| d.severity == Severity::Error)
        .map(ToString::to_string)
        .collect();
    assert!(errors.is_empty(), "{errors:?}");
    let notes: Vec<String> = out
        .diagnostics
        .iter()
        .filter(|d| d.severity == Severity::Info)
        .map(|d| format!("{}, line {}, column {}", d.origin, d.line, d.column))
        .collect();
    assert_eq!(
        notes,
        [
            "Start › layer 'actions' › frame 2, line 2, column 1",
            "Second › layer 'actions' › frame 3, line 3, column 1",
        ],
        "as3-idiom notes: MovieClip(this.root) and addEventListener with a MouseEvent constant"
    );
    let swf = out.swf.expect("published as AS2");
    std::fs::write(output_dir("as2-silent").join("as2.swf"), &swf).expect("write SWF");
    let run = run_headless_with(
        &swf,
        8,
        &RunInput {
            clicks: clicks(&dir),
        },
    )
    .expect("runs");
    assert_eq!(
        traces(&run.log),
        read_lines(&dir.join("expected-as2-trace.txt"))
    );

    // `hideMe.visible = false`: the translation hides the clip (a red box
    // at 150,100, 80 x 40), plain AS2 leaves it drawn.
    let renderer = jazari_cli::commands::software_renderer().expect("a software renderer");
    let centre = |swf: &[u8]| {
        let output = renderer
            .render_input(
                swf,
                &[1],
                1.0,
                &PlayerSettings::default(),
                &RunInput::default(),
            )
            .expect("renders");
        let pixel = output.images[0].get_pixel(190, 120).0;
        [pixel[0], pixel[1], pixel[2]]
    };
    assert_eq!(
        centre(&lowered_swf),
        [255, 255, 255],
        "hidden in the translation"
    );
    assert_eq!(centre(&swf), [0xCC, 0, 0], "still drawn in plain AS2");
}

/// Copies the folder `from` into `to`, recursively.
fn copy_dir(from: &Path, to: &Path) {
    std::fs::create_dir_all(to).expect("create folder");
    for entry in std::fs::read_dir(from).expect("read folder").flatten() {
        let path = entry.path();
        if path.is_dir() {
            copy_dir(&path, &to.join(entry.file_name()));
        } else {
            std::fs::copy(&path, to.join(entry.file_name())).expect("copy file");
        }
    }
}

/// A user AS2 class that does not compile, on the class path of a
/// translated document, leaves the runtime class in the SWF: the listeners
/// of `listeners` still run, and the class's error is reported. (Before,
/// one failing class left every class out, so every listener did nothing.)
/// Translated scripts name no user class, so a plain AS2 layer added to the
/// lowered copy pulls the broken class in, inside a function that never
/// runs, and the trace stays the fixture's.
#[test]
fn a_broken_class_on_the_class_path_keeps_the_runtime() {
    let row = TABLE
        .iter()
        .find(|r| r.name == "listeners")
        .expect("listeners");
    let fixture = fixture_dir(row.name);
    let work = output_dir("broken-class");
    let _ = std::fs::remove_dir_all(work.join("xfl"));
    copy_dir(&fixture.join("xfl"), &work.join("xfl"));
    let broken = work.join("xfl/probe/Broken.as");
    std::fs::create_dir_all(broken.parent().expect("a folder")).expect("create folder");
    std::fs::write(
        &broken,
        "class probe.Broken {\n\tstatic function oops():String {\n\t\treturn \"x\" + ;\n\t}\n}\n",
    )
    .expect("write class");

    let doc = open(&work);
    let mut lowered = publishing::lower(&doc).expect("lowered");
    let root = &mut lowered.doc.scenes[0];
    let frames = root.frame_count();
    root.layers.push(jazari_xfl::model::Layer {
        name: "user".to_owned(),
        frames: vec![jazari_xfl::model::Frame {
            index: 0,
            duration: frames,
            script: Some("function never() {\n\treturn probe.Broken.oops();\n}\n".to_owned()),
            ..jazari_xfl::model::Frame::default()
        }],
        ..jazari_xfl::model::Layer::default()
    });
    let mut options = publishing::compiler_options(&doc);
    assert!(jazari_as3::add_runtime(&mut options).is_empty());
    let out = jazari_publish::publish(
        &lowered.doc,
        &jazari_publish::PublishOptions {
            mode: BuildMode::Release,
            compress: true,
        },
        &jazari_text::FontLibrary::embedded_only(),
        &jazari_as2::Compiler::new(options),
    );
    let diagnostics = lowered.remap(out.diagnostics);
    let errors: Vec<String> = diagnostics
        .iter()
        .filter(|d| d.severity == Severity::Error)
        .map(ToString::to_string)
        .collect();
    assert!(
        !errors.is_empty() && errors.iter().all(|e| e.contains("probe/Broken.as")),
        "{errors:?}"
    );
    let swf = out.swf.expect("published");
    std::fs::write(work.join("ours.swf"), &swf).expect("write SWF");
    let dump = swfdump::dump(&swf, "broken-class", SwfDumpOptions::default()).expect("dumps");
    assert!(
        dump.contains("__Packages.jazari.as3.Runtime"),
        "no runtime class"
    );
    assert!(!dump.contains("__Packages.probe.Broken"));

    let run = run_headless_with(
        &swf,
        row.frames,
        &RunInput {
            clicks: clicks(&fixture),
        },
    )
    .expect("runs");
    let expected = read_lines(&fixture.join("expected-trace.txt"));
    assert_eq!(traces(&run.log), with_gaps(&expected, row.gaps));
}

/// The link targets in the disassembly: the AS3 default window is a new
/// one (`_blank`); a given window is kept, literal or variable.
#[test]
fn links_open_their_windows() {
    let dir = fixture_dir("links");
    let (swf, _, _) = publish(&open(&dir));
    let text = swfdump::dump(&swf, "links", SwfDumpOptions::default()).expect("dumps");
    // The body of `DefineFunction "name"` or `DefineFunction2 "name"`.
    let function = |name: &str| -> Vec<String> {
        let quoted = format!(" \"{name}\"");
        let mut lines = text
            .lines()
            .skip_while(|l| !(l.trim_start().starts_with("DefineFunction") && l.contains(&quoted)));
        let first = lines.next().unwrap_or_else(|| panic!("no {name}:\n{text}"));
        let indent = first.len() - first.trim_start().len();
        lines
            .take_while(|l| l.len() - l.trim_start().len() > indent)
            .map(|l| l.trim().to_owned())
            .collect()
    };
    let site = function("openSite");
    assert!(
        site.iter()
            .any(|l| l == "GetUrl \"https://example.org/site\", \"_blank\""),
        "{site:#?}"
    );
    let help = function("openHelp");
    let at = help
        .iter()
        .position(|l| l == "GetUrl2")
        .unwrap_or_else(|| panic!("{help:#?}"));
    assert_eq!(help[at - 1], "Push \"_self\"", "{help:#?}");
    assert_eq!(
        help[at - 2],
        "GetMember",
        "the URL is request.url: {help:#?}"
    );
    let mail = function("openMail");
    assert!(mail.iter().any(|l| l == "Push \"_top\""), "{mail:#?}");
    let at = mail
        .iter()
        .position(|l| l == "GetUrl2")
        .unwrap_or_else(|| panic!("{mail:#?}"));
    assert!(
        mail[at - 1].starts_with("Push \"mailto:team@example.org\", "),
        "the window comes from the variable: {mail:#?}"
    );
}

// ---------------------------------------------------------------- the CLI

fn cli(args: &[&std::ffi::OsStr]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_jazari-cli"))
        .args(args)
        .env("JAZARI_FORCE_CPU", "1")
        .output()
        .expect("run jazari-cli")
}

fn text(bytes: &[u8]) -> String {
    String::from_utf8_lossy(bytes).into_owned()
}

/// `jazari-cli publish` lowers by itself, `render --click` reaches the
/// listeners, `--strict` fails on a script left out, and `dump --as2` shows
/// the two languages side by side.
#[test]
fn the_cli_translates_publishes_and_clicks() {
    for row in TABLE
        .iter()
        .filter(|r| ["nav-basic", "scenes"].contains(&r.name))
    {
        let dir = fixture_dir(row.name);
        let out_dir = output_dir(row.name);
        let swf = out_dir.join("cli.swf");
        let out = cli(&[
            "publish".as_ref(),
            dir.join("xfl").as_os_str(),
            swf.as_os_str(),
            "--strict".as_ref(),
        ]);
        assert!(out.status.success(), "{}: {}", row.name, text(&out.stderr));
        let stderr = text(&out.stderr);
        assert!(
            stderr.contains("frame scripts translated to ActionScript 2"),
            "{stderr}"
        );
        let mut args: Vec<std::ffi::OsString> = vec![
            "render".into(),
            swf.clone().into(),
            out_dir.join("cli-png").into(),
            "--frames".into(),
            row.frames.to_string().into(),
            "--scale".into(),
            "0.25".into(),
        ];
        for c in clicks(&dir) {
            args.push("--click".into());
            args.push(format!("{}:{},{}", c.frame, c.x, c.y).into());
        }
        let refs: Vec<&std::ffi::OsStr> = args.iter().map(|a| a.as_os_str()).collect();
        let out = cli(&refs);
        let stdout = text(&out.stdout);
        assert!(out.status.success(), "{}: {}", row.name, text(&out.stderr));
        let got: Vec<String> = stdout
            .lines()
            .filter_map(|l| l.strip_prefix("log Trace: "))
            .map(str::to_owned)
            .collect();
        let expected = read_lines(&dir.join("expected-trace.txt"));
        assert_eq!(got, with_gaps(&expected, row.gaps), "{}", row.name);
    }

    // --strict: a script left out by the translation is an error.
    let dir = fixture_dir("unsupported");
    let xfl = dir.join("xfl");
    let swf = output_dir("unsupported").join("cli.swf");
    let publish = |strict: bool| {
        let mut args: Vec<&std::ffi::OsStr> =
            vec!["publish".as_ref(), xfl.as_os_str(), swf.as_os_str()];
        if strict {
            args.push("--strict".as_ref());
        }
        cli(&args)
    };
    let out = publish(false);
    assert!(out.status.success(), "{}", text(&out.stderr));
    assert!(text(&out.stderr).contains(
        "error: PublishSettings.xml: ActionScript 3: 2 of 4 frame scripts translated to \
         ActionScript 2; 2 are not published (see below)"
    ));
    let out = publish(true);
    assert_eq!(out.status.code(), Some(1), "{}", text(&out.stderr));

    // dump --as2: status, AS3 | AS2 and codes per line.
    let out = cli(&[
        "dump".as_ref(),
        xfl.as_os_str(),
        "--scripts".as_ref(),
        "--as2".as_ref(),
    ]);
    let stdout = text(&out.stdout);
    assert!(out.status.success(), "{}", text(&out.stderr));
    for wanted in [
        "translation: ActionScript 3: 2 of 4 frame scripts translated to ActionScript 2; 2 \
         are not published (see below)",
        "frame script, ActionScript 3 | ActionScript 2 (published):",
        "frame script, ActionScript 3 | ActionScript 2 (not published):",
        "frame script (not translated: ActionScript 3 does not run it):",
        "warning as3-approx-event, line 5, column 24: MouseEvent.MOUSE_UP becomes onRelease",
        "error as3-unknown-scene, line 4, column 16: there is no scene named 'Nowhere'",
    ] {
        assert!(stdout.contains(wanted), "{wanted:?} in\n{stdout}");
    }
    let row = |prefix: &str| {
        stdout
            .lines()
            .map(str::trim_start)
            .find(|l| l.starts_with(prefix))
            .unwrap_or_else(|| panic!("no row {prefix:?} in\n{stdout}"))
            .to_owned()
    };
    // A removed import: an empty AS2 line.
    let import = row("1 rewritten    | import flash.events.MouseEvent;");
    assert!(import.ends_with('|'), "{import}");
    let mouse_up = row("5 approximated | okBtn.addEventListener(MouseEvent.MOUSE_UP");
    assert!(
        mouse_up.ends_with(
            "| jazari.as3.Runtime.listen(this, okBtn, \"mouseUp\", released, \"released\");  \
             [as3-approx-event]"
        ),
        "{mouse_up}"
    );
    let scene = row("4 untranslated | gotoAndStop(1, \"Nowhere\");");
    assert!(scene.ends_with("[as3-unknown-scene]"), "{scene}");
}
