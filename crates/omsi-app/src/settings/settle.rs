//! What a file just read still needs: the graphics mode decided and the migrations of
//! older settings versions (moved out of `settings.rs`, which is at its size budget).

use super::Settings;

impl Settings {
    pub(super) fn settle_after_reading(&mut self, graphics: Option<String>, version: u32) {
        // `graphics` decides; a file without it (older builds) says only `enhanced`, and
        // its vanilla renderer is what is now called Vanilla+
        self.graphics = graphics.unwrap_or_else(|| {
            if self.enhanced {
                "enhanced"
            } else {
                "vanilla_plus"
            }
            .to_string()
        });
        // (a file of the days of Enhanced+ names it as a mode: it is Enhanced with ray tracing on)
        if self.graphics == "enhanced_plus" {
            self.graphics = "enhanced".to_string();
            self.ray_tracing_on = true;
        }
        self.enhanced = self.graphics == "enhanced";
        // Ray tracing traces the ambient occlusion and the reflections: they belong to it and
        // cannot be switched off apart. Sun shadows stay a separate choice in every mode (#2743).
        if self.ray_tracing() {
            self.ssao = "auto".into();
            self.reflections = 1.0;
        }
        if self.classic() {
            self.ssao = "off".into();
            self.detail_textures = false;
            self.ground_bump = false;
        }
        // Files older than version 2 say `boarding=pay` because that was the launcher's
        // default, not because anybody chose it: passengers then stood at the cash desk
        // waiting for a driver who did not know he had to sell them a ticket.
        if version < 2 && self.boarding == "pay" {
            log::info!(
                "settings: boarding=pay from an old settings file taken as auto (choose pay again in the launcher to keep it)"
            );
            self.boarding = "auto".into();
        }
        if version == 3 && self.passenger_animation == "enhanced" {
            log::info!(
                "settings: passenger_animation=enhanced from a version 3 settings file taken as Original OMSI (choose Natural again to keep it)"
            );
            self.passenger_animation = "original".into();
        }
        // Files older than version 5 may carry `graphics=vanilla` with `shadows=1` because that
        // was the launcher default while Vanilla forced sun shadows off (#2743).
        if version < 5 && self.classic() && self.shadows {
            log::info!(
                "settings: shadows=1 with graphics=vanilla from a version < 5 settings file taken as off (turn Sun shadows on again to keep it)"
            );
            self.shadows = false;
        }
        // Files older than version 6 say `realistic_road_physics=0` because that was the
        // launcher's default, not because anybody chose OMSI 2's tyre model: the slip-angle
        // tyres are the default now (a bus understeers progressively instead of following
        // its wheels exactly until the grip is passed and sliding all at once).
        if version < 6 && !self.realistic_road_physics {
            log::info!(
                "settings: realistic_road_physics=0 from a version < 6 settings file taken as on (turn Realistic road physics off again to keep OMSI 2's tyres)"
            );
            self.realistic_road_physics = true;
        }
    }
}
