//! Driving the bus another player drives: the same model, in the same paint (their own
//! repaint included), as this game already has it to draw them - fetched by its content from
//! the server when this machine did not have it (`omsi_lan::mods::vehicles`). It comes where
//! our own bus stands and takes its place; theirs stays theirs.

use crate::App;

/// Another player's bus that can be driven here: (player id, label of the list).
pub(crate) fn drivable(app: &App) -> Vec<(u32, String)> {
    let mut out: Vec<(u32, String)> = app
        .net
        .remotes
        .remotes
        .iter()
        .filter(|(id, rv)| is_drivable(**id, rv.stand_in, rv.fallback))
        .map(|(id, rv)| {
            let v = rv.vehicle();
            let def = &v.ty.def;
            let model = format!("{} {}", def.manufacturer.trim(), def.type_name.trim())
                .trim()
                .to_string();
            let paint = paint_of(v);
            (*id, label(&rv.name, &model, paint.as_deref()))
        })
        .collect();
    out.sort_by(|a, b| a.1.to_lowercase().cmp(&b.1.to_lowercase()));
    out
}

/// The list's lines: (label, action).
pub(crate) fn rows(app: &App) -> Vec<(String, String)> {
    let mut out: Vec<(String, String)> = drivable(app)
        .into_iter()
        .map(|(id, label)| (label, format!("playerbus {id}")))
        .collect();
    if out.is_empty() {
        let none = omsi_ui::tr("No other player's bus to drive here yet");
        out.push((none.into_owned(), "back".into()));
    }
    out
}

/// A line of the list chosen: drive that player's bus.
pub(crate) fn chosen(app: &mut App, arg: &str) -> Option<crate::game_lists::ListKind> {
    if let Ok(id) = arg.trim().parse::<u32>() {
        app.close_game_menu();
        app.drive_players_bus(id);
    }
    None
}

/// A player's bus drawn as itself (not a box or another bus standing in for it), and not one
/// of a server's parked buses (those are taken at their door, `on_foot::parked`).
fn is_drivable(id: u32, stand_in: bool, fallback: bool) -> bool {
    !omsi_net::is_parked(id) && !stand_in && !fallback
}

fn label(player: &str, model: &str, paint: Option<&str>) -> String {
    let player = if player.trim().is_empty() {
        omsi_ui::tr("Player").into_owned()
    } else {
        player.trim().to_string()
    };
    match paint.map(str::trim).filter(|p| !p.is_empty()) {
        Some(p) => format!("{player}  |  {model}  |  {p}"),
        None => format!("{player}  |  {model}"),
    }
}

/// The paint the bus is drawn in here: the one its player chose, their own repaint included.
fn paint_of(v: &omsi_sim::VehicleInstance) -> Option<String> {
    v.host
        .paint_scheme
        .flatten()
        .and_then(|i| v.ty.paint_schemes.get(i))
        .map(|s| s.name.clone())
}

impl App {
    /// Drive a bus like player `id`'s: read from what is drawn of theirs, it takes the place
    /// of the bus driven (or stands ahead of the camera on foot).
    pub(crate) fn drive_players_bus(&mut self, id: u32) {
        if self.menus.pending_placement.is_some() {
            self.service_msg = Some(("A vehicle is still loading".into(), 4.0));
            return;
        }
        let (Some(w), Some(r)) = (self.world.clone(), self.renderer.as_ref()) else {
            return;
        };
        let Some(rv) = self
            .net
            .remotes
            .remotes
            .get(&id)
            .filter(|rv| is_drivable(id, rv.stand_in, rv.fallback))
        else {
            self.service_msg = Some((
                omsi_ui::tr("That player's bus is not here yet").into_owned(),
                4.0,
            ));
            return;
        };
        let v = rv.vehicle();
        let told = self
            .net
            .lan
            .as_ref()
            .and_then(|l| l.peers().find(|p| p.pose.id == id))
            .map(|p| (p.pose.bus.clone(), p.pose.paint.clone()));
        let bus = told
            .as_ref()
            .map(|t| t.0.clone())
            .filter(|b| !b.is_empty())
            .unwrap_or_else(|| omsi_lan::game::content_relative(&v.ty.def.path, &self.args.root));
        let paint = paint_of(v).or(told.map(|t| t.1)).filter(|p| !p.is_empty());
        let (at, heading) = match (self.player.as_ref(), self.camera.as_ref()) {
            (Some(p), _) => (p.vehicle.position, p.vehicle.heading),
            (None, Some(cam)) => {
                let f = cam.forward();
                let flat = glam::DVec2::new(f.x as f64, f.y as f64).normalize_or_zero();
                let ahead = cam.position.truncate() + flat * 15.0;
                (
                    glam::DVec3::new(ahead.x, ahead.y, cam.position.z),
                    cam.yaw as f64,
                )
            }
            (None, None) => return,
        };
        let args = crate::app_impl::placement_args(
            &self.args,
            bus.clone(),
            if self.player.is_some() {
                format!("{},{},{},{}", at.x, at.y, heading, at.z)
            } else {
                format!("{},{},{}", at.x, at.y, heading)
            },
            paint,
            None,
        );
        let mut prepared = crate::spawn::PreparedPlayer::of_type(
            &self.args.root,
            v.ty.clone(),
            v.host.font_lib.clone(),
        );
        prepared.prefetch(w.placement_prefetch(r), args.paint.as_deref());
        let (tx, receiver) = std::sync::mpsc::channel();
        let _ = tx.send(Ok(prepared));
        let replace = self.player.as_ref().map(|p| p.uid);
        log::info!(
            "LAN: driving a bus like player {id}'s: {bus} ({:?})",
            args.paint
        );
        self.menus.pending_placement = Some(crate::spawn::PendingPlacement {
            receiver,
            world: w,
            args,
            name: bus,
            replace,
            reload: false,
            heading,
            taken: None,
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_a_players_own_bus_drawn_as_itself_can_be_driven() {
        assert!(is_drivable(7, false, false));
        assert!(!is_drivable(7, true, false));
        assert!(!is_drivable(7, false, true));
    }

    #[test]
    fn the_list_names_the_player_the_bus_and_its_paint() {
        assert_eq!(
            label("Ana", "Caio Millennium", Some("Cootego 40143")),
            "Ana  |  Caio Millennium  |  Cootego 40143"
        );
        assert_eq!(
            label("Ana", "Caio Millennium", Some(" ")),
            "Ana  |  Caio Millennium"
        );
    }
}
