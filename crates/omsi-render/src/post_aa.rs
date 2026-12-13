//! Which post anti-aliasing a frame gets: the player's choice (`post_aa` in the
//! settings, as `RenderOptions::fxaa` and `Renderer::set_smaa` carry it) against
//! the graphics path the frame is drawn by and its multisampling.
//!
//! The decision is one pure table, so it can be tested without a graphics card:
//! the choice always produces the effect asked for, or FXAA where SMAA cannot be
//! made on this device - at any MSAA, in the plain graphics as in Enhanced. The
//! A weak chip (the `Weak` picture of `gpu_memory`, a small Mali among them)
//! never gets SMAA: its three full-screen passes are bandwidth a tile-based
//! chip spends dearly, so FXAA's one pass stands in even when SMAA was asked
//! for and could be made. The frame's other gates stay where they were and
//! are not this table's: only the
//! window's own picture gets post anti-aliasing (not a mirror, a photo or a
//! headset eye), a temporal upscaler smooths the edges itself, and
//! `OMSI_NO_FXAA` switches the whole thing off.

/// The player's `post_aa` choice.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum PostAaChoice {
    Off,
    Fxaa,
    Smaa,
}

impl PostAaChoice {
    /// As the renderer holds it: `RenderOptions::fxaa` is the switch (off is
    /// `post_aa=off`), `smaa_on` asks for SMAA in FXAA's place.
    pub(crate) fn of(fxaa: bool, smaa_on: bool) -> PostAaChoice {
        match (fxaa, smaa_on) {
            (false, _) => PostAaChoice::Off,
            (true, false) => PostAaChoice::Fxaa,
            (true, true) => PostAaChoice::Smaa,
        }
    }
}

/// The graphics path a frame is drawn by, for this table: the plain graphics
/// (Vanilla and Vanilla+, presented by `encode_upscale`) or Enhanced (the post
/// passes of `encode_post`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum PostAaPath {
    Classic,
    Enhanced,
}

/// The chip tier, for this table: a weak chip gets FXAA in SMAA's place.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum PostAaTier {
    Weak,
    Full,
}

/// The post anti-aliasing a frame actually gets.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum PostAaEffect {
    None,
    Fxaa,
    Smaa,
}

/// The table: path x MSAA x choice (and whether SMAA could be made and readied
/// for this frame) -> the effect. Multisampling never takes the post pass away:
/// it smooths the geometry's edges, the post pass what multisampling leaves
/// (the edges cut out of textures, the shading's own), which is why SMAA has
/// always run beside it in Enhanced - and FXAA, asked for, does the same.
pub(crate) fn post_aa_effect(
    path: PostAaPath,
    msaa: u32,
    choice: PostAaChoice,
    smaa_available: bool,
    tier: PostAaTier,
) -> PostAaEffect {
    // (the path and the multisampling do not change the answer today - both
    // paths present through a pass that can smooth, and multisampling is no
    // reason to drop the post pass - they are the table's axes so a future
    // path that cannot smooth says so here, in one place, with its fallback)
    let _ = (path, msaa);
    match choice {
        PostAaChoice::Off => PostAaEffect::None,
        PostAaChoice::Fxaa => PostAaEffect::Fxaa,
        PostAaChoice::Smaa if smaa_available && tier == PostAaTier::Full => PostAaEffect::Smaa,
        PostAaChoice::Smaa => PostAaEffect::Fxaa,
    }
}

#[cfg(test)]
mod tests {
    use super::PostAaChoice as Choice;
    use super::PostAaEffect as Effect;
    use super::PostAaPath::*;
    use super::*;

    /// Every cell of the table: both paths, MSAA 1/2/4/8, every choice, SMAA
    /// made or not. The choice is honoured, or FXAA stands in for an SMAA this
    /// device could not make; `off` is off.
    #[test]
    fn the_choice_always_produces_its_effect_or_fxaa() {
        for path in [Classic, Enhanced] {
            for msaa in [1, 2, 4, 8] {
                for smaa_available in [false, true] {
                    let at = |choice| {
                        post_aa_effect(path, msaa, choice, smaa_available, PostAaTier::Full)
                    };
                    assert_eq!(at(Choice::Off), Effect::None, "{path:?} msaa {msaa} off");
                    assert_eq!(at(Choice::Fxaa), Effect::Fxaa, "{path:?} msaa {msaa} fxaa");
                    assert_eq!(
                        at(Choice::Smaa),
                        if smaa_available {
                            Effect::Smaa
                        } else {
                            Effect::Fxaa
                        },
                        "{path:?} msaa {msaa} smaa (available {smaa_available})"
                    );
                }
            }
        }
    }

    /// The defaults a player starts with: Medium is Vanilla+ with 2x MSAA and
    /// SMAA asked for, and it gets SMAA - not the bare multisampled picture.
    #[test]
    fn medium_gets_the_smaa_it_asks_for() {
        assert_eq!(
            post_aa_effect(
                Classic,
                2,
                PostAaChoice::of(true, true),
                true,
                PostAaTier::Full
            ),
            Effect::Smaa
        );
        assert_eq!(PostAaChoice::of(false, true), Choice::Off);
        assert_eq!(PostAaChoice::of(true, false), Choice::Fxaa);
    }

    /// A weak chip (a small Mali among them): SMAA asked for and available
    /// still resolves to FXAA's one pass, in both paths at any MSAA; an
    /// explicit FXAA or off choice is untouched.
    #[test]
    fn a_weak_chip_gets_fxaa_in_smaas_place() {
        for path in [Classic, Enhanced] {
            for msaa in [1, 2, 4, 8] {
                let at = |choice| post_aa_effect(path, msaa, choice, true, PostAaTier::Weak);
                assert_eq!(at(Choice::Smaa), Effect::Fxaa, "{path:?} msaa {msaa}");
                assert_eq!(at(Choice::Fxaa), Effect::Fxaa, "{path:?} msaa {msaa}");
                assert_eq!(at(Choice::Off), Effect::None, "{path:?} msaa {msaa}");
            }
        }
    }
}
