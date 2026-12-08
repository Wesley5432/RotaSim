//! RotaSim's loading screen as a live scene: once part of the start area is in, the
//! camera circles the start point over what has loaded, and the player's bus stands
//! there at rest, while the bar under it runs on. Nothing here is the game's own state:
//! the bus shown is a picture of it, taken away before the real one is put in the world.
//! Any failure (no bus, a map without the place, an error loading the type) leaves the
//! plain loading screen.

use super::*;
use std::sync::mpsc;

/// Share of the first area's tiles in before the scene shows (a few: the ground under the
/// start, or the camera would look at the void).
pub(crate) const LIVE_FROM: f32 = 0.15;
/// Seconds the scene takes to come up over the loading picture.
const LIVE_FADE_S: f32 = 1.2;
/// Share loaded before the bus is put in (its textures go up with the map's).
const BUS_FROM: f32 = 0.3;
/// How fast the camera goes round, degrees a second.
const ORBIT_DEG_S: f32 = 6.0;
/// The camera's distance from the start point and height over it, metres.
const ORBIT_RADIUS: f64 = 18.0;
const ORBIT_HEIGHT: f64 = 4.5;
/// What the camera looks at above the ground (about a bus's waist).
const LOOK_HEIGHT: f64 = 1.6;

/// What the worker read: the player's bus ready to be put down (`spawn::PreparedPlayer`, the
/// real one's, read once while the map loads), and the picture of it to show (not on the
/// lightest graphics).
type Ready = Result<(
    crate::spawn::PreparedPlayer,
    Option<omsi_sim::VehicleInstance>,
)>;

#[derive(Default)]
enum Bus {
    /// Not asked for yet.
    #[default]
    Idle,
    /// Its type is read and its {init} run on a worker thread.
    Loading(mpsc::Receiver<Ready>),
    /// Ready, not yet put in (the map is not far enough).
    Ready(Box<omsi_sim::VehicleInstance>),
    /// In the scene.
    Shown(omsi_scene::VehicleRender, DVec3),
    /// None to show (no bus, or it failed): the scene goes on without one.
    Off,
}

/// The state of the live loading scene (see the module).
#[derive(Default)]
pub(crate) struct LoadingScene {
    /// How far the scene has come up over the loading picture, 0..1.
    pub(crate) live: f32,
    t: f32,
    bus: Bus,
    /// The point the camera circles (its ground found once the tile is in).
    target: Option<DVec3>,
    grounded: bool,
    /// The player's bus read on the worker, for `--bus` as it was then: the start puts it
    /// down without reading its files a second time (`take_prepared`).
    prepared: Option<(String, crate::spawn::PreparedPlayer)>,
}

/// How far the scene is up after `dt` more seconds, with `progress` of the area in.
pub(crate) fn ramp(live: f32, progress: f32, dt: f32) -> f32 {
    if progress < LIVE_FROM {
        return live;
    }
    (live + dt.max(0.0) / LIVE_FADE_S).min(1.0)
}

/// The camera `t` seconds into its round of `target` (a point on the ground), from `start_yaw` (degrees, as the
/// renderer's: 0 looks north, clockwise), with `base`'s lens and depth range.
pub(crate) fn orbit(target: DVec3, start_yaw: f32, t: f32, base: &Camera) -> Camera {
    let yaw = (start_yaw + t * ORBIT_DEG_S).rem_euclid(360.0);
    let (s, c) = (yaw as f64).to_radians().sin_cos();
    let forward = DVec3::new(s, c, 0.0);
    let position = target - forward * ORBIT_RADIUS + DVec3::Z * ORBIT_HEIGHT;
    let drop = ORBIT_HEIGHT - LOOK_HEIGHT;
    Camera {
        position,
        yaw,
        pitch: -(drop / ORBIT_RADIUS).atan().to_degrees() as f32,
        roll: 0.0,
        fov_deg: 55.0,
        near: base.near.clamp(0.05, 0.5),
        far: base.far.max(500.0),
    }
}

impl LoadingScene {
    /// One loading frame with `progress` (0..1) of the area in: what the camera shows, None
    /// while the plain loading screen stands alone.
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn step(
        &mut self,
        args: &Args,
        world: Option<&Arc<World>>,
        renderer: &omsi_render::Renderer,
        scene: &mut Scene,
        start: &Camera,
        progress: f32,
        dt: f32,
        light_graphics: bool,
    ) -> Option<Camera> {
        let world = world?;
        // (the bus is read from the start of the load, beside the map: not at its end)
        self.drive_bus(args, world, renderer, scene, progress, light_graphics);
        self.live = ramp(self.live, progress, dt);
        if self.live <= 0.0 {
            return None;
        }
        self.t += dt.max(0.0);
        if self.target.is_none() {
            self.target = Some(
                crate::world_load::spawn_point(args, Some(world))
                    .unwrap_or_else(|| start.position + start.forward().as_dvec3() * 12.0),
            );
        }
        if !self.grounded {
            if let Some(t) = self.target.as_mut() {
                if let Some(g) = world.ground_height(t.x, t.y) {
                    t.z = g;
                    self.grounded = true;
                } else if t.z == 0.0 {
                    t.z = start.position.z - 2.0;
                }
            }
        }
        let mut target = self.target?;
        if let Bus::Shown(_, at) = &self.bus {
            target = *at;
        }
        Some(orbit(target, start.yaw - 30.0, self.t, start))
    }

    fn drive_bus(
        &mut self,
        args: &Args,
        world: &Arc<World>,
        renderer: &omsi_render::Renderer,
        scene: &mut Scene,
        progress: f32,
        light_graphics: bool,
    ) {
        match std::mem::take(&mut self.bus) {
            Bus::Idle => {
                if args.bus.is_none() || args.offscreen.is_some() {
                    self.bus = Bus::Off;
                    return;
                }
                let (tx, rx) = mpsc::channel();
                let a = args.clone();
                let w = world.clone();
                // (the lightest graphics are for slow computers: no second bus to upload,
                // only the one to drive read ahead)
                let show = !light_graphics;
                let spawned = std::thread::Builder::new()
                    .name("loading-bus".into())
                    .spawn(move || {
                        let _ = tx.send(read_bus(&a, &w, show));
                    });
                self.bus = match spawned {
                    Ok(_) => Bus::Loading(rx),
                    Err(_) => Bus::Off,
                };
            }
            Bus::Loading(rx) => {
                self.bus = match rx.try_recv() {
                    Ok(read) => self.took(args, read),
                    Err(mpsc::TryRecvError::Empty) => Bus::Loading(rx),
                    Err(mpsc::TryRecvError::Disconnected) => Bus::Off,
                }
            }
            Bus::Ready(mut v) if progress >= BUS_FROM => {
                place(args, world, &mut v);
                let scheme = crate::spawn::paint_scheme(&v.ty, args.paint.as_deref());
                let render = world.add_vehicle_shared(renderer, scene, &v.ty, scheme, None);
                let props = omsi_sim::vehicle::compute_mesh_props(&v.ty, &|n| v.var(n));
                let rot = v.body_rotation();
                for (i, inst) in render.instances.iter().enumerate() {
                    renderer.set_transform(scene, *inst, v.position, v.mesh_local_transform(i));
                    if let Some(p) = props.get(i) {
                        renderer.set_params(scene, *inst, &p.slot_alpha, p.visible, &p.slot_uv);
                    }
                }
                for inst in &render.far {
                    renderer.set_transform(scene, *inst, v.position, rot);
                }
                log::info!(
                    "loading scene: {} {} shown at ({:.0}, {:.0})",
                    v.ty.def.manufacturer,
                    v.ty.def.type_name,
                    v.position.x,
                    v.position.y
                );
                self.bus = Bus::Shown(render, v.position);
            }
            other => self.bus = other,
        }
    }

    /// What the worker sent: the bus to drive kept, the picture of it next.
    fn took(&mut self, args: &Args, read: Ready) -> Bus {
        match read {
            Ok((prepared, shown)) => {
                self.prepared = args.bus.clone().map(|b| (b, prepared));
                shown.map_or(Bus::Off, |v| Bus::Ready(Box::new(v)))
            }
            Err(e) => {
                log::info!("loading scene: the bus was not read ahead ({e:#})");
                Bus::Off
            }
        }
    }

    /// The scene's bus out of the world again (before the real one is put in), and the
    /// state back for the next load; the bus read ahead is kept for `take_prepared` (one
    /// still being read is waited for: it is that much nearer than a read from the start).
    pub(crate) fn clear(
        &mut self,
        args: &Args,
        world: Option<&World>,
        renderer: &omsi_render::Renderer,
        scene: &mut Scene,
    ) {
        match std::mem::take(&mut self.bus) {
            Bus::Shown(render, _) => {
                if let Some(w) = world {
                    w.release_vehicle(renderer, scene, render);
                }
            }
            Bus::Loading(rx) => {
                if let Ok(read) = rx.recv() {
                    self.took(args, read);
                }
            }
            _ => {}
        }
        let prepared = self.prepared.take();
        *self = Self::default();
        self.prepared = prepared;
    }

    /// The player's bus read during the load, if it is `--bus` still.
    pub(crate) fn take_prepared(&mut self, args: &Args) -> Option<crate::spawn::PreparedPlayer> {
        let (bus, prepared) = self.prepared.take()?;
        (args.bus.as_deref() == Some(bus.as_str())).then_some(prepared)
    }
}

impl crate::app::App {
    /// The live scene for one loading frame, `progress` (done, total) tiles of the area in:
    /// the camera to draw with, None for the plain loading screen.
    pub(crate) fn live_loading(
        &mut self,
        renderer: &omsi_render::Renderer,
        scene: &mut Scene,
        start: &Camera,
        (done, total): (usize, usize),
        dt: f32,
    ) -> Option<Camera> {
        // (the lightest graphics are for slow computers: no second bus to upload)
        let light = self.settings.graphics == "vanilla";
        let cam = self.cam.loading_scene.step(
            &self.args,
            self.world.as_ref(),
            renderer,
            scene,
            start,
            done as f32 / total.max(1) as f32,
            dt,
            light,
        );
        self.menus.loading.live = cam.map_or(0.0, |_| self.cam.loading_scene.live);
        cam
    }

    /// A new map is loading: its live scene starts from nothing.
    pub(crate) fn reset_loading_scene(&mut self) {
        self.cam.loading_scene = LoadingScene::default();
        self.menus.loading.live = 0.0;
    }
}

/// The player's bus read (on the worker), and with `show` the picture of it, its {init}
/// run: the player's type and paint.
fn read_bus(args: &Args, world: &World, show: bool) -> Ready {
    let start = std::time::Instant::now();
    let prepared = crate::spawn::PreparedPlayer::load(args)?;
    log::info!(
        "loading: the bus read beside the map in {:.2} s",
        start.elapsed().as_secs_f64()
    );
    if !show {
        return Ok((prepared, None));
    }
    let ty = prepared.ty.clone();
    let mut host = omsi_sim::VehicleHost::new(crate::situation::start_clock(args));
    host.font_lib = Some(world.fonts.clone());
    host.paint_scheme = Some(crate::spawn::paint_scheme(&ty, args.paint.as_deref()));
    Ok((prepared, Some(omsi_sim::VehicleInstance::new(ty, host))))
}

/// At the entry point (or `--spawn`), on the road surface there.
fn place(args: &Args, world: &World, v: &mut omsi_sim::VehicleInstance) {
    if let Some(ep) = world
        .global
        .entry_points
        .get(args.entry)
        .or(world.global.entry_points.first())
    {
        if let Some((pos, rot)) = world.entry_point_place(ep) {
            v.position = pos;
            v.heading = rot[0];
        }
    }
    if let Some(p) = crate::world_load::spawn_point(args, Some(world)) {
        if args.spawn.is_some() {
            v.position = DVec3::new(p.x, p.y, v.position.z);
        }
    }
    let near = v.position.z;
    if let Some(g) = world
        .stand_height(v.position.x, v.position.y, near)
        .or_else(|| world.ground_height(v.position.x, v.position.y))
    {
        v.position.z = g;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn base() -> Camera {
        Camera {
            position: DVec3::ZERO,
            yaw: 0.0,
            pitch: 0.0,
            roll: 0.0,
            fov_deg: 60.0,
            near: 0.3,
            far: 3000.0,
        }
    }

    #[test]
    fn the_scene_waits_for_the_ground_then_fades_in() {
        assert_eq!(ramp(0.0, 0.05, 1.0), 0.0);
        let a = ramp(0.0, LIVE_FROM, 0.6);
        assert!(a > 0.0 && a < 1.0);
        assert_eq!(ramp(a, 0.9, 10.0), 1.0);
        // (a frame without time does not move it)
        assert_eq!(ramp(a, 0.9, -1.0), a);
    }

    #[test]
    fn the_camera_looks_at_what_it_circles() {
        let target = DVec3::new(100.0, -50.0, 20.0);
        for t in [0.0, 7.5, 33.0, 400.0] {
            let c = orbit(target, 200.0, t, &base());
            let to = (target + DVec3::Z * LOOK_HEIGHT - c.position).normalize();
            let f = c.forward().as_dvec3();
            assert!(f.dot(to) > 0.999, "t {t}: looks {f:?}, target is {to:?}");
            let flat =
                ((c.position.x - target.x).powi(2) + (c.position.y - target.y).powi(2)).sqrt();
            assert!((flat - ORBIT_RADIUS).abs() < 1e-6);
            assert!(c.position.z > target.z);
            assert!((0.0..360.0).contains(&c.yaw));
        }
    }

    #[test]
    fn the_camera_goes_round_slowly() {
        let a = orbit(DVec3::ZERO, 0.0, 0.0, &base());
        let b = orbit(DVec3::ZERO, 0.0, 1.0, &base());
        assert!((b.yaw - a.yaw - ORBIT_DEG_S).abs() < 1e-4);
        assert!(b.near <= 0.5 && b.far >= 500.0);
    }
}
