//! RotaSim: graphics settings that lost the graphics device in two drives are not used
//! again as they are.
//!
//! A lost device (the driver reset the card: it ran out of memory, or a frame took it too
//! long) starts the game again at once with lighter graphics for that drive
//! (`App::restart_after_device_loss`, `OMSI_SAFE_GPU`), and the next start went back to the
//! settings that lost it: on an old card or the processor's graphics the next drive was lost
//! the same way. The losses are counted per graphics settings (`gpu-lost.cfg` in the data
//! folder: `<losses>|<settings>`); from the second loss with the same settings every start
//! draws lighter, as the restart does, until a graphics setting is changed (then they count
//! from nothing again). OMSI_FULL_GPU=1 keeps the settings as they are.

use std::path::PathBuf;

/// Losses with the same graphics settings from which every start draws lighter.
const LOSSES: u32 = 2;

/// The graphics settings the last read of the settings file had (before anything was made
/// lighter), and whether they lost the device often enough to be drawn lighter.
static NOTED: parking_lot::Mutex<Option<(String, bool)>> = parking_lot::Mutex::new(None);

fn path() -> Option<PathBuf> {
    let home = std::env::var_os("HOME").or_else(|| std::env::var_os("USERPROFILE"))?;
    Some(
        PathBuf::from(home)
            .join(omsi_cfg::DATA_DIR)
            .join("gpu-lost.cfg"),
    )
}

/// The losses `mark` (the file's text) counts for `settings`: none when it was written for
/// other settings.
fn losses_in(mark: &str, settings: &str) -> u32 {
    mark.lines()
        .next()
        .and_then(|l| l.split_once('|'))
        .filter(|(_, s)| *s == settings)
        .and_then(|(n, _)| n.trim().parse().ok())
        .unwrap_or(0)
}

/// The file's text after one more loss with `settings`.
fn after_loss(mark: &str, settings: &str) -> String {
    format!(
        "{}|{settings}\n",
        losses_in(mark, settings).saturating_add(1)
    )
}

fn drawn_lighter(mark: &str, settings: &str) -> bool {
    losses_in(mark, settings) >= LOSSES && !omsi_cfg::flags::OMSI_FULL_GPU.is_set()
}

/// The graphics settings a loss is counted against: what makes the card's work heavier.
pub(crate) fn fingerprint(s: &crate::settings::Settings) -> String {
    format!(
        "{}|api {}|msaa {}|af {}|ssao {}|shadows {} {}|mirrors {}|scale {}|upscaler {} {}|framegen {}|rt {} {}|lights {} {}|clouds {}|glow {}|fog {}",
        s.graphics,
        s.graphics_api,
        s.msaa,
        s.anisotropy,
        s.ssao_on() as u8,
        s.shadows as u8,
        s.shadow_size,
        s.mirror_size,
        s.render_scale_text(),
        s.upscaler,
        s.fsr_quality,
        s.frame_generation,
        s.ray_tracing_on as u8,
        s.rt_gi as u8,
        s.light_shadows,
        s.lamp_shadows as u8,
        s.cloud_shadows as u8,
        s.light_glow as u8,
        s.volumetric_fog as u8,
    )
    .replace(['\n', '\r'], " ")
}

/// The settings file was read (`Settings::load`): `settings` are its graphics settings as
/// they are. True when they lost the device often enough to be drawn lighter.
pub(crate) fn note(settings: &str) -> bool {
    let mark = path()
        .and_then(|p| std::fs::read_to_string(p).ok())
        .unwrap_or_default();
    let lighter = drawn_lighter(&mark, settings);
    let mut noted = NOTED.lock();
    if lighter && noted.as_ref().is_none_or(|n| !n.1) {
        log::warn!(
            "graphics: these graphics settings lost the graphics device in {} drives - lighter graphics until one of them is changed (OMSI_FULL_GPU=1 keeps them)",
            losses_in(&mark, settings)
        );
    }
    *noted = Some((settings.to_string(), lighter));
    lighter
}

/// The graphics device was lost: one more loss for the settings the file has.
pub(crate) fn record_loss() {
    if NOTED.lock().is_none() {
        let _ = crate::settings::Settings::load();
    }
    let Some(settings) = NOTED.lock().as_ref().map(|n| n.0.clone()) else {
        return;
    };
    let Some(p) = path() else { return };
    let mark = std::fs::read_to_string(&p).unwrap_or_default();
    if let Some(d) = p.parent() {
        let _ = std::fs::create_dir_all(d);
    }
    let _ = std::fs::write(&p, after_loss(&mark, &settings));
}

/// Whether this start draws lighter because the settings lost the device before (not the
/// restart right after a loss, which `OMSI_SAFE_GPU` tells).
pub(crate) fn remembered() -> bool {
    if NOTED.lock().is_none() {
        let _ = crate::settings::Settings::load();
    }
    NOTED.lock().as_ref().is_some_and(|n| n.1)
}

/// How much lighter the graphics are drawn in this run: the restarts after a lost device
/// (`OMSI_SAFE_GPU=<n>`), else 1 where these settings lost it before, else none.
pub(crate) fn safe_level() -> Option<u32> {
    omsi_cfg::flags::OMSI_SAFE_GPU
        .parse::<u32>()
        .filter(|n| *n > 0)
        .or_else(|| remembered().then_some(1))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn losses_are_counted_for_the_same_settings_only() {
        let a = "enhanced|4|true";
        let b = "vanilla_plus|2|false";
        assert_eq!(losses_in("", a), 0);
        let once = after_loss("", a);
        assert_eq!(once, "1|enhanced|4|true\n");
        assert_eq!(losses_in(&once, a), 1);
        assert!(!drawn_lighter(&once, a));
        let twice = after_loss(&once, a);
        assert_eq!(losses_in(&twice, a), 2);
        assert!(drawn_lighter(&twice, a));
        // another setting: nothing remembered, and a loss with it counts from one
        assert_eq!(losses_in(&twice, b), 0);
        assert!(!drawn_lighter(&twice, b));
        assert_eq!(after_loss(&twice, b), "1|vanilla_plus|2|false\n");
        // a file written by hand or cut short counts nothing
        assert_eq!(losses_in("x|enhanced|4|true", a), 0);
        assert_eq!(losses_in("\n2|enhanced|4|true", a), 0);
    }
}
