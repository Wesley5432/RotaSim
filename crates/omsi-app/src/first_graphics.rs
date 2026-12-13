use std::path::Path;

const IMPORTED_FROM_OMSI: [&str; 5] = [
    "min_obj_size",
    "max_obj_dist",
    "anisotropy",
    "mirror_size",
    "mirror_refresh",
];

pub(crate) fn choose(app: &mut crate::App) -> Option<&'static str> {
    let path = crate::settings::Settings::path()?;
    if cfg!(any(target_os = "android", target_os = "ios"))
        || !first_start(path.parent()?)
        || omsi_cfg::flags::OMSI_GRAPHICS.is_set()
    {
        return None;
    }
    let adapters = pollster::block_on(app.gfx.instance.enumerate_adapters(wgpu::Backends::all()));
    // a hybrid machine's card, by the same score the renderer tries adapters
    // in (a card of its own, then more of its own memory), not merely the
    // first discrete one listed
    let best = adapters.iter().max_by_key(|a| {
        let i = a.get_info();
        omsi_render::pc_gpu::adapter_score(
            i.device_type,
            i.vendor,
            &i.name,
            omsi_render::card_vram_mb(a),
        )
    })?;
    let info = best.get_info();
    let ram_mb = crate::memory::physical_memory().map(|b| b >> 20);
    let preset = pick(
        info.device_type,
        omsi_render::card_vram_mb(best),
        &info.name,
        ram_mb,
    );
    let (_, values) = omsi_launcher_lib::graphics_presets()
        .into_iter()
        .find(|(n, _)| *n == preset)?;
    let mut v = omsi_launcher_lib::get_settings().ok()?;
    merge(&mut v, &values);
    // the vendor's upscaler as the first start's suggestion (DLSS on an RTX
    // with its DLLs, FSR 3 on AMD with its, FSR 1 otherwise): this only ever
    // runs on a first start, so no existing choice is overwritten
    let available = omsi_cfg::upscaler_files::available(&omsi_cfg::upscaler_files::program_dir());
    if let Some(upscaler) =
        omsi_render::pc_gpu::suggested_upscaler(info.vendor, &info.name, &available)
    {
        if let Some(dst) = v.as_object_mut() {
            dst.insert("upscaler".into(), serde_json::json!(upscaler));
        }
        log::info!(
            "first start: upscaler {upscaler} suggested for {}",
            info.name
        );
    }
    omsi_launcher_lib::save_settings(&v).ok()?;
    take(app, crate::settings::Settings::load());
    log::info!(
        "first start: graphics preset {preset} for {} ({:?})",
        info.name,
        info.device_type
    );
    Some(preset)
}

fn first_start(dir: &Path) -> bool {
    ["settings.cfg", "sessions", "cache/load-times.json"]
        .iter()
        .all(|f| !dir.join(f).exists())
}

fn merge(v: &mut serde_json::Value, preset: &serde_json::Value) {
    let imported = v
        .get("imported_from_omsi")
        .and_then(|x| x.as_bool())
        .unwrap_or(false);
    if let (Some(dst), Some(src)) = (v.as_object_mut(), preset.as_object()) {
        for (k, x) in src {
            if !(imported && IMPORTED_FROM_OMSI.contains(&k.as_str())) {
                dst.insert(k.clone(), x.clone());
            }
        }
    }
}

fn take(app: &mut crate::App, settings: crate::settings::Settings) {
    app.settings = settings;
    app.args.session_settings =
        crate::startup::SessionSettings::for_session(&app.settings, &app.args);
    app.session.sky.look = app.args.session_settings;
    app.session.spray.graphics = app.args.session_settings.graphics();
}

/// The processor's graphics strong enough for Medium are the strong integrated
/// chips of `omsi_render::pc_gpu` (Radeon 660M-8060S, Arc 130V/140V), the same
/// list the renderer's ceiling uses. Every other one outside a Mac starts on
/// Low - Vega, the plain "Radeon Graphics" of the Ryzen 5000/7000, Intel's HD,
/// UHD, Iris and Xe ran Medium at 15-25 frames a second, and out of memory on 8 GB.

fn pick(
    kind: wgpu::DeviceType,
    vram_mb: Option<u64>,
    name: &str,
    ram_mb: Option<u64>,
) -> &'static str {
    let name = name.to_ascii_lowercase();
    match kind {
        wgpu::DeviceType::Cpu | wgpu::DeviceType::VirtualGpu => "Low",
        _ if name.contains("apple") => "High",
        // (a machine of less than 8 GB: the map, the buses and the system need what is left)
        _ if ram_mb.is_some_and(|r| r < 7_000) => "Low",
        _ if name.contains("intel") && (name.contains("hd graphics") || name.contains("uhd")) => {
            "Low"
        }
        // (an OpenGL driver calls every chip "other": an Intel one without "Arc" is the processor's)
        wgpu::DeviceType::Other if name.contains("intel") && !name.contains("arc") => "Low",
        wgpu::DeviceType::IntegratedGpu if omsi_render::pc_gpu::strong_integrated_name(&name) => {
            "Medium"
        }
        wgpu::DeviceType::IntegratedGpu => "Low",
        _ => match vram_mb {
            Some(m) if m >= 10_000 => "Extra",
            Some(m) if m >= 6_000 => "High",
            Some(m) if m < 3_000 => "Low",
            _ => "Medium",
        },
    }
}

#[cfg(test)]
mod tests {
    use super::{first_start, merge, pick, take};
    use clap::Parser;
    use serde_json::json;
    use wgpu::DeviceType as D;

    #[test]
    fn the_preset_follows_the_graphics_chip() {
        assert_eq!(
            pick(
                D::DiscreteGpu,
                Some(12_288),
                "NVIDIA GeForce RTX 4070",
                None
            ),
            "Extra"
        );
        assert_eq!(
            pick(D::DiscreteGpu, Some(8_192), "AMD Radeon RX 6600", None),
            "High"
        );
        assert_eq!(
            pick(D::DiscreteGpu, Some(4_096), "NVIDIA GeForce GTX 1650", None),
            "Medium"
        );
        assert_eq!(
            pick(D::DiscreteGpu, Some(2_048), "NVIDIA GeForce GTX 750", None),
            "Low"
        );
        assert_eq!(pick(D::DiscreteGpu, None, "Unknown card", None), "Medium");
        assert_eq!(pick(D::IntegratedGpu, None, "Apple M4 Pro", None), "High");
        assert_eq!(
            pick(D::IntegratedGpu, None, "Intel(R) UHD Graphics 620", None),
            "Low"
        );
        assert_eq!(
            pick(D::IntegratedGpu, None, "AMD Radeon 680M", None),
            "Medium"
        );
        assert_eq!(pick(D::Cpu, None, "llvmpipe", None), "Low");
        assert_eq!(
            pick(
                D::Other,
                Some(8_192),
                "NVIDIA GeForce RTX 3070/PCIe/SSE2",
                None
            ),
            "High"
        );
        assert_eq!(
            pick(D::Other, None, "Mesa Intel(R) HD Graphics 520", None),
            "Low"
        );
        assert_eq!(pick(D::Other, None, "AMD Radeon RX 580", None), "Medium");
        // RotaSim: the weaker processor graphics and a machine of little memory start on Low
        assert_eq!(
            pick(
                D::IntegratedGpu,
                None,
                "AMD Radeon(TM) Vega 8 Graphics",
                None
            ),
            "Low"
        );
        assert_eq!(
            pick(D::IntegratedGpu, None, "AMD Radeon(TM) Graphics", None),
            "Low"
        );
        assert_eq!(
            pick(D::IntegratedGpu, None, "Intel(R) Iris(R) Xe Graphics", None),
            "Low"
        );
        assert_eq!(
            pick(
                D::IntegratedGpu,
                None,
                "AMD Radeon 780M Graphics",
                Some(16_000)
            ),
            "Medium"
        );
        assert_eq!(
            pick(
                D::IntegratedGpu,
                None,
                "Intel(R) Arc(TM) 140V GPU (16GB)",
                Some(16_000)
            ),
            "Medium"
        );
        assert_eq!(
            pick(D::Other, None, "Mesa Intel(R) Xe Graphics (TGL GT2)", None),
            "Low"
        );
        assert_eq!(
            pick(
                D::Other,
                Some(16_384),
                "Intel(R) Arc(TM) A770 Graphics",
                None
            ),
            "Extra"
        );
        assert_eq!(
            pick(
                D::DiscreteGpu,
                Some(4_096),
                "NVIDIA GeForce GTX 1050 Ti",
                Some(4_000)
            ),
            "Low"
        );
        assert_eq!(
            pick(
                D::DiscreteGpu,
                Some(8_192),
                "AMD Radeon RX 6600",
                Some(16_000)
            ),
            "High"
        );
    }

    #[test]
    fn a_player_who_played_before_is_no_first_start() {
        let dir = std::env::temp_dir().join(format!("openomsi-first-start-{}", std::process::id()));
        std::fs::create_dir_all(dir.join("cache")).unwrap();
        assert!(first_start(&dir));
        std::fs::create_dir_all(dir.join("sessions")).unwrap();
        assert!(!first_start(&dir));
        std::fs::remove_dir_all(dir.join("sessions")).unwrap();
        std::fs::write(dir.join("cache").join("load-times.json"), "{}").unwrap();
        assert!(!first_start(&dir));
        std::fs::remove_file(dir.join("cache").join("load-times.json")).unwrap();
        std::fs::write(dir.join("settings.cfg"), "").unwrap();
        assert!(!first_start(&dir));
        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn the_options_brought_from_omsi_2_stay() {
        let preset = json!({"graphics": "vanilla", "anisotropy": 2, "mirror_size": 128});
        let mut imported =
            json!({"imported_from_omsi": true, "anisotropy": 16, "mirror_size": 512});
        merge(&mut imported, &preset);
        assert_eq!(
            (
                &imported["graphics"],
                &imported["anisotropy"],
                &imported["mirror_size"]
            ),
            (&json!("vanilla"), &json!(16), &json!(512))
        );
        let mut fresh = json!({"anisotropy": 8});
        merge(&mut fresh, &preset);
        assert_eq!(fresh["anisotropy"], json!(2));
    }

    #[test]
    fn the_first_picture_is_drawn_with_the_preset() {
        let mut app = crate::assemble_app(
            crate::cli::Args::parse_from(["rotasim"]),
            crate::settings::Settings::from_text("graphics=vanilla_plus\nmirror_size=256\n"),
        );
        take(
            &mut app,
            crate::settings::Settings::from_text(
                "graphics=vanilla\nmirror_size=128\nrain_quality=low\n",
            ),
        );
        assert!(app.args.session_settings.classic);
        assert_eq!(app.args.session_settings.mirror_size, 128);
        assert_eq!(
            app.session.spray.graphics,
            crate::scene::host::GraphicsKind::Classic
        );
        let mut app = crate::assemble_app(
            crate::cli::Args::parse_from(["rotasim"]),
            crate::settings::Settings::from_text("graphics=vanilla_plus\n"),
        );
        take(
            &mut app,
            crate::settings::Settings::from_text("graphics=enhanced\n"),
        );
        assert!(app.args.session_settings.enhanced);
        assert!(app.session.sky.look.enhanced);
        assert_eq!(
            app.session.spray.graphics,
            crate::scene::host::GraphicsKind::Enhanced
        );
    }
}
