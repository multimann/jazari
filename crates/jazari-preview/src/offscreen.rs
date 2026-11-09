//! Offscreen rendering on a private software device, for the CLI and golden
//! tests, and headless runs with no renderer at all for `trace()` capture.
//!
//! Both kinds of run can be given scripted mouse input ([`RunInput`]): clicks
//! at stage coordinates after a given frame, sent through Ruffle's player
//! events exactly as a real mouse would send them. Every run also records
//! the root timeline's current frame after each frame and click
//! ([`RunStep`]), so tests can follow navigation.

use std::any::Any;
use std::collections::BTreeMap;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::sync::Arc;
use std::sync::mpsc::{self, Receiver};

use ruffle_core::backend::locale::DeterministicLocaleBackend;
use ruffle_core::events::MouseButton;
use ruffle_core::limits::ExecutionLimit;
use ruffle_core::swf::{Point, Twips};
use ruffle_core::tag_utils::SwfMovieData;
use ruffle_core::{LoadBehavior, Player, PlayerBuilder, PlayerEvent};
use ruffle_render_wgpu::backend::WgpuRenderBackend;
use ruffle_render_wgpu::descriptors::Descriptors;
use ruffle_render_wgpu::target::TextureTarget;

use crate::device::create_software_descriptors;
use crate::error::panic_message;
use crate::output::{ChannelLog, RuffleCapture};
use crate::player::MOVIE_URL;
use crate::{LogLine, PlayerSettings, PreviewError, fonts};

/// What an offscreen run produced.
#[derive(Debug, Clone)]
pub struct OffscreenOutput {
    /// One image per requested frame, in the order the frames were given.
    /// Straight (not premultiplied) alpha.
    pub images: Vec<image::RgbaImage>,
    /// Everything the movie and Ruffle logged, in order: `trace()` output,
    /// AVM warnings and Ruffle's WARN-or-worse messages.
    pub log: Vec<LogLine>,
    /// Whether the AVM halted (script timeout or invalid bytecode).
    pub halted: bool,
    /// Every frame and injected click of the run, in order, with the root
    /// timeline's frame after it and where its log lines end.
    pub steps: Vec<RunStep>,
}

/// A mouse click injected into a run: the pointer moves to a stage point,
/// then the left button goes down and comes up there, as one single click
/// (never part of a double click).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Click {
    /// The 1-based frame the click comes after: the movie has run this many
    /// frames and shows frame `frame` (counted as rendered frames are, see
    /// [`OffscreenRenderer::render`]). The next frame runs after the click.
    pub frame: u32,
    /// Stage x in pixels: the movie's own coordinates, whatever the
    /// viewport size or render scale.
    pub x: f64,
    /// Stage y in pixels.
    pub y: f64,
}

/// Scripted input for a headless or offscreen run. Runs without input pass
/// [`RunInput::default()`].
#[derive(Debug, Clone, Default, PartialEq)]
pub struct RunInput {
    /// Clicks. Those after the same frame happen in the order given; the
    /// pointer stays where the last click left it.
    pub clicks: Vec<Click>,
}

/// What a [`RunStep`] did.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum StepKind {
    /// One frame ran (`Player::run_frame`).
    Frame,
    /// A click was injected.
    Click(Click),
}

/// One step of a run: a frame or an injected click.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct RunStep {
    /// Frames run so far, the frame of this step included (1-based).
    pub tick: u32,
    /// What happened.
    pub kind: StepKind,
    /// The root timeline's current frame (1-based) right after the step, or
    /// `None` while the movie has no root movie clip.
    pub root_frame: Option<u32>,
    /// The log lines this step produced end here: they are
    /// `log[previous step's log_end..log_end]` of the run's log.
    pub log_end: usize,
}

/// Renders SWF frames on its own software device: WARP on Windows, lavapipe
/// or llvmpipe on Linux. It never uses a hardware adapter. Create it once
/// and reuse it: the device and Ruffle's pipeline caches are shared by every
/// render.
pub struct OffscreenRenderer {
    descriptors: Arc<Descriptors>,
}

impl OffscreenRenderer {
    /// Creates the software device. Fails when no software adapter exists.
    pub fn new() -> anyhow::Result<Self> {
        Ok(Self {
            descriptors: Arc::new(create_software_descriptors()?),
        })
    }

    /// The software adapter in use.
    pub fn adapter_info(&self) -> wgpu::AdapterInfo {
        self.descriptors.adapter.get_info()
    }

    /// The device, for running a [`PreviewPlayer`](crate::PreviewPlayer)
    /// headless (tests).
    pub fn descriptors(&self) -> Arc<Descriptors> {
        Arc::clone(&self.descriptors)
    }

    /// Renders the 1-based `frames` of `swf` at `scale` (1 = the stage size
    /// in pixels) with the default [`PlayerSettings`].
    ///
    /// Frame N is what the movie shows after running N frames from the
    /// start (so scripts that jump around are followed, and a movie that
    /// stops keeps showing its last frame).
    pub fn render(
        &self,
        swf: &[u8],
        frames: &[u32],
        scale: f32,
    ) -> anyhow::Result<OffscreenOutput> {
        self.render_with(swf, frames, scale, &PlayerSettings::default())
    }

    /// Like [`render`](OffscreenRenderer::render), with explicit settings.
    pub fn render_with(
        &self,
        swf: &[u8],
        frames: &[u32],
        scale: f32,
        settings: &PlayerSettings,
    ) -> anyhow::Result<OffscreenOutput> {
        self.render_input(swf, frames, scale, settings, &RunInput::default())
    }

    /// Like [`render_with`](OffscreenRenderer::render_with), with scripted
    /// mouse input. The run lasts until the last requested frame; a click
    /// after a later frame (or after frame 0) is an error. A frame is
    /// captured before the clicks that come after it.
    pub fn render_input(
        &self,
        swf: &[u8],
        frames: &[u32],
        scale: f32,
        settings: &PlayerSettings,
        input: &RunInput,
    ) -> anyhow::Result<OffscreenOutput> {
        if frames.contains(&0) {
            return Err(PreviewError::FrameZero.into());
        }
        let last = frames.iter().copied().max().unwrap_or(0);
        let clicks = schedule(input, last)?;
        let movie = SwfMovieData::from_data(swf, MOVIE_URL.to_owned(), None, None)
            .map_err(|e| PreviewError::InvalidMovie(e.to_string()))?;
        let max = self.descriptors.limits.max_texture_dimension_2d.max(1);
        let scale = if scale.is_finite() && scale > 0.0 {
            scale
        } else {
            1.0
        };
        let size = |twips_px: f64| ((twips_px * f64::from(scale)).round() as u32).clamp(1, max);
        let (width, height) = (
            size(movie.width().to_pixels()),
            size(movie.height().to_pixels()),
        );

        let (sink, lines) = mpsc::channel();
        let capture = RuffleCapture::new(sink.clone());
        let descriptors = &self.descriptors;
        let mut log = Vec::new();
        let mut steps = Vec::new();
        let run = || -> Result<Vec<image::RgbaImage>, PreviewError> {
            let target = TextureTarget::new(&descriptors.device, (width, height))
                .map_err(|e| PreviewError::Renderer(e.to_string()))?;
            let renderer = WgpuRenderBackend::new(Arc::clone(descriptors), target)
                .map_err(|e| PreviewError::Renderer(e.to_string()))?;
            let player = PlayerBuilder::new()
                .with_renderer(renderer)
                .with_log(ChannelLog::new(sink.clone()))
                .with_locale(DeterministicLocaleBackend::default())
                .with_movie(movie)
                .with_viewport_dimensions(width, height, f64::from(scale))
                .with_quality(settings.quality)
                .with_player_version(settings.player_version)
                .with_load_behavior(LoadBehavior::Blocking)
                .with_max_execution_duration(settings.max_execution_duration)
                .build();
            let mut player = player.lock().map_err(|_| {
                PreviewError::Renderer("the player's mutex was poisoned".to_owned())
            })?;
            if settings.arabic_device_font {
                fonts::register_arabic(&mut player);
            }
            player.preload(&mut ExecutionLimit::none());
            let wanted: BTreeMap<u32, ()> = frames.iter().map(|f| (*f, ())).collect();
            let mut captured = BTreeMap::new();
            let mut session = Session {
                lines: &lines,
                log: &mut log,
                steps: &mut steps,
            };
            session.drive(&mut player, last, &clicks, |player, frame| {
                if wanted.contains_key(&frame) {
                    captured.insert(frame, capture_frame(player, frame)?);
                }
                Ok(())
            })?;
            frames
                .iter()
                .map(|f| {
                    captured
                        .get(f)
                        .cloned()
                        .ok_or(PreviewError::Capture { frame: *f })
                })
                .collect()
        };
        let images = capture
            .scope(|| catch_unwind(AssertUnwindSafe(run)))
            .unwrap_or_else(|payload| {
                Err(PreviewError::Panicked {
                    stage: "rendering offscreen",
                    message: panic_message(&*payload),
                })
            })?;
        drop(sink);
        log.extend(lines.try_iter());
        Ok(OffscreenOutput {
            images,
            log,
            halted: capture.halted(),
            steps,
        })
    }
}

/// Renders the current frame and reads it back.
fn capture_frame(player: &mut Player, frame: u32) -> Result<image::RgbaImage, PreviewError> {
    player.render();
    let renderer: &dyn Any = player.renderer();
    renderer
        .downcast_ref::<WgpuRenderBackend<TextureTarget>>()
        .and_then(WgpuRenderBackend::capture_frame)
        .ok_or(PreviewError::Capture { frame })
}

/// The clicks of `input` grouped by the frame they follow, checked against
/// a run of `last` frames.
fn schedule(input: &RunInput, last: u32) -> Result<BTreeMap<u32, Vec<Click>>, PreviewError> {
    let mut clicks: BTreeMap<u32, Vec<Click>> = BTreeMap::new();
    for click in &input.clicks {
        if click.frame == 0 {
            return Err(PreviewError::FrameZero);
        }
        if click.frame > last || !(click.x.is_finite() && click.y.is_finite()) {
            return Err(PreviewError::BadClick {
                frame: click.frame,
                x: click.x,
                y: click.y,
                last,
            });
        }
        clicks.entry(click.frame).or_default().push(*click);
    }
    Ok(clicks)
}

/// Where a run's log lines and steps go while it is driven.
struct Session<'r> {
    lines: &'r Receiver<LogLine>,
    log: &'r mut Vec<LogLine>,
    steps: &'r mut Vec<RunStep>,
}

impl Session<'_> {
    /// Runs `last` frames, calling `after_frame` after each one (before its
    /// clicks), injecting the scheduled clicks and recording every step.
    fn drive(
        &mut self,
        player: &mut Player,
        last: u32,
        clicks: &BTreeMap<u32, Vec<Click>>,
        mut after_frame: impl FnMut(&mut Player, u32) -> Result<(), PreviewError>,
    ) -> Result<(), PreviewError> {
        for tick in 1..=last {
            player.run_frame();
            after_frame(player, tick)?;
            self.record(player, tick, StepKind::Frame);
            for click in clicks.get(&tick).into_iter().flatten() {
                inject_click(player, click);
                self.record(player, tick, StepKind::Click(*click));
            }
        }
        Ok(())
    }

    fn record(&mut self, player: &Player, tick: u32, kind: StepKind) {
        // Ruffle logs synchronously, so what is in the channel now belongs
        // to this step.
        self.log.extend(self.lines.try_iter());
        self.steps.push(RunStep {
            tick,
            kind,
            root_frame: player.current_frame().map(u32::from),
            log_end: self.log.len(),
        });
    }
}

/// Sends a click at a stage point: move, left button down, left button up,
/// in viewport pixels computed through the stage's view matrix. The click
/// index is fixed at 0, so Ruffle's wall-clock double-click detection never
/// joins two injected clicks.
fn inject_click(player: &mut Player, click: &Click) {
    let (x, y) = player.mutate_with_update_context(|context| {
        let viewport = context.stage.view_matrix() * Point::from_pixels(click.x, click.y);
        (Twips::to_pixels(viewport.x), Twips::to_pixels(viewport.y))
    });
    player.handle_event(PlayerEvent::MouseMove { x, y });
    player.handle_event(PlayerEvent::MouseDown {
        x,
        y,
        button: MouseButton::Left,
        index: Some(0),
    });
    player.handle_event(PlayerEvent::MouseUp {
        x,
        y,
        button: MouseButton::Left,
    });
}

/// Renders the 1-based `frames` of `swf` at `scale` on a new software device
/// (see [`OffscreenRenderer::render`]). Prefer an [`OffscreenRenderer`] when
/// rendering more than one movie.
pub fn render_offscreen(
    swf: &[u8],
    frames: &[u32],
    scale: f32,
) -> anyhow::Result<Vec<image::RgbaImage>> {
    Ok(OffscreenRenderer::new()?.render(swf, frames, scale)?.images)
}

/// Runs `frames` frames of `swf` with Ruffle's null renderer (no wgpu device
/// at all) and returns what was logged: `trace()` output, AVM warnings and
/// Ruffle's WARN-or-worse messages.
pub fn run_headless(swf: &[u8], frames: u32) -> anyhow::Result<Vec<LogLine>> {
    Ok(run_headless_with(swf, frames, &RunInput::default())?.log)
}

/// What a headless run produced.
#[derive(Debug, Clone)]
pub struct HeadlessOutput {
    /// Everything the movie and Ruffle logged, in order (see
    /// [`run_headless`]).
    pub log: Vec<LogLine>,
    /// Every frame and injected click of the run, in order (see
    /// [`RunStep`]).
    pub steps: Vec<RunStep>,
    /// Whether the AVM halted (script timeout or invalid bytecode).
    pub halted: bool,
}

/// Runs `frames` frames of `swf` with Ruffle's null renderer and the
/// scripted `input`. The viewport is the stage at 100%. A click after frame
/// 0 or after the last frame is an error. The injected input never depends
/// on the wall clock (see [`Click`]), so a run repeats exactly unless the
/// movie itself reads the clock (`getTimer()`, `Date`).
pub fn run_headless_with(
    swf: &[u8],
    frames: u32,
    input: &RunInput,
) -> anyhow::Result<HeadlessOutput> {
    let settings = PlayerSettings::default();
    let clicks = schedule(input, frames)?;
    let movie = SwfMovieData::from_data(swf, MOVIE_URL.to_owned(), None, None)
        .map_err(|e| PreviewError::InvalidMovie(e.to_string()))?;
    let size = |px: f64| (px.round() as u32).max(1);
    let (width, height) = (
        size(movie.width().to_pixels()),
        size(movie.height().to_pixels()),
    );
    let (sink, lines) = mpsc::channel();
    let capture = RuffleCapture::new(sink.clone());
    let mut log = Vec::new();
    let mut steps = Vec::new();
    let run = || -> Result<(), PreviewError> {
        let player = PlayerBuilder::new()
            .with_log(ChannelLog::new(sink.clone()))
            .with_locale(DeterministicLocaleBackend::default())
            .with_movie(movie)
            .with_viewport_dimensions(width, height, 1.0)
            .with_player_version(settings.player_version)
            .with_load_behavior(LoadBehavior::Blocking)
            .with_max_execution_duration(settings.max_execution_duration)
            .build();
        let mut player = player
            .lock()
            .map_err(|_| PreviewError::Renderer("the player's mutex was poisoned".to_owned()))?;
        player.preload(&mut ExecutionLimit::none());
        let mut session = Session {
            lines: &lines,
            log: &mut log,
            steps: &mut steps,
        };
        session.drive(&mut player, frames, &clicks, |_, _| Ok(()))
    };
    capture
        .scope(|| catch_unwind(AssertUnwindSafe(run)))
        .unwrap_or_else(|payload| {
            Err(PreviewError::Panicked {
                stage: "running headless",
                message: panic_message(&*payload),
            })
        })?;
    drop(sink);
    log.extend(lines.try_iter());
    Ok(HeadlessOutput {
        log,
        steps,
        halted: capture.halted(),
    })
}
