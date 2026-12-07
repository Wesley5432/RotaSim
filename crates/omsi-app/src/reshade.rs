//! RotaSim: ReShade support (https://reshade.me, Windows).
//!
//! ReShade is installed next to the game's executable as a stand-in for one of the system's
//! graphics libraries (`dxgi.dll` or `d3d12.dll` for DirectX 12, `d3d11.dll` for DirectX 11 -
//! which RotaSim reaches through ANGLE - `opengl32.dll` for OpenGL), with its `ReShade.ini`; for
//! Vulkan it is a layer the ReShade installer registers. When it is there the game:
//! - starts on the graphics API that library is for, where Settings → Graphics API is left on
//!   Auto (`api_for`);
//! - keeps frame generation off: ReShade's effects would run on the real frames only and the
//!   made-up frames between them would flicker without them;
//! - tells ReShade how its depth buffer is made (`with_depth_defaults`): RotaSim draws with a
//!   reversed depth (near is 1, far 0), which ReShade's depth effects (depth of field, ambient
//!   occlusion, fog) have to be told about or they see the world inside out.
//!
//! Its effects see the picture with the interface on it, as in any game; ReShade's own
//! "Generic Depth" add-on finds the depth buffer by itself (best with the render scale at 100 %
//! and no upscaler, so that the depth buffer is the window's size).

use std::path::{Path, PathBuf};
use std::sync::OnceLock;

/// The libraries ReShade stands in for, next to the game, and the graphics API each is for.
const PROXIES: &[(&str, &str)] = &[
    ("dxgi.dll", "dx12"),
    ("d3d12.dll", "dx12"),
    ("d3d11.dll", "angle"),
    ("opengl32.dll", "gl"),
];

/// ReShade found next to the game.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct ReShade {
    /// The library it was installed as (lower case), if any (none: a Vulkan layer).
    pub proxy: Option<String>,
    /// Its settings file.
    pub ini: PathBuf,
}

/// ReShade in folder `dir` (the game's): its `ReShade.ini`, written by its installer and by
/// ReShade itself, or one of the libraries it stands in for.
pub(crate) fn find_in(dir: &Path) -> Option<ReShade> {
    let ini = dir.join("ReShade.ini");
    let proxy = PROXIES
        .iter()
        .map(|(name, _)| *name)
        .find(|name| dir.join(name).is_file())
        .map(str::to_string);
    (ini.is_file() || proxy.is_some()).then_some(ReShade { proxy, ini })
}

/// ReShade next to the running game, looked for once.
pub(crate) fn found() -> Option<&'static ReShade> {
    static FOUND: OnceLock<Option<ReShade>> = OnceLock::new();
    FOUND
        .get_or_init(|| {
            if !cfg!(windows) {
                return None;
            }
            let r = find_in(&omsi_cfg::upscaler_files::program_dir());
            if let Some(r) = &r {
                log::info!(
                    "ReShade found ({}): frame generation stays off",
                    r.proxy.as_deref().unwrap_or("Vulkan layer")
                );
            }
            r
        })
        .as_ref()
}

/// Whether ReShade is installed next to the game.
pub(crate) fn present() -> bool {
    found().is_some()
}

/// The graphics API (as `graphics_api` names it) the library ReShade stands in for is for.
pub(crate) fn api_for(proxy: &str) -> Option<&'static str> {
    PROXIES
        .iter()
        .find(|(name, _)| name.eq_ignore_ascii_case(proxy))
        .map(|(_, api)| *api)
}

/// What ReShade's depth effects have to be told about RotaSim's depth buffer.
const DEPTH: &[(&str, &str)] = &[
    ("RESHADE_DEPTH_INPUT_IS_REVERSED", "1"),
    ("RESHADE_DEPTH_INPUT_IS_UPSIDE_DOWN", "0"),
    ("RESHADE_DEPTH_INPUT_IS_LOGARITHMIC", "0"),
];

/// `ini` (a `ReShade.ini`) with RotaSim's depth in its `[GENERAL]` section's
/// `PreprocessorDefinitions`, each only where the player has not set it already; None when
/// there is nothing to add.
pub(crate) fn with_depth_defaults(ini: &str) -> Option<String> {
    let mut lines: Vec<String> = ini.lines().map(str::to_string).collect();
    let general = lines
        .iter()
        .position(|l| l.trim().eq_ignore_ascii_case("[GENERAL]"));
    let section_end = |from: usize, lines: &[String]| {
        lines[from + 1..]
            .iter()
            .position(|l| l.trim_start().starts_with('['))
            .map_or(lines.len(), |k| from + 1 + k)
    };
    let key = |l: &str| {
        l.split_once('=')
            .is_some_and(|(k, _)| k.trim().eq_ignore_ascii_case("PreprocessorDefinitions"))
    };
    let (at, now) = match general {
        Some(g) => {
            let end = section_end(g, &lines);
            match (g + 1..end).find(|&k| key(&lines[k])) {
                Some(k) => {
                    let v = lines[k].split_once('=').map(|(_, v)| v.trim().to_string());
                    (Some(k), v.unwrap_or_default())
                }
                None => {
                    lines.insert(g + 1, String::new());
                    (Some(g + 1), String::new())
                }
            }
        }
        None => {
            if lines.last().is_some_and(|l| !l.trim().is_empty()) {
                lines.push(String::new());
            }
            lines.push("[GENERAL]".into());
            lines.push(String::new());
            (Some(lines.len() - 1), String::new())
        }
    };
    let mut defs: Vec<String> = now
        .split(',')
        .map(str::trim)
        .filter(|d| !d.is_empty())
        .map(str::to_string)
        .collect();
    let mut added = false;
    for (name, value) in DEPTH {
        let set = defs
            .iter()
            .any(|d| d.split('=').next().is_some_and(|n| n.trim() == *name));
        if !set {
            defs.push(format!("{name}={value}"));
            added = true;
        }
    }
    if !added {
        return None;
    }
    let at = at.expect("a line for the definitions");
    lines[at] = format!("PreprocessorDefinitions={}", defs.join(","));
    let mut out = lines.join("\n");
    out.push('\n');
    Some(out)
}

/// RotaSim's depth written into the `ReShade.ini` of ReShade found next to the game (once a
/// start; a file that cannot be read or written is left alone).
pub(crate) fn prepare() {
    let Some(r) = found() else { return };
    let text = std::fs::read_to_string(&r.ini).unwrap_or_default();
    if let Some(new) = with_depth_defaults(&text) {
        match std::fs::write(&r.ini, new) {
            Ok(()) => log::info!("ReShade: told {} of the reversed depth", r.ini.display()),
            Err(e) => log::warn!("ReShade: could not write {}: {e}", r.ini.display()),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reshade_is_found_by_its_settings_or_its_library() {
        let dir = std::env::temp_dir().join(format!("rotasim-reshade-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        assert_eq!(find_in(&dir), None);
        std::fs::write(dir.join("ReShade.ini"), "").unwrap();
        assert_eq!(find_in(&dir).unwrap().proxy, None, "a Vulkan layer");
        std::fs::write(dir.join("dxgi.dll"), "").unwrap();
        assert_eq!(find_in(&dir).unwrap().proxy.as_deref(), Some("dxgi.dll"));
        let _ = std::fs::remove_dir_all(&dir);
        assert_eq!(api_for("DXGI.dll"), Some("dx12"));
        assert_eq!(api_for("d3d11.dll"), Some("angle"));
        assert_eq!(api_for("opengl32.dll"), Some("gl"));
        assert_eq!(api_for("dinput8.dll"), None);
    }

    #[test]
    fn reshade_is_told_of_the_reversed_depth_once() {
        let fresh = with_depth_defaults("").unwrap();
        assert!(
            fresh.contains("[GENERAL]\nPreprocessorDefinitions=RESHADE_DEPTH_INPUT_IS_REVERSED=1,")
        );
        assert_eq!(with_depth_defaults(&fresh), None, "nothing more to add");
        // the player's own choices stay, ours go after them
        let theirs = "[INPUT]\nKeyOverlay=36\n\n[GENERAL]\nEffectSearchPaths=.\\\nPreprocessorDefinitions=RESHADE_DEPTH_INPUT_IS_REVERSED=0,MY=2\n\n[SCREENSHOT]\nX=1\n";
        let new = with_depth_defaults(theirs).unwrap();
        assert!(new.contains(
            "PreprocessorDefinitions=RESHADE_DEPTH_INPUT_IS_REVERSED=0,MY=2,RESHADE_DEPTH_INPUT_IS_UPSIDE_DOWN=0,RESHADE_DEPTH_INPUT_IS_LOGARITHMIC=0\n"
        ));
        assert!(new.contains("[INPUT]\nKeyOverlay=36") && new.contains("[SCREENSHOT]\nX=1"));
        assert!(new.contains("EffectSearchPaths=.\\"));
        // a [GENERAL] without the line gets it
        let bare = with_depth_defaults("[GENERAL]\nNoReloadOnInit=0\n").unwrap();
        assert!(
            bare.starts_with(
                "[GENERAL]\nPreprocessorDefinitions=RESHADE_DEPTH_INPUT_IS_REVERSED=1"
            )
        );
        assert!(bare.contains("NoReloadOnInit=0"));
    }
}
