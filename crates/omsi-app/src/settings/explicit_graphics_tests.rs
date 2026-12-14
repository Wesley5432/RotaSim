//! The player's explicit graphics choices kept through migrations, presets and fallbacks
//! (frente 5), apart from `tests.rs`, which is at its size budget.

use super::super::Settings;

/// The explicit-choice rule for an old config: a graphics line present in the
/// file is the player's word (hand-set, preset, or launcher-written cannot be
/// told apart), so in doubt the saved value is preserved; a value with no line
/// is a default the tier may cap. Aliases count, the last duplicate wins, and
/// even a malformed line preserves (the value falls back, the mark stands).
#[test]
fn an_old_configs_saved_graphics_are_the_players_word() {
    use omsi_render::ExplicitGraphics as E;
    let old = Settings::from_text(
        "version=5\nmsaa=4\naf=16\nambient_occlusion=1\nshadow_size=4096\npuddles=high\nrt=1\n",
    );
    assert_eq!((old.msaa, old.anisotropy, old.shadow_size), (4, 16, 4096));
    assert_eq!(old.ssao, "on", "the old boolean's 1 stays on");
    for bit in [
        E::MSAA,
        E::ANISOTROPY,
        E::SSAO,
        E::SHADOW_SIZE,
        E::PUDDLE_REFLECTIONS,
        E::RAY_TRACING,
    ] {
        assert!(old.explicit_graphics.has(bit), "bit {bit}");
    }
    // no line, no mark: a fresh install's defaults are the tier's to cap
    assert_eq!(Settings::from_text("").explicit_graphics, E::default());
    assert_eq!(Settings::default().explicit_graphics, E::default());
    // duplicates: the last value wins, and it is still the player's
    let dup = Settings::from_text("msaa=2\nmsaa=8\n");
    assert_eq!(dup.msaa, 8);
    assert!(dup.explicit_graphics.has(E::MSAA));
    // malformed: the value falls back to the default, preserved as saved
    let broken = Settings::from_text("msaa=banana\nssao=banana\n");
    assert_eq!(broken.msaa, Settings::default().msaa);
    assert_eq!(broken.ssao, "auto");
    assert!(broken.explicit_graphics.has(E::MSAA) && broken.explicit_graphics.has(E::SSAO));
    // SMAA asked for is marked for the fallback notice; FXAA chosen is not
    assert!(
        Settings::from_text("post_aa=smaa\n")
            .render_options()
            .explicit
            .has(E::SMAA)
    );
    assert!(
        !Settings::from_text("post_aa=fxaa\n")
            .render_options()
            .explicit
            .has(E::SMAA)
    );
}

/// Migration is idempotent and a 0.1.6 config (settings version 6) loads and
/// saves without loss: applying the migration twice is applying it once, the
/// player's graphics stand, and a line the launcher does not manage (a newer
/// game's switch) survives the save.
#[test]
fn migration_is_idempotent_and_a_016_config_round_trips() {
    let old = "version=5\nmsaa=4\nanisotropy=16\nssao=1\nshadow_size=4096\npost_aa=smaa\nupscaler=dlss\nframe_generation=dlss2x\n";
    let once = Settings::from_text(old);
    let saved_once = once.to_text();
    let twice = Settings::from_text(&saved_once);
    assert_eq!(
        twice.to_text(),
        saved_once,
        "migrating twice is migrating once"
    );
    assert_eq!(twice.ssao, "on");
    assert_eq!(
        (twice.msaa, twice.anisotropy, twice.shadow_size),
        (4, 16, 4096)
    );
    assert_eq!(
        (twice.upscaler.as_str(), twice.frame_generation.as_str()),
        ("dlss", "dlss2x")
    );

    // a representative 0.1.6 file, as its launcher wrote it, plus a switch of
    // a newer game that this build does not manage
    let file016 = "version=6\nmsaa=4\nanisotropy=16\nssao=on\nshadows=1\nshadow_size=4096\ngraphics=enhanced\npost_aa=smaa\nupscaler=fsr3\nframe_generation=fsr3\nrt_gi=1\nwindow_frost=1\nmirror_shadows=1\nlanguage=PTB\nfuture_graphics_switch=banana\n";
    let ui = omsi_launcher_lib::settings_from_text(Some(file016));
    let saved = omsi_launcher_lib::settings_to_text(&ui, Some(file016));
    let game = Settings::from_text(&saved);
    assert_eq!(
        (game.msaa, game.anisotropy, game.shadow_size),
        (4, 16, 4096)
    );
    assert_eq!(game.ssao, "on");
    assert_eq!(
        (game.upscaler.as_str(), game.frame_generation.as_str()),
        ("fsr3", "fsr3")
    );
    assert!(game.rt_gi && game.window_frost && game.mirror_shadows);
    assert_eq!(game.language, "PTB");
    assert!(
        saved.contains("future_graphics_switch=banana\n"),
        "unmanaged line kept: {saved}"
    );
    // and saving the saved file changes nothing more
    let ui2 = omsi_launcher_lib::settings_from_text(Some(&saved));
    assert_eq!(
        omsi_launcher_lib::settings_to_text(&ui2, Some(&saved)),
        saved
    );
}

/// The marks are saved with the file and come back as saved: the game's own save and
/// reload leaves a chip's first preset the chip's, and anything the launcher or the menus
/// save (through the launcher's writer) is marked whole, the player's.
#[test]
fn the_marks_are_saved_and_read_back() {
    use omsi_render::ExplicitGraphics as E;
    let chip = Settings::default();
    assert!(chip.to_text().contains("explicit_graphics=0\n"));
    assert_eq!(Settings::from_text(&chip.to_text()), chip);
    let player = Settings {
        msaa: 8,
        explicit_graphics: E::default().with(E::MSAA),
        ..Default::default()
    };
    let back = Settings::from_text(&player.to_text());
    assert_eq!(back, player);
    assert!(back.explicit_graphics.has(E::MSAA) && !back.explicit_graphics.has(E::SSAO));
    let launcher = omsi_launcher_lib::settings_to_text(
        &omsi_launcher_lib::settings_from_text(Some(&chip.to_text())),
        Some(&chip.to_text()),
    );
    assert_eq!(launcher.matches("explicit_graphics=").count(), 1);
    let marked = Settings::from_text(&launcher).explicit_graphics;
    for bit in [
        E::MSAA,
        E::ANISOTROPY,
        E::SSAO,
        E::SHADOW_SIZE,
        E::PUDDLE_REFLECTIONS,
        E::RAY_TRACING,
    ] {
        assert!(marked.has(bit), "bit {bit}");
    }
}
