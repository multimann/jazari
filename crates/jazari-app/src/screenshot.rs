//! `--screenshot`: once the window has been idle for a while (no document
//! being opened, nothing published, no dialog), capture it with eframe's
//! screenshot command, save a PNG and optionally close the app.
//!
//! While it waits, it asks for a repaint only when the idle time would be
//! up (or now and then while the workspace is busy; finished jobs repaint by
//! themselves). A full repaint is expensive on a software adapter, so a
//! fixed fast repaint loop would load the machine during automatic checks.

use std::path::PathBuf;
use std::time::{Duration, Instant};

use eframe::egui;

use crate::png;

/// Longest wait for the window to settle before capturing anyway.
const SETTLE_TIMEOUT: Duration = Duration::from_secs(180);
/// Longest wait for eframe to deliver the screenshot.
const DELIVERY_TIMEOUT: Duration = Duration::from_secs(20);
/// How often to look again while the workspace is busy.
const BUSY_POLL: Duration = Duration::from_millis(500);
/// How often to look for the delivered screenshot.
const DELIVERY_POLL: Duration = Duration::from_millis(100);

enum State {
    Waiting,
    Requested(Instant),
    Done,
}

/// The pending screenshot.
pub struct Screenshot {
    path: PathBuf,
    quit: bool,
    settle: Duration,
    started: Instant,
    idle_since: Option<Instant>,
    state: State,
}

impl Screenshot {
    /// A screenshot to `path` after `settle` of idle time.
    pub fn new(path: PathBuf, quit: bool, settle: Duration) -> Self {
        Self {
            path,
            quit,
            settle,
            started: Instant::now(),
            idle_since: None,
            state: State::Waiting,
        }
    }

    /// Advances; call once per frame. Returns a message for the Output
    /// panel when the screenshot was saved or failed.
    pub fn update(&mut self, ctx: &egui::Context, busy: bool) -> Option<Result<String, String>> {
        let now = Instant::now();
        let mut wait = DELIVERY_POLL;
        match self.state {
            State::Done => return None,
            State::Waiting => {
                if busy {
                    self.idle_since = None;
                }
                let left = settle_left(
                    now,
                    self.started,
                    (!busy).then(|| *self.idle_since.get_or_insert(now)),
                    self.settle,
                );
                if left.is_zero() {
                    ctx.send_viewport_cmd(egui::ViewportCommand::Screenshot(Default::default()));
                    self.state = State::Requested(now);
                } else {
                    wait = if busy { left.min(BUSY_POLL) } else { left };
                }
            }
            State::Requested(at) => {
                let image = ctx.input(|i| {
                    i.events.iter().find_map(|e| match e {
                        egui::Event::Screenshot { image, .. } => Some(image.clone()),
                        _ => None,
                    })
                });
                if let Some(image) = image {
                    self.state = State::Done;
                    let result = self.save(&image);
                    self.finish(ctx);
                    return Some(result);
                }
                if now.duration_since(at) >= DELIVERY_TIMEOUT {
                    self.state = State::Done;
                    self.finish(ctx);
                    return Some(Err(tr!("screenshot.timeout").to_owned()));
                }
            }
        }
        ctx.request_repaint_after(wait);
        None
    }

    fn save(&self, image: &egui::ColorImage) -> Result<String, String> {
        let [w, h] = image.size;
        let rgba: Vec<u8> = image
            .pixels
            .iter()
            .flat_map(|c| c.to_srgba_unmultiplied())
            .collect();
        let bytes = png::encode_rgba(w, h, &rgba).map_err(|e| e.to_string())?;
        if let Some(dir) = self.path.parent().filter(|d| !d.as_os_str().is_empty()) {
            std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
        }
        std::fs::write(&self.path, bytes).map_err(|e| {
            tr!(
                "screenshot.write_failed",
                path = self.path.display(),
                error = e
            )
        })?;
        Ok(tr!(
            "screenshot.saved",
            path = self.path.display(),
            width = w,
            height = h
        ))
    }

    fn finish(&self, ctx: &egui::Context) {
        if self.quit {
            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
        }
    }
}

/// How long until the screenshot is due: `settle` after `idle_since` (when
/// idle), and never later than [`SETTLE_TIMEOUT`] after `started`. Zero
/// when it is due now.
fn settle_left(
    now: Instant,
    started: Instant,
    idle_since: Option<Instant>,
    settle: Duration,
) -> Duration {
    let timeout = (started + SETTLE_TIMEOUT).saturating_duration_since(now);
    match idle_since {
        Some(since) => timeout.min((since + settle).saturating_duration_since(now)),
        None => timeout,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_screenshot_waits_for_the_settle_time_or_the_timeout() {
        let t0 = Instant::now();
        let s = Duration::from_secs(2);
        let at = |secs: u64| t0 + Duration::from_secs(secs);
        // Busy: only the overall timeout counts.
        assert_eq!(
            settle_left(at(10), t0, None, s),
            SETTLE_TIMEOUT - Duration::from_secs(10)
        );
        // Idle since 5 s: due at 7 s.
        assert_eq!(
            settle_left(at(6), t0, Some(at(5)), s),
            Duration::from_secs(1)
        );
        assert!(settle_left(at(7), t0, Some(at(5)), s).is_zero());
        // The timeout wins over a long settle time.
        let long = Duration::from_secs(1000);
        assert!(settle_left(t0 + SETTLE_TIMEOUT, t0, Some(at(5)), long).is_zero());
    }
}
