//! RotaSim's data folder (`~/.rotasim`) at the first start: what is taken over from
//! openOMSI's (`~/.openomsi`), the project RotaSim is a fork of.

use std::path::Path;

use crate::{DATA_DIR, drop_unusable_home};

/// The data folder of openOMSI, the project RotaSim is a fork of. A first start of RotaSim
/// takes the player's settings over from it; openOMSI's folder itself is only read, so both
/// programs can stay installed side by side.
pub const OPENOMSI_DATA_DIR: &str = ".openomsi";

/// What a first start copies from openOMSI's data folder: the settings, the launcher's
/// choices, mirror positions, radio stations, servers, own key files and career history. Not
/// the caches, downloaded tools, crash records or LAN session files (made again as needed).
/// The reduced renderer that worked on each graphics chip (`gpu-fallback.cfg`) too: a phone
/// whose driver needed the basic pipelines starts with them at once (a second build of
/// every shader at the first start took long enough for Android to close the app).
const OPENOMSI_TAKEN_OVER: &[&str] = &[
    "settings.cfg",
    "gpu-fallback.cfg",
    "launcher.json",
    "launcher-duty.json",
    "mirrors.cfg",
    "radio.cfg",
    "servers.json",
    "favorites.json",
    "sessions",
    "Inputs",
];

/// Set up the data folder at the first start, once (first thing at the start of every
/// program; an unusable `HOME` is dropped here, see [`drop_unusable_home`]):
/// * the data of a version from before openOMSI had its name (`~/.omsi-rewrite`) is moved;
/// * openOMSI's data (`~/.openomsi`, `~/.openomsi-root`) is copied, so that RotaSim starts
///   with the player's settings, OMSI 2 folder and career instead of asking again.
pub fn migrate_legacy_data_dir() {
    drop_unusable_home();
    let Some(home) = std::env::var_os("HOME")
        .or_else(|| std::env::var_os("USERPROFILE"))
        .map(std::path::PathBuf::from)
    else {
        return;
    };
    migrate_data_dir_in(&home);
}

pub(crate) fn migrate_data_dir_in(home: &Path) {
    let new_dir = home.join(DATA_DIR);
    let new_root = home.join(format!("{DATA_DIR}-root"));
    let old_dir = home.join(OPENOMSI_DATA_DIR);
    let old_root = home.join(format!("{OPENOMSI_DATA_DIR}-root"));
    // the oldest name: moved, as openOMSI did (only where openOMSI never ran)
    if !old_dir.exists() {
        for (old, new) in [
            (".omsi-rewrite", &new_dir),
            (".omsi-rewrite-root", &new_root),
        ] {
            let old = home.join(old);
            if old.exists() && !new.exists() {
                let _ = std::fs::rename(&old, new);
            }
        }
    }
    // openOMSI's: copied, never moved
    if old_root.is_file() && !new_root.exists() {
        let _ = std::fs::copy(&old_root, &new_root);
    }
    // (an empty folder counts as none: on Windows `drop_unusable_home` may just have made it)
    let fresh = std::fs::read_dir(&new_dir).map_or(true, |mut d| d.next().is_none());
    if old_dir.is_dir() && fresh && std::fs::create_dir_all(&new_dir).is_ok() {
        for name in OPENOMSI_TAKEN_OVER {
            let (from, to) = (old_dir.join(name), new_dir.join(name));
            if from.is_file() {
                let _ = std::fs::copy(&from, &to);
            } else if from.is_dir() {
                let _ = copy_files_of(&from, &to);
            }
        }
    }
}

/// Copy the files directly in `from` into `to` (not its subfolders).
fn copy_files_of(from: &Path, to: &Path) -> std::io::Result<()> {
    std::fs::create_dir_all(to)?;
    for e in std::fs::read_dir(from)?.flatten() {
        if e.file_type().is_ok_and(|t| t.is_file()) {
            std::fs::copy(e.path(), to.join(e.file_name()))?;
        }
    }
    Ok(())
}
