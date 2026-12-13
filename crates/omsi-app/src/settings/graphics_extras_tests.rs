//! Settings tests brought with openOMSI 0.3.60 (frente 2), apart from `tests.rs`, which is
//! at its size budget.

/// The arrows' view staying where it was turned (#3007) is off at first and kept through the
/// game's and the launcher's files.
#[test]
fn the_arrows_view_staying_is_off_at_first_and_kept() {
    assert!(!super::Settings::default().arrow_look_stays);
    let s = super::Settings::from_text("arrow_look_stays=1\n");
    assert!(s.arrow_look_stays);
    assert!(super::Settings::from_text(&s.to_text()).arrow_look_stays);
    let mut launcher = omsi_launcher_lib::settings_from_text(None);
    assert_eq!(launcher["arrow_look_stays"], false);
    launcher["arrow_look_stays"] = serde_json::json!(true);
    let text = omsi_launcher_lib::settings_to_text(&launcher, None);
    assert!(super::Settings::from_text(&text).arrow_look_stays);
}

/// The mirror panels following the indicators (#3292) are off at first and kept through the
/// game's and the launcher's files.
#[test]
fn the_mirror_panels_following_the_indicators_is_off_at_first_and_kept() {
    assert!(!super::Settings::default().mirror_hud_blinkers);
    let s = super::Settings::from_text("mirror_hud_blinkers=1\n");
    assert!(s.mirror_hud_blinkers);
    assert!(super::Settings::from_text(&s.to_text()).mirror_hud_blinkers);
    let mut launcher = omsi_launcher_lib::settings_from_text(None);
    assert_eq!(launcher["mirror_hud_blinkers"], false);
    launcher["mirror_hud_blinkers"] = serde_json::json!(true);
    let text = omsi_launcher_lib::settings_to_text(&launcher, None);
    assert!(super::Settings::from_text(&text).mirror_hud_blinkers);
}
