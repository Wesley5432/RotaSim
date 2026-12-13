//! Desktop graphics chips by model: AMD, NVIDIA and Intel, discrete cards and
//! the processor's own graphics (APU/iGPU) alike.
//!
//! Until this module the desktop classification was device type and VRAM only,
//! so a Radeon 780M drew with the weakest profile there is and an RX 580 with
//! the ceiling of an RX 7900. The classification here is pure - vendor and the
//! name the driver reports in, class out - so it is testable without the
//! hardware, like the Mali one in `mali`. It is deliberately conservative:
//! a name that tells no model classifies as unknown and keeps exactly the
//! behaviour it had before (type and VRAM decide), an Iris Xe stays weak (the
//! name does not tell its execution units), and every cap here is a ceiling,
//! never a raise past what was asked for.

pub const AMD_VENDOR: u32 = 0x1002;
pub const NVIDIA_VENDOR: u32 = 0x10de;
pub const INTEL_VENDOR: u32 = 0x8086;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Vendor {
    Amd,
    Nvidia,
    Intel,
    Other,
}

/// Whether a chip is a card of its own or the processor's graphics, as far as
/// the name tells. `Unknown` leaves the decision to the device type.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Discrete,
    Integrated,
    Unknown,
}

/// What the model name tells about a desktop chip. Every flag is a ceiling or
/// a step the name earns; all-false is the old type-and-VRAM behaviour.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct PcGpu {
    pub vendor: Vendor,
    pub kind: Kind,
    /// A strong processor chip (Radeon 660M-8060S, Arc 130V/140V): a modest
    /// step up from weak, never ray tracing (the structures would come out of
    /// the system's memory - that lost the device, see `gpu_memory`).
    pub integrated_strong: bool,
    /// An older discrete generation (pre-RDNA2, GTX 10/16 and older, Arc
    /// A310/A380). Classification and log only: it never lowers a ceiling a
    /// player already had - only the memory the card carries caps it, as
    /// before this module existed.
    pub discrete_modest: bool,
    /// A first ray-tracing generation (RDNA2, RTX 20, Arc A). Also
    /// classification only: ray tracing traces exactly as before.
    pub rt_reduced: bool,
    /// An Intel chip of the legacy Windows Vulkan branch (HD/UHD/Iris, and
    /// any Intel name that does not tell an Arc): the stable driver profile.
    /// Arc cards and Arc integrated (Xe-LPG) are not legacy.
    pub intel_legacy: bool,
}

impl Default for Vendor {
    fn default() -> Self {
        Vendor::Other
    }
}

impl Default for Kind {
    fn default() -> Self {
        Kind::Unknown
    }
}

/// The name as words: lower case, `(tm)`/`(r)` and punctuation gone, so
/// `Intel(R) Arc(TM) A770 Graphics` and `Mesa Intel Arc B580` read alike.
fn words(name: &str) -> Vec<String> {
    name.to_ascii_lowercase()
        .replace("(tm)", " ")
        .replace("(r)", " ")
        .split(|c: char| !c.is_ascii_alphanumeric())
        .filter(|w| !w.is_empty())
        .map(str::to_string)
        .collect()
}

fn vendor_of(vendor: u32, words: &[String]) -> Vendor {
    match vendor {
        AMD_VENDOR => return Vendor::Amd,
        NVIDIA_VENDOR => return Vendor::Nvidia,
        INTEL_VENDOR => return Vendor::Intel,
        _ => {}
    }
    // OpenGL/ANGLE often report vendor 0: the name still tells
    let has = |w: &str| words.iter().any(|x| x == w);
    if has("amd") || has("radeon") || has("ati") {
        Vendor::Amd
    } else if has("nvidia") || has("geforce") || has("quadro") {
        Vendor::Nvidia
    } else if has("intel") || has("iris") || has("uhd") {
        Vendor::Intel
    } else {
        Vendor::Other
    }
}

/// The first model number after a marker word (`rx 7900`, `rtx 4070`,
/// `arc a770` gives 770 with its series letter), with any suffix letters.
fn model_after(words: &[String], marker: &str) -> Option<(Option<u8>, u32, String)> {
    let at = words.iter().position(|w| w == marker)?;
    let w = words.get(at + 1)?;
    let (series, rest) = match w.as_bytes().first() {
        Some(c @ (b'a' | b'b')) if w[1..].starts_with(|c: char| c.is_ascii_digit()) => {
            (Some(*c), &w[1..])
        }
        _ => (None, w.as_str()),
    };
    let digits: String = rest.chars().take_while(|c| c.is_ascii_digit()).collect();
    if digits.is_empty() {
        return None;
    }
    Some((
        series,
        digits.parse().ok()?,
        rest[digits.len()..].to_string(),
    ))
}

fn has(words: &[String], w: &str) -> bool {
    words.iter().any(|x| x == w)
}

/// The processor's Radeon chips strong enough for the step up: the same list
/// the first-start preset already called Medium (`first_graphics`), so the
/// preset and the ceiling stop disagreeing. The 740M and everything below
/// the list stays weak, as does the plain `Radeon Graphics`.
const STRONG_APU: [&str; 9] = [
    "660m", "680m", "760m", "780m", "880m", "890m", "8040s", "8050s", "8060s",
];

fn classify_amd(words: &[String]) -> PcGpu {
    let mut gpu = PcGpu {
        vendor: Vendor::Amd,
        ..Default::default()
    };
    if words.iter().any(|w| STRONG_APU.contains(&w.as_str())) {
        gpu.kind = Kind::Integrated;
        gpu.integrated_strong = true;
        return gpu;
    }
    if let Some((_, model, _)) = model_after(words, "rx") {
        // `RX Vega 11 Graphics` is the processor's; `Radeon RX Vega 64` a card
        if has(words, "vega") && model < 20 {
            gpu.kind = Kind::Integrated;
            return gpu;
        }
        gpu.kind = Kind::Discrete;
        // Polaris (4xx/5xx), Vega and RDNA1 (5xxx) predate RDNA2; the
        // 6xxxS laptop cards are RDNA2, the 7xxxS RDNA3
        gpu.discrete_modest = model < 6000;
        gpu.rt_reduced = (6000..7000).contains(&model);
        return gpu;
    }
    if has(words, "vega") {
        // Radeon RX Vega 56/64 (a card, modest) - the integrated Vega 3-11
        // was caught above or carries `graphics` with a small number
        let n = model_after(words, "vega").map(|(_, m, _)| m);
        gpu.kind = if n.is_some_and(|m| m >= 20) {
            Kind::Discrete
        } else {
            Kind::Integrated
        };
        gpu.discrete_modest = gpu.kind == Kind::Discrete;
        return gpu;
    }
    if let Some((_, model, _)) = model_after(words, "pro") {
        // Radeon Pro W6800 (RDNA2), W7800 (RDNA3); WX and older are modest
        gpu.kind = Kind::Discrete;
        gpu.discrete_modest = model < 6000;
        gpu.rt_reduced = (6000..7000).contains(&model);
        return gpu;
    }
    if has(words, "hd") || has(words, "firepro") {
        gpu.kind = Kind::Discrete;
        gpu.discrete_modest = true;
        return gpu;
    }
    // `Radeon Graphics`, `Radeon 610M`, `Vega 8 Graphics`, `8650G`: the
    // processor's, and not on the strong list
    if has(words, "graphics") || words.iter().any(|w| apu_shaped(w)) {
        gpu.kind = Kind::Integrated;
    }
    gpu
}

/// A word shaped like an APU model (`780m`, `8650g`, `8060s`).
fn apu_shaped(w: &str) -> bool {
    let (digits, suffix) = w.split_at(w.len().saturating_sub(1));
    !digits.is_empty()
        && digits.chars().all(|c| c.is_ascii_digit())
        && matches!((digits.len(), suffix), (3, "m") | (4, "s") | (4, "g"))
}

fn classify_nvidia(words: &[String]) -> PcGpu {
    let mut gpu = PcGpu {
        vendor: Vendor::Nvidia,
        ..Default::default()
    };
    if let Some((series, model, _)) = model_after(words, "rtx") {
        gpu.kind = Kind::Discrete;
        // RTX 20 is the first ray-tracing generation; the A-series
        // workstation cards (A4000 and kin, Ampere and newer) trace in full
        gpu.rt_reduced = series.is_none() && (2000..3000).contains(&model);
        return gpu;
    }
    if has(words, "gtx") || has(words, "gt") || has(words, "quadro") || has(words, "geforce") {
        gpu.kind = Kind::Discrete;
        gpu.discrete_modest = true;
    }
    gpu
}

fn classify_intel(words: &[String]) -> PcGpu {
    let mut gpu = PcGpu {
        vendor: Vendor::Intel,
        intel_legacy: true,
        ..Default::default()
    };
    if let Some((series, model, _)) = model_after(words, "arc") {
        match series {
            // Arc A/B cards: not the legacy driver branch. A is the first
            // ray-tracing generation; A310/A380 are small cards besides
            Some(b'a') => {
                gpu.kind = Kind::Discrete;
                gpu.intel_legacy = false;
                gpu.rt_reduced = true;
                gpu.discrete_modest = model <= 380;
            }
            Some(b'b') => {
                gpu.kind = Kind::Discrete;
                gpu.intel_legacy = false;
            }
            // `Arc 130V`/`140V` (and the 130T/140T desktop kin): Xe-LPG
            // integrated, strong, not legacy
            _ if matches!(model, 130 | 140) => {
                gpu.kind = Kind::Integrated;
                gpu.intel_legacy = false;
                gpu.integrated_strong = true;
            }
            _ => {}
        }
        return gpu;
    }
    if has(words, "arc") {
        // `Intel(R) Arc(TM) Graphics` with no model is Meteor Lake's
        // integrated Arc (a discrete Arc's name carries A770/B580): strong,
        // and not the legacy driver branch
        gpu.kind = Kind::Integrated;
        gpu.intel_legacy = false;
        gpu.integrated_strong = true;
        return gpu;
    }
    // HD, UHD, Iris (Xe included: the name does not tell its units, and it
    // is the legacy branch), `Intel Graphics`: the processor's, weak
    gpu.kind = Kind::Integrated;
    gpu
}

/// The class of a desktop chip from its vendor id and driver name. A name
/// that tells no model is unknown and changes nothing.
pub fn classify(vendor: u32, name: &str) -> PcGpu {
    let words = words(name);
    match vendor_of(vendor, &words) {
        Vendor::Amd => classify_amd(&words),
        Vendor::Nvidia => classify_nvidia(&words),
        Vendor::Intel => classify_intel(&words),
        Vendor::Other => PcGpu::default(),
    }
}

/// A strong processor chip by name alone (the first-start preset asks before
/// any device is open).
pub fn strong_integrated_name(name: &str) -> bool {
    classify(0, name).integrated_strong
}

/// Whether an Intel Vulkan adapter keeps the stable driver profile: the
/// legacy branch only. Arc cards and Arc integrated draw as asked, with the
/// remembered fallback as the net if a driver still goes down.
pub fn intel_legacy_vulkan(vendor: u32, name: &str) -> bool {
    vendor == INTEL_VENDOR && classify(vendor, name).intel_legacy
}

/// One line for the log: what the model name told, so a report from a real
/// machine says which class drew the picture.
pub fn describe(vendor: u32, name: &str) -> Option<String> {
    let gpu = classify(vendor, name);
    if gpu.vendor == Vendor::Other {
        return None;
    }
    let mut said = format!("{:?} {:?}", gpu.vendor, gpu.kind);
    if gpu.integrated_strong {
        said.push_str(", strong integrated (modest step, no ray tracing)");
    }
    if gpu.discrete_modest {
        said.push_str(", older generation (ceiling unchanged)");
    }
    if gpu.rt_reduced {
        said.push_str(", first ray-tracing generation (tracing unchanged)");
    }
    if gpu.intel_legacy {
        said.push_str(", legacy Intel (stable Vulkan profile)");
    }
    Some(said)
}

/// Which adapter of a hybrid machine draws: a card of its own over the
/// processor's graphics, then more of its own memory, then a strong
/// integrated chip over a weak one. Pure, so the choice is testable; the
/// caller logs the winner and this score. An OpenGL driver calls every chip
/// `Other`, so the name's kind counts there too.
pub fn adapter_score(
    device_type: wgpu::DeviceType,
    vendor: u32,
    name: &str,
    vram_mb: Option<u64>,
) -> i64 {
    let gpu = classify(vendor, name);
    let kind = match device_type {
        wgpu::DeviceType::DiscreteGpu => Kind::Discrete,
        wgpu::DeviceType::IntegratedGpu => Kind::Integrated,
        wgpu::DeviceType::Cpu => return i64::MIN / 2,
        _ => gpu.kind,
    };
    let base = match kind {
        Kind::Discrete => 100_000,
        Kind::Integrated => 50_000,
        Kind::Unknown => 10_000,
    };
    let memory = vram_mb.map_or(0, |v| (v.min(32_768) / 16) as i64);
    let strong = if gpu.integrated_strong { 500 } else { 0 };
    base + memory + strong
}

/// The upscaler a first start suggests for this chip, from what is actually
/// offered beside the game (`available`: the temporal upscalers whose DLLs
/// are there). Only ever a first-start suggestion: an existing choice is
/// never overwritten, and a chip that tells nothing keeps the standard one.
pub fn suggested_upscaler(vendor: u32, name: &str, available: &[&str]) -> Option<&'static str> {
    let gpu = classify(vendor, name);
    let offered = |u: &str| available.contains(&u);
    match gpu.vendor {
        Vendor::Nvidia if offered("dlss") => Some("dlss"),
        Vendor::Amd if offered("fsr3") => Some("fsr3"),
        // FSR 1 is the game's own shader: it runs on every chip here and
        // reconstructs better than the standard upscaler at the same scale
        Vendor::Amd | Vendor::Intel | Vendor::Nvidia => Some("fsr1"),
        Vendor::Other => None,
    }
}

/// The Linux driver behind a name/driver string, for the log only: RADV
/// (Mesa) or AMDVLK (AMD's own), which behave differently enough that a
/// report should say which one drew. Nothing is reordered by it.
pub fn linux_driver_label(name: &str, driver: &str, driver_info: &str) -> Option<&'static str> {
    let all = format!("{name} {driver} {driver_info}").to_ascii_lowercase();
    if all.contains("radv") || all.contains("radeonsi") {
        Some("RADV/radeonsi (Mesa)")
    } else if all.contains("amdvlk") || all.contains("amd open-source driver") {
        Some("AMDVLK (AMD)")
    } else if all.contains("anv") || all.contains("mesa intel") {
        Some("ANV (Mesa)")
    } else if all.contains("nouveau") || all.contains("nvk") {
        Some("NVK/nouveau (Mesa)")
    } else {
        None
    }
}

/// The line `gpu-adapter.cfg` remembers the chosen adapter by: its PCI
/// vendor and device ids (stable across starts and driver updates) and,
/// where a backend reports no ids (OpenGL), its name as the reserve.
pub fn saved_adapter_line(vendor: u32, device: u32, name: &str) -> String {
    format!("{vendor:04x}:{device:04x}:{}", name.trim())
}

/// Whether a remembered adapter line names this adapter: by vendor and
/// device id where both sides have them, else by the name.
pub fn saved_adapter_matches(line: &str, vendor: u32, device: u32, name: &str) -> bool {
    let mut f = line.trim().splitn(3, ':');
    let (v, d, n) = (
        f.next().unwrap_or(""),
        f.next().unwrap_or(""),
        f.next().unwrap_or(""),
    );
    let id = |s: &str| u32::from_str_radix(s, 16).unwrap_or(0);
    if vendor != 0 && device != 0 && id(v) != 0 && id(d) != 0 {
        return id(v) == vendor && id(d) == device;
    }
    !n.is_empty() && n.eq_ignore_ascii_case(name.trim())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn class(vendor: u32, name: &str) -> PcGpu {
        classify(vendor, name)
    }

    #[test]
    fn amd_cards_are_told_by_generation() {
        for (name, modest, rt) in [
            ("AMD Radeon RX 580 Series", true, false),
            ("AMD Radeon RX Vega 64", true, false),
            ("AMD Radeon RX 5700 XT", true, false),
            ("AMD Radeon RX 6600", false, true),
            ("AMD Radeon RX 6800S", false, true),
            ("AMD Radeon RX 7900 XT", false, false),
            ("AMD Radeon RX 7600M XT", false, false),
            ("AMD Radeon RX 9070 XT", false, false),
            (
                "AMD Radeon RX 7600 (radeonsi, navi33, LLVM 17.0.6, DRM 3.57, 6.8.0)",
                false,
                false,
            ),
        ] {
            let g = class(AMD_VENDOR, name);
            assert_eq!(
                (g.kind, g.discrete_modest, g.rt_reduced),
                (Kind::Discrete, modest, rt),
                "{name}"
            );
        }
    }

    #[test]
    fn amd_apus_strong_and_weak_are_told_apart() {
        for name in [
            "AMD Radeon 680M",
            "AMD Radeon 780M Graphics",
            "AMD Radeon 880M",
            "AMD Radeon 8060S",
        ] {
            let g = class(AMD_VENDOR, name);
            assert_eq!(
                (g.kind, g.integrated_strong),
                (Kind::Integrated, true),
                "{name}"
            );
        }
        for name in [
            "AMD Radeon(TM) Vega 8 Graphics",
            "AMD Radeon RX Vega 11 Graphics",
            "AMD Radeon(TM) Graphics",
            "AMD Radeon 610M",
            "AMD Radeon Graphics (radeonsi, renoir, LLVM 15.0.7, DRM 3.49, 6.2.0)",
        ] {
            let g = class(AMD_VENDOR, name);
            assert_eq!(
                (g.kind, g.integrated_strong),
                (Kind::Integrated, false),
                "{name}"
            );
        }
    }

    #[test]
    fn nvidia_cards_are_told_by_generation() {
        for (name, modest, rt) in [
            ("NVIDIA GeForce GTX 1080", true, false),
            ("NVIDIA GeForce GTX 1650", true, false),
            ("GeForce GT 530/PCIe/SSE2", true, false),
            ("NVIDIA GeForce RTX 2060", false, true),
            ("NVIDIA GeForce RTX 3060/PCIe/SSE2", false, false),
            ("NVIDIA GeForce RTX 4070 Laptop GPU", false, false),
            ("NVIDIA GeForce RTX 5090", false, false),
        ] {
            let g = class(NVIDIA_VENDOR, name);
            assert_eq!(
                (g.kind, g.discrete_modest, g.rt_reduced),
                (Kind::Discrete, modest, rt),
                "{name}"
            );
        }
    }

    #[test]
    fn intel_legacy_and_arc_are_told_apart() {
        for name in [
            "Intel(R) UHD Graphics 620",
            "Intel(R) UHD Graphics 730",
            "Intel(R) Iris(R) Xe Graphics",
            "Intel(R) HD Graphics 520",
            "Mesa Intel(R) Xe Graphics (TGL GT2)",
        ] {
            let g = class(INTEL_VENDOR, name);
            assert_eq!(
                (g.kind, g.integrated_strong, g.intel_legacy),
                (Kind::Integrated, false, true),
                "{name}"
            );
            assert!(intel_legacy_vulkan(INTEL_VENDOR, name), "{name}");
        }
        for (name, modest) in [
            ("Intel(R) Arc(TM) A380 Graphics", true),
            ("Intel(R) Arc(TM) A770 Graphics", false),
        ] {
            let g = class(INTEL_VENDOR, name);
            assert_eq!(
                (g.kind, g.discrete_modest, g.rt_reduced, g.intel_legacy),
                (Kind::Discrete, modest, true, false),
                "{name}"
            );
            assert!(!intel_legacy_vulkan(INTEL_VENDOR, name), "{name}");
        }
        let b = class(
            INTEL_VENDOR,
            "Mesa Intel(R) Arc(TM) B580 Graphics (BMG G21)",
        );
        assert_eq!(
            (b.kind, b.discrete_modest, b.rt_reduced, b.intel_legacy),
            (Kind::Discrete, false, false, false)
        );
        for name in [
            "Intel(R) Arc(TM) 140V GPU (16GB)",
            "Intel(R) Arc(TM) 130V GPU",
        ] {
            let g = class(INTEL_VENDOR, name);
            assert_eq!(
                (g.kind, g.integrated_strong, g.intel_legacy),
                (Kind::Integrated, true, false),
                "{name}"
            );
        }
        // an Intel name that tells nothing keeps the stable profile
        assert!(intel_legacy_vulkan(INTEL_VENDOR, "Intel Graphics"));
        assert!(!intel_legacy_vulkan(AMD_VENDOR, "AMD Radeon RX 6600"));
    }

    #[test]
    fn a_name_that_tells_nothing_changes_nothing() {
        for name in [
            "",
            "Unknown card",
            "Microsoft Basic Render Driver",
            "llvmpipe (LLVM 15.0.7, 256 bits)",
        ] {
            assert_eq!(class(0, name), PcGpu::default(), "{name}");
            assert_eq!(describe(0, name), None, "{name}");
        }
        // ANGLE names still tell the card
        let g = class(
            0,
            "ANGLE (AMD, AMD Radeon RX 7900 XT (0x0000744C) Direct3D11 vs_5_0 ps_5_0, D3D11-32.0.31041.1004)",
        );
        assert_eq!((g.vendor, g.kind), (Vendor::Amd, Kind::Discrete));
        assert!(strong_integrated_name("AMD Radeon 780M Graphics"));
        assert!(strong_integrated_name("Intel(R) Arc(TM) 140V GPU (16GB)"));
        assert!(!strong_integrated_name("Intel(R) Iris(R) Xe Graphics"));
    }

    #[test]
    fn a_hybrid_picks_the_card_then_the_memory() {
        use wgpu::DeviceType as D;
        let score = |t, v, n, m| adapter_score(t, v, n, m);
        // the card over the processor's graphics, however strong the APU
        assert!(
            score(
                D::DiscreteGpu,
                NVIDIA_VENDOR,
                "NVIDIA GeForce RTX 3050 Laptop GPU",
                Some(4096)
            ) > score(
                D::IntegratedGpu,
                AMD_VENDOR,
                "AMD Radeon 780M Graphics",
                None
            )
        );
        // between two cards, more of its own memory
        assert!(
            score(
                D::DiscreteGpu,
                AMD_VENDOR,
                "AMD Radeon RX 7900 XT",
                Some(20480)
            ) > score(
                D::DiscreteGpu,
                NVIDIA_VENDOR,
                "NVIDIA GeForce RTX 4070",
                Some(12288)
            )
        );
        // OpenGL calls every chip Other: the name still ranks them
        assert!(
            score(D::Other, 0, "AMD Radeon RX 580 Series", Some(8192))
                > score(D::Other, 0, "AMD Radeon 780M Graphics", None)
        );
        assert!(
            score(D::Other, 0, "AMD Radeon 780M Graphics", None)
                > score(D::Other, 0, "Intel(R) UHD Graphics 620", None)
        );
        assert!(
            score(D::Cpu, 0, "llvmpipe", None)
                < score(
                    D::IntegratedGpu,
                    INTEL_VENDOR,
                    "Intel(R) UHD Graphics 620",
                    None
                )
        );
    }

    #[test]
    fn the_suggested_upscaler_follows_the_chip_and_the_dlls() {
        assert_eq!(
            suggested_upscaler(
                NVIDIA_VENDOR,
                "NVIDIA GeForce RTX 4070",
                &["dlss", "fsr3", "taa"]
            ),
            Some("dlss")
        );
        assert_eq!(
            suggested_upscaler(NVIDIA_VENDOR, "NVIDIA GeForce RTX 4070", &["taa"]),
            Some("fsr1")
        );
        assert_eq!(
            suggested_upscaler(NVIDIA_VENDOR, "NVIDIA GeForce GTX 1080", &["taa"]),
            Some("fsr1")
        );
        assert_eq!(
            suggested_upscaler(AMD_VENDOR, "AMD Radeon RX 7900 XT", &["fsr3", "taa"]),
            Some("fsr3")
        );
        assert_eq!(
            suggested_upscaler(AMD_VENDOR, "AMD Radeon 780M Graphics", &["taa"]),
            Some("fsr1")
        );
        assert_eq!(
            suggested_upscaler(INTEL_VENDOR, "Intel(R) Arc(TM) A770 Graphics", &["taa"]),
            Some("fsr1")
        );
        assert_eq!(
            suggested_upscaler(0, "Apple M4 Pro", &["metalfx", "taa"]),
            None
        );
        assert_eq!(suggested_upscaler(0, "", &["taa"]), None);
    }

    #[test]
    fn a_saved_adapter_is_found_by_id_and_by_name_as_reserve() {
        let line = saved_adapter_line(0x10de, 0x28e0, "NVIDIA GeForce RTX 4070 Laptop GPU");
        assert!(saved_adapter_matches(
            &line,
            0x10de,
            0x28e0,
            "renamed by a driver"
        ));
        assert!(!saved_adapter_matches(
            &line,
            0x8086,
            0x46a6,
            "Intel(R) Iris(R) Xe Graphics"
        ));
        assert!(saved_adapter_matches(
            &line,
            0,
            0,
            "nvidia geforce rtx 4070 laptop gpu"
        ));
        assert!(!saved_adapter_matches("", 0x10de, 0x28e0, "x"));
        // real strings: Meteor Lake's Arc with no model is strong integrated,
        // a generic Radeon name tells nothing
        assert!(strong_integrated_name("Intel(R) Arc(TM) Graphics"));
        assert!(!intel_legacy_vulkan(0x8086, "Intel(R) Arc(TM) Graphics"));
        assert!(strong_integrated_name("AMD Radeon 8040S Graphics"));
        assert!(strong_integrated_name("AMD Radeon 780M (RADV PHOENIX)"));
        assert!(!strong_integrated_name("AMD Radeon(TM) Graphics"));
        assert!(!strong_integrated_name("AMD Radeon Graphics (RADV RENOIR)"));
        assert!(!strong_integrated_name("AMD Radeon 740M Graphics"));
    }

    #[test]
    fn the_linux_driver_is_named_for_the_log() {
        assert_eq!(
            linux_driver_label("AMD Radeon RX 7600 (radeonsi, navi33)", "", ""),
            Some("RADV/radeonsi (Mesa)")
        );
        assert_eq!(
            linux_driver_label("AMD Radeon RX 7900 XT", "radv", "Mesa 24.0"),
            Some("RADV/radeonsi (Mesa)")
        );
        assert_eq!(
            linux_driver_label("AMD Radeon RX 7900 XT", "amdvlk", ""),
            Some("AMDVLK (AMD)")
        );
        assert_eq!(
            linux_driver_label("Mesa Intel(R) Arc(TM) B580 Graphics (BMG G21)", "", ""),
            Some("ANV (Mesa)")
        );
        assert_eq!(linux_driver_label("NVIDIA GeForce RTX 4070", "", ""), None);
    }
}
