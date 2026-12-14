//! The loading bar's controller for the starts that have no scene to draw yet
//! (shaders, graphics rebuilds, session preparation): RotaSim's own bar
//! (`omsi_render::LoadingBar`) presented through wgpu, with the phase and the
//! measured progress the caller reports.
//!
//! There is deliberately no software ("native") presenter: drawing into the
//! Android native window with softbuffer before wgpu opens its surface can
//! leave the CPU producer connected after it is dropped, and starting a drive
//! then fails with `ERROR_NATIVE_WINDOW_IN_USE_KHR` and returns the player to
//! the launcher (openOMSI 0.3.60 on a Mali-G57 MC2, fixed there in 0.3.60a by
//! letting wgpu own the window from its first frame). Here wgpu owns the
//! window on every platform, so that failure cannot happen; the map's own
//! loading screen (picture, tips, live scene) is `ui::loading_new`, drawn
//! once a renderer and a scene exist.

use std::path::PathBuf;
use std::time::{Duration, Instant};

/// How often the bar is presented at most (30 pictures a second).
pub(crate) const FRAME_INTERVAL: Duration = Duration::from_nanos(33_333_334);

/// What the start is doing, as the caller reports it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Phase {
    Bootstrap,
    Shaders,
    Map,
    Session,
    Graphics,
    Room,
}

/// How far the current phase has got.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Progress {
    Indeterminate,
    Measured { done: u32, total: u32 },
}

impl Progress {
    pub(crate) fn count(done: usize, total: usize) -> Self {
        let total = total.min(u32::MAX as usize) as u32;
        match total {
            0 => Self::Indeterminate,
            _ => Self::Measured {
                done: done.min(total as usize) as u32,
                total,
            },
        }
    }

    fn fraction(self) -> Option<f32> {
        match self {
            Self::Indeterminate => None,
            Self::Measured { done, total } => Some(done as f32 / total.max(1) as f32),
        }
    }
}

struct Active {
    phase: Phase,
    status: String,
    detail: String,
    progress: Progress,
    since: Instant,
}

#[derive(Default)]
pub(crate) struct LoadingScreenController {
    active: Option<Active>,
    bar: Option<Option<omsi_render::LoadingBar>>,
    backend: Option<wgpu::Backend>,
    last_present: Option<Instant>,
    last_shown: bool,
    // Kept for the callers' shape (the upstream controller reads backgrounds
    // and tips from there); RotaSim's bar needs neither.
    _user_dir: Option<PathBuf>,
    _tip_translator: Option<fn(&str) -> String>,
}

impl LoadingScreenController {
    pub(crate) fn new(user_dir: Option<PathBuf>) -> Self {
        Self {
            _user_dir: user_dir,
            ..Self::default()
        }
    }

    pub(crate) fn with_tip_translator(mut self, translate: fn(&str) -> String) -> Self {
        self._tip_translator = Some(translate);
        self
    }

    pub(crate) fn update(
        &mut self,
        phase: Phase,
        status: impl Into<String>,
        detail: impl Into<String>,
        progress: Progress,
    ) {
        let (status, detail) = (status.into(), detail.into());
        match &mut self.active {
            Some(active) if active.phase == phase => {
                active.status = status;
                active.detail = detail;
                active.progress = progress;
            }
            _ => {
                log::debug!("loading: {phase:?} {status} ({detail})");
                self.active = Some(Active {
                    phase,
                    status,
                    detail,
                    progress,
                    since: Instant::now(),
                });
            }
        }
    }

    pub(crate) fn needs_backend(&self) -> bool {
        self.active.is_some() && self.backend.is_none()
    }

    pub(crate) fn set_backend(&mut self, backend: wgpu::Backend) {
        self.backend = Some(backend);
    }

    /// When the loading screen wants its next picture: at once for a screen just shown,
    /// then one [`FRAME_INTERVAL`] after the last; `None` when no load is on screen.
    pub(crate) fn next_frame(&self) -> Option<Instant> {
        self.active.as_ref().map(|active| {
            self.last_present
                .map_or(active.since, |last| last + FRAME_INTERVAL)
        })
    }

    pub(crate) fn finish(&mut self) {
        self.active = None;
        self.last_present = None;
        self.last_shown = false;
    }

    /// No software presenter exists (see the module note): wgpu presents.
    pub(crate) fn start_native(&mut self, _window: std::sync::Arc<winit::window::Window>) -> bool {
        false
    }

    pub(crate) fn present_native(&mut self, _window: &winit::window::Window) -> bool {
        false
    }

    pub(crate) fn release_native(&mut self) {}

    /// The surface was remade (another format, another window): the bar's
    /// pipeline is made again on the next present.
    pub(crate) fn reset_presenter(&mut self) {
        self.bar = None;
        self.last_present = None;
    }

    pub(crate) fn save_screenshot(&self, path: &std::path::Path) {
        log::warn!(
            "input script: the loading bar cannot be written to {}",
            path.display()
        );
    }

    /// One picture of the bar into `surface`, shown. False when the window
    /// gave no picture to draw into (hidden, covered, being resized); a call
    /// inside [`FRAME_INTERVAL`] of the last picture reports that one's fate
    /// without drawing again.
    pub(crate) fn present(
        &mut self,
        surface: &mut omsi_render::SurfaceState<'_>,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        format: wgpu::TextureFormat,
        window: &winit::window::Window,
    ) -> bool {
        if self
            .last_present
            .is_some_and(|t| t.elapsed() < FRAME_INTERVAL)
        {
            return self.last_shown;
        }
        let (secs, progress) = match &self.active {
            Some(active) => {
                let secs = active.since.elapsed().as_secs_f32();
                // (about 8 s on a desktop, half a minute on a phone's first start)
                let expected = if cfg!(target_os = "android") {
                    30.0
                } else {
                    10.0
                };
                let progress = active
                    .progress
                    .fraction()
                    .unwrap_or_else(|| omsi_render::LoadingBar::progress(secs, expected));
                (secs, progress.clamp(0.0, 1.0))
            }
            None => (0.0, 0.0),
        };
        let bar = self.bar.get_or_insert_with(|| {
            omsi_render::catch(|| omsi_render::LoadingBar::new(device, format))
        });
        let shown = match bar.as_ref() {
            Some(bar) => present_bar(surface, device, queue, window, bar, secs, progress),
            None => crate::startup::present_clear(
                surface,
                device,
                queue,
                window,
                wgpu::Color {
                    r: 0.006,
                    g: 0.006,
                    b: 0.006,
                    a: 1.0,
                },
            ),
        };
        self.last_present = Some(Instant::now());
        self.last_shown = shown;
        shown
    }
}

fn present_bar(
    surface: &mut omsi_render::SurfaceState<'_>,
    device: &wgpu::Device,
    queue: &wgpu::Queue,
    window: &winit::window::Window,
    bar: &omsi_render::LoadingBar,
    secs: f32,
    progress: f32,
) -> bool {
    let frame = match surface.acquire() {
        omsi_render::Acquired::Success(f) | omsi_render::Acquired::Suboptimal(f) => f,
        omsi_render::Acquired::Outdated | omsi_render::Acquired::Lost => {
            let size = crate::platform::surface_size(window);
            surface.resize_on(device, size.width, size.height);
            return false;
        }
        _ => return false,
    };
    let view = frame.texture.create_view(&Default::default());
    let size = (frame.texture.width(), frame.texture.height());
    let mut enc = device.create_command_encoder(&wgpu::CommandEncoderDescriptor {
        label: Some("loading bar"),
    });
    bar.draw(queue, &mut enc, &view, size, secs, progress);
    queue.submit([enc.finish()]);
    window.pre_present_notify();
    surface.present(device, queue, frame);
    true
}

#[cfg(test)]
mod tests {
    use super::{Phase, Progress};

    #[test]
    fn a_count_of_nothing_is_indeterminate_and_never_past_the_end() {
        assert_eq!(Progress::count(0, 0), Progress::Indeterminate);
        assert_eq!(
            Progress::count(7, 5),
            Progress::Measured { done: 5, total: 5 }
        );
        assert_eq!(Progress::count(1, 4).fraction(), Some(0.25));
        assert_eq!(Progress::Indeterminate.fraction(), None);
        let _ = Phase::Bootstrap;
    }
}
