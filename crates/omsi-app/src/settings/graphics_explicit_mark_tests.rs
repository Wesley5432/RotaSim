//! The player's graphics mark (frente 3): saved by the game, read back as it was.

use super::Settings;

/// The mark goes into the file and comes back as saved: a chip's first preset stays the
/// chip's after a save and reload, a choice made on the graphics page stays the player's.
/// A file without the line (an old one) keeps the old rule: graphics lines are the
/// player's word. The launcher's save marks its graphics as the player's.
#[test]
fn the_graphics_mark_is_saved_and_read_back() {
    let chip = Settings::default();
    assert!(!chip.graphics_explicit);
    assert!(chip.to_text().contains("graphics_explicit=0"));
    assert!(!Settings::from_text(&chip.to_text()).graphics_explicit);
    let player = Settings {
        msaa: 4,
        graphics_explicit: true,
        ..Default::default()
    };
    let back = Settings::from_text(&player.to_text());
    assert!(back.graphics_explicit);
    assert_eq!(back, player);
    assert!(Settings::from_text("version=6\nmsaa=4\n").graphics_explicit);
    assert!(!Settings::from_text("version=6\n").graphics_explicit);
    // the last line wins, as for every key
    assert!(
        Settings::from_text("msaa=4\ngraphics_explicit=0\ngraphics_explicit=1\n").graphics_explicit
    );
    let launcher = omsi_launcher_lib::settings_to_text(
        &omsi_launcher_lib::settings_from_text(Some(&chip.to_text())),
        Some(&chip.to_text()),
    );
    assert!(Settings::from_text(&launcher).graphics_explicit);
    assert_eq!(launcher.matches("graphics_explicit=").count(), 1);
}
