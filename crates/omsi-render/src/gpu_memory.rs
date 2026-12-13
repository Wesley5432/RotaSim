//! GPU dedicated-memory detection for the rendering backends.
//! The OpenGL and ANGLE paths may omit PCI IDs even on a discrete GPU.

use super::*;

/// The card's own memory in MB where the system tells it: Windows, through DXGI, for
/// whichever backend draws; Linux, through the DRM driver's sysfs (amdgpu; not
/// NVIDIA's own driver, whose memory [`vulkan_vram_mb`] reads from Vulkan instead).
fn dedicated_vram_mb(info: &wgpu::AdapterInfo) -> Option<u64> {
    #[cfg(windows)]
    unsafe {
        use windows::Win32::Graphics::Dxgi::{CreateDXGIFactory1, IDXGIFactory1};
        let f: IDXGIFactory1 = CreateDXGIFactory1().ok()?;
        let mut i = 0;
        let mut named = Vec::new();
        while let Ok(a) = f.EnumAdapters1(i) {
            i += 1;
            let Ok(d) = a.GetDesc1() else { continue };
            let mb = d.DedicatedVideoMemory as u64 >> 20;
            if mb == 0 {
                continue;
            }
            // OpenGL/ANGLE often report vendor/device as 0 even on a discrete GPU.
            // Prefer matching PCI IDs when they are available.
            if info.vendor != 0
                && info.device != 0
                && d.VendorId == info.vendor
                && d.DeviceId == info.device
            {
                return Some(mb);
            }
            // DXGI still knows the card's name. Use it only if it identifies exactly
            // one card; never borrow another card's budget on a multi-GPU PC.
            let dxgi_name = String::from_utf16_lossy(&d.Description);
            if (info.vendor == 0 || info.device == 0)
                && dxgi_names_card(
                    &info.name,
                    info.vendor,
                    dxgi_name.trim_end_matches('\0').trim(),
                    d.VendorId,
                    d.DeviceId,
                )
            {
                named.push((d.VendorId, d.DeviceId, mb));
            }
        }
        one_card(&named)
    }
    #[cfg(target_os = "linux")]
    {
        let hex = |p: std::path::PathBuf| {
            let t = std::fs::read_to_string(p).ok()?;
            u32::from_str_radix(t.trim().trim_start_matches("0x"), 16).ok()
        };
        for e in std::fs::read_dir("/sys/class/drm").ok()?.flatten() {
            // (card0, card1, ...; not their connectors, card1-DP-1)
            let name = e.file_name();
            let name = name.to_string_lossy();
            if !name.starts_with("card") || name.contains('-') {
                continue;
            }
            let dev = e.path().join("device");
            if hex(dev.join("vendor")) != Some(info.vendor)
                || hex(dev.join("device")) != Some(info.device)
            {
                continue;
            }
            let bytes = std::fs::read_to_string(dev.join("mem_info_vram_total"))
                .ok()
                .and_then(|t| t.trim().parse::<u64>().ok());
            if let Some(b) = bytes.filter(|b| *b > 0) {
                return Some(b >> 20);
            }
        }
        None
    }
    #[cfg(not(any(windows, target_os = "linux")))]
    {
        let _ = info;
        None
    }
}

#[cfg_attr(not(windows), allow(dead_code))]
fn angle_device_id(name: &str) -> Option<u32> {
    name.split("(0x")
        .nth(1)
        .and_then(|s| s.split(')').next())
        .and_then(|s| u32::from_str_radix(s, 16).ok())
}

fn chip_name(name: &str) -> &str {
    let name = name.trim();
    let name = name
        .strip_prefix("ANGLE (")
        .map_or(name, |rest| rest.split(", ").nth(1).unwrap_or(rest));
    let name = name.split(" (").next().unwrap_or(name);
    name.split('/').next().unwrap_or(name).trim()
}

#[cfg_attr(not(windows), allow(dead_code))]
fn dxgi_names_card(name: &str, gl_vendor: u32, dxgi_name: &str, vendor: u32, device: u32) -> bool {
    if dxgi_name.is_empty() || (gl_vendor != 0 && gl_vendor != vendor) {
        return false;
    }
    if name.trim_start().starts_with("ANGLE (") {
        return name.contains(dxgi_name) && angle_device_id(name) == Some(device);
    }
    let chip = chip_name(name).to_ascii_lowercase();
    let dxgi = dxgi_name.to_ascii_lowercase();
    !chip.is_empty() && (dxgi == chip || dxgi.ends_with(&format!(" {chip}")))
}

#[cfg_attr(not(windows), allow(dead_code))]
fn one_card(named: &[(u32, u32, u64)]) -> Option<u64> {
    let (first, rest) = named.split_first()?;
    rest.iter().all(|c| c == first).then_some(first.2)
}

fn shared_chip_by_name(name: &str) -> Option<bool> {
    let full = name.to_ascii_lowercase();
    if [
        "llvmpipe",
        "softpipe",
        "lavapipe",
        "swiftshader",
        "basic render",
        "software rasterizer",
    ]
    .iter()
    .any(|s| full.contains(s))
    {
        return Some(true);
    }
    let chip = chip_name(name)
        .to_ascii_lowercase()
        .replace("(tm)", " ")
        .replace("(r)", " ");
    let words: Vec<&str> = chip.split_whitespace().collect();
    let has = |w: &str| words.contains(&w);
    let apu_model = |w: &str| {
        let (digits, suffix) = if w.is_ascii() {
            w.split_at(w.len().saturating_sub(1))
        } else {
            ("", "")
        };
        digits.chars().all(|c| c.is_ascii_digit())
            && matches!((digits.len(), suffix), (3, "m") | (4, "s") | (4, "g"))
    };
    if [
        "mali",
        "immortalis",
        "adreno",
        "powervr",
        "tegra",
        "apple",
        "videocore",
    ]
    .iter()
    .any(|w| chip.contains(w))
    {
        Some(true)
    } else if has("intel") || has("iris") || has("uhd") {
        let arc_card = words.windows(2).any(|w| {
            w[0] == "arc"
                && w[1].len() > 1
                && w[1].starts_with(['a', 'b'])
                && w[1][1..].starts_with(|c: char| c.is_ascii_digit())
        });
        Some(!arc_card)
    } else if has("radeon") || has("amd") || has("ati") {
        Some(
            words.last() == Some(&"graphics") || (!has("rx") && words.iter().any(|w| apu_model(w))),
        )
    } else if has("geforce") || has("quadro") || has("nvidia") || has("rtx") || has("firepro") {
        Some(false)
    } else {
        None
    }
}

fn amd_opengl_on_windows(info: &wgpu::AdapterInfo) -> bool {
    let name = info.name.to_ascii_lowercase();
    cfg!(windows)
        && info.backend == wgpu::Backend::Gl
        && !name.contains("angle")
        && (name.contains("radeon") || name.starts_with("amd "))
}

pub(super) fn own_card_vram_mb(info: &wgpu::AdapterInfo, vram: Option<u64>) -> u64 {
    let card = match info.device_type {
        wgpu::DeviceType::DiscreteGpu => true,
        wgpu::DeviceType::Other => {
            info.backend == wgpu::Backend::Gl
                && picture(
                    info.backend,
                    info.device_type,
                    &info.name,
                    vram,
                    cfg!(target_os = "android"),
                    cfg!(target_os = "ios"),
                ) != Picture::Weak
        }
        _ => false,
    };
    vram.filter(|_| card).unwrap_or(0)
}

/// The largest device-local memory heap of a Vulkan adapter (MB).
#[cfg(target_os = "linux")]
fn vulkan_vram_mb(adapter: &wgpu::Adapter) -> Option<u64> {
    // SAFETY: the adapter outlives the borrow, and only its memory properties are read
    let hal = unsafe { adapter.as_hal::<wgpu::hal::api::Vulkan>() }?;
    // SAFETY: the physical device belongs to this instance
    let props = unsafe {
        hal.shared_instance()
            .raw_instance()
            .get_physical_device_memory_properties(hal.raw_physical_device())
    };
    props.memory_heaps[..props.memory_heap_count as usize]
        .iter()
        .filter(|h| h.flags.contains(ash::vk::MemoryHeapFlags::DEVICE_LOCAL))
        .map(|h| h.size >> 20)
        .max()
}

#[cfg(not(target_os = "linux"))]
fn vulkan_vram_mb(_adapter: &wgpu::Adapter) -> Option<u64> {
    None
}

pub fn card_vram_mb(adapter: &wgpu::Adapter) -> Option<u64> {
    let info = adapter.get_info();
    adapter_vram_mb(adapter, &info, adapter.memory_info().as_ref())
}

/// The card's own memory in MB: wgpu's report on DirectX 12 (the adapter's DXGI
/// `DedicatedVideoMemory`, the number [`dedicated_vram_mb`] reads), else what the system
/// tells. (wgpu's Vulkan report sums every device-local heap where [`vulkan_vram_mb`] takes
/// the largest, and Metal's is the working set the system recommends, not the card's own
/// memory: those keep their own paths, so the texture budgets stay as they were.)
pub(super) fn adapter_vram_mb(
    adapter: &wgpu::Adapter,
    info: &wgpu::AdapterInfo,
    mem: Option<&wgpu::AdapterMemoryInfo>,
) -> Option<u64> {
    match mem {
        Some(m) if info.backend == wgpu::Backend::Dx12 => Some(m.dedicated_bytes >> 20),
        _ => dedicated_vram_mb(info).or_else(|| vulkan_vram_mb(adapter)),
    }
}

/// What the driver says it really hands out (MB): the memory budget, the amount the
/// adapter may take all together. None where nothing is told, as on the older phones
/// whose allowance stays the 1000 MB guess (#323).
fn budget_mb(mem: Option<&wgpu::AdapterMemoryInfo>) -> Option<u64> {
    let m = mem?;
    let budget = m.budget_bytes? >> 20;
    (budget > 0).then_some(budget)
}

/// The machine's memory (MB) the program told (`set_system_memory_mb`); 0: not told.
static SYSTEM_MB: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);

/// The machine's memory in MB, for the texture allowance of a graphics chip that shares it.
pub fn set_system_memory_mb(mb: u64) {
    SYSTEM_MB.store(mb, std::sync::atomic::Ordering::Relaxed);
}

fn system_memory_mb() -> Option<u64> {
    Some(SYSTEM_MB.load(std::sync::atomic::Ordering::Relaxed)).filter(|m| *m > 0)
}

/// A shared chip's texture cap (MB): a tenth of the RAM, at least 1000 (#2720). Below 8 GB
/// an eighth of it, at least 256: the processor's graphics take their textures from the
/// same memory as the system and the game, and 1000 MB of a 4 GB laptop left them too
/// little - it paged at every new tile, or the system closed the game.
fn shared_cap_mb(ram: Option<u64>) -> Option<u64> {
    ram.map(|r| {
        if r < 8_000 {
            (r / 8).max(256)
        } else {
            (r / 10).max(1000)
        }
    })
}

/// Conservative texture allowance in MB, distinct from physical VRAM.
/// Low-memory discrete GPUs need room for render targets and driver allocations.
pub(super) fn texture_allowance_mb(
    info: &wgpu::AdapterInfo,
    vram: Option<u64>,
    mem: Option<&wgpu::AdapterMemoryInfo>,
) -> u64 {
    allowance_with_ram(info, vram, mem, system_memory_mb())
}

fn allowance_with_ram(
    info: &wgpu::AdapterInfo,
    vram: Option<u64>,
    mem: Option<&wgpu::AdapterMemoryInfo>,
    ram: Option<u64>,
) -> u64 {
    let discrete_allowance = |fallback| {
        vram.filter(|v| *v >= 512).map_or(fallback, |v| {
            if v <= 2560 {
                v * 35 / 100
            } else if v <= 6144 {
                (v / 2).min(1600)
            } else {
                v * 3 / 10
            }
        })
    };
    match info.device_type {
        wgpu::DeviceType::DiscreteGpu => discrete_allowance(1600),
        wgpu::DeviceType::IntegratedGpu if info.backend == wgpu::Backend::Metal => 3000,
        // (an APU's memory is the system's own and its driver tells how much it really
        // hands out: 1000 was a guess for the chips that report nothing, and on a desktop
        // APU with 11 GB of budget it kept a mod's 4k livery on its low mip levels -
        // the discrete branch's 3/10 share now, up to 4000)
        wgpu::DeviceType::IntegratedGpu | wgpu::DeviceType::VirtualGpu => {
            let guess = 1000;
            let from_budget = budget_mb(mem)
                .filter(|b| *b >= 2_600)
                .map_or(guess, |b| (b * 3 / 10).min(4_000));
            shared_cap_mb(ram).map_or(from_budget, |c| from_budget.min(c))
        }
        _ => discrete_allowance(800),
    }
}

/// How much lighter than the settings ask a chip draws.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Picture {
    /// a small or shared chip: no SSAO (unless asked for, cheap), no MSAA, shadow maps of
    /// at most 1024, no ray tracing
    Weak,
    /// a card of up to 4 GB: cheap SSAO in `auto`, at most 2x MSAA and 2048 shadow maps,
    /// ray tracing reduced
    Modest,
    /// an iPhone's or an iPad's chip: like a modest card, but the ambient occlusion stays
    /// cheap even when asked for (the thermal budget of a phone)
    Ios,
    /// a flagship phone chip on Android (a Snapdragon's Adreno 730 or newer, a Mali
    /// G710 or newer, an Immortalis): what the preset asked for,
    /// capped at 2x MSAA, 2048 shadow maps, 8x anisotropy and cheap SSAO; never ray
    /// tracing or the street light in `auto` (a phone's thermal budget, however fast the
    /// chip benchmarks)
    FlagshipAndroid,
    /// a middle Mali on Android (G57-G78, G610/G615): 2048 shadow maps, 4x anisotropy,
    /// cheap ambient occlusion only when asked for, puddle reflections; no MSAA and no
    /// ray tracing (the name does not tell the core count, so the step up is small)
    MidAndroid,
    /// a strong processor chip on a desktop (Radeon 660M-8060S, Arc 130V/140V, see
    /// `pc_gpu`): like a modest card - at most 2x MSAA, 2048 shadow maps, 8x
    /// anisotropy, cheap ambient occlusion, puddle reflections - but never ray
    /// tracing, whose structures would come out of the system's memory. It used to
    /// draw as the weakest chip there is, capped like a Vega 8
    IntegratedStrong,
    AsAsked,
}

/// The Adreno model a driver name tells (`Adreno (TM) 830`, `Adreno 740`), if any. Pure,
/// so the classification is testable without a phone. A name that is not an Adreno's, or
/// an Adreno with no number, tells nothing.
fn parse_adreno_model(name: &str) -> Option<u32> {
    let lower = name.to_ascii_lowercase();
    let rest = lower.split("adreno").nth(1)?;
    // the first run of at least three digits after the word (skipping "(tm)" and the like)
    let mut digits = String::new();
    for c in rest.chars() {
        if c.is_ascii_digit() {
            digits.push(c);
        } else if !digits.is_empty() {
            break;
        }
    }
    (digits.len() >= 3).then(|| digits.parse().ok()).flatten()
}

/// A flagship Snapdragon's Adreno (730 and up: the 8 Gen 2's chip and newer). The 720
/// (7 Gen 3) and the 650 stay on the weak profile: fast in a benchmark is not the same
/// as holding it for a whole drive, and this tier is deliberately conservative.
fn flagship_adreno(name: &str) -> bool {
    parse_adreno_model(name).is_some_and(|m| m >= 730)
}

/// A small or shared graphics chip (the processor's graphics outside a Mac, a phone, a
/// card of up to 2.5 GB, on OpenGL one whose name tells it shared or whose memory nothing
/// tells) is a weak one; a card of up to 4 GB a modest one; an iPhone's or an iPad's its
/// own; a flagship phone chip on Android its own (it used to draw as the weakest chip
/// there is), a middle Mali a small step above weak. `android` and `ios` are parameters, not `cfg!`, so a desktop test can ask
/// what a phone would get. (The settings' "High" on such a machine ran out of memory or
/// at a dozen frames a second.)
/// An Android chip whose name no table here knows: not a Mali with a model,
/// not an Adreno with a model. It gets the neutral middle picture.
fn unknown_android_chip(name: &str) -> bool {
    crate::mali::parse_mali_model(name).is_none() && parse_adreno_model(name).is_none()
}

fn picture(
    backend: wgpu::Backend,
    device_type: wgpu::DeviceType,
    name: &str,
    vram: Option<u64>,
    android: bool,
    ios: bool,
) -> Picture {
    let gl = backend == wgpu::Backend::Gl;
    if android {
        // (on OpenGL the SSAO pipelines are not built at all and the driver is the old
        // one: a flagship stays weak there rather than half-unlocked)
        if gl {
            return Picture::Weak;
        }
        return if flagship_adreno(name)
            || crate::mali::mali_class(name) == crate::mali::MaliClass::Flagship
        {
            Picture::FlagshipAndroid
        } else if crate::mali::mali_class(name) == crate::mali::MaliClass::Mid
            || unknown_android_chip(name)
        {
            // a chip no table knows (Xclipse, a new Adreno/Mali) starts in
            // the neutral middle, not at the minimum; a known weak model
            // (Mali-G52, Adreno 610) keeps the weak picture it had
            Picture::MidAndroid
        } else {
            Picture::Weak
        };
    }
    if ios {
        return if gl { Picture::Weak } else { Picture::Ios };
    }
    let shared = if gl { shared_chip_by_name(name) } else { None };
    let pc = crate::pc_gpu::classify(0, name);
    // a strong processor chip earns its step up by name on Vulkan/DirectX 12;
    // on OpenGL its old driver keeps it weak (Claude's patch for this front),
    // and a Mac's chip is not one of these names and keeps its own path
    if device_type == wgpu::DeviceType::IntegratedGpu
        && !gl
        && backend != wgpu::Backend::Metal
        && pc.integrated_strong
    {
        return Picture::IntegratedStrong;
    }
    let weak = (gl && (shared == Some(true) || vram.is_none()))
        || (device_type == wgpu::DeviceType::IntegratedGpu && backend != wgpu::Backend::Metal)
        || vram.is_some_and(|v| v <= 2560);
    if weak {
        Picture::Weak
    } else if vram.is_some_and(|v| v <= 4200) {
        // (an older discrete generation - RX 580, GTX 1080, Arc A380 - is
        // classified and logged in pc_gpu, but its ceiling is NOT lowered by
        // generation: a player who already had good graphics on it keeps
        // them, and only the memory it carries caps it, as before)
        Picture::Modest
    } else {
        Picture::AsAsked
    }
}

/// The ambient occlusion's quality as resolved for a chip: off, cheap (a quarter of the
/// picture's pixels, 8 samples) or full (half the pixels, 12 samples; ssao.wgsl).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
pub enum AoQuality {
    #[default]
    Off,
    Cheap,
    Full,
}

impl AoQuality {
    /// The divisor of the picture's size the AO is worked out at (0 when off).
    pub fn divisor(self) -> u32 {
        match self {
            AoQuality::Off => 0,
            AoQuality::Cheap => 4,
            AoQuality::Full => 2,
        }
    }

    /// The hemisphere samples a pixel takes (0 when off).
    pub fn samples(self) -> u32 {
        match self {
            AoQuality::Off => 0,
            AoQuality::Cheap => 8,
            AoQuality::Full => 12,
        }
    }

    /// One step lighter (the governor's ladder): full to cheap to off.
    pub fn lighter(self) -> AoQuality {
        match self {
            AoQuality::Full => AoQuality::Cheap,
            _ => AoQuality::Off,
        }
    }
}

/// The `ssao` setting: `auto` (the chip decides), `on` (asked for, capped where a chip
/// cannot hold the full one) or `off`. The old boolean file migrates 1 to `auto` and 0
/// to `off` (settings.rs), so nobody who had it on loses it and nobody who had it off
/// gets it back.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum AoMode {
    #[default]
    Auto,
    On,
    Off,
}

impl AoMode {
    pub fn parse(v: &str) -> AoMode {
        match v.trim().to_ascii_lowercase().as_str() {
            "on" | "1" | "true" | "yes" => AoMode::On,
            "off" | "0" | "false" | "no" => AoMode::Off,
            _ => AoMode::Auto,
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            AoMode::Auto => "auto",
            AoMode::On => "on",
            AoMode::Off => "off",
        }
    }
}

/// The ambient occlusion a chip draws for a setting, pure: `auto` is full on a card of
/// its own, cheap on a modest card, a flagship phone chip and an iPhone, and off on a
/// weak chip and a middle Mali; `on` is respected where it is safe - cheap on a weak desktop chip, a
/// flagship and an iPhone, full on a modest card - and stays off where it is not
/// (OpenGL, the Intel-safe profile, an Android chip that is not a flagship: those
/// arrive here as `ao_max` off, see [`ceiling_for`]). `ao_max` caps the result.
fn ao_for(picture: Picture, mode: AoMode, ao_max: AoQuality) -> AoQuality {
    let asked = match (picture, mode) {
        (_, AoMode::Off) => AoQuality::Off,
        (Picture::AsAsked, _) => AoQuality::Full,
        (Picture::Modest, AoMode::Auto) => AoQuality::Cheap,
        (Picture::Modest, AoMode::On) => AoQuality::Full,
        (Picture::Ios | Picture::FlagshipAndroid, _) => AoQuality::Cheap,
        (Picture::IntegratedStrong, AoMode::Auto) => AoQuality::Cheap,
        (Picture::IntegratedStrong, AoMode::On) => AoQuality::Full,
        // a middle Mali: cheap only when asked for, off in `auto`
        (Picture::MidAndroid, AoMode::Auto) => AoQuality::Off,
        (Picture::MidAndroid, AoMode::On) => AoQuality::Cheap,
        (Picture::Weak, AoMode::Auto) => AoQuality::Off,
        (Picture::Weak, AoMode::On) => AoQuality::Cheap,
    };
    asked.min(ao_max)
}

/// What ray tracing may cost on a chip at an output size: the reflections' divisor (one
/// ray per `refl_div` x `refl_div` pixels) and how far meshes are traced. A modest card,
/// or an output over about 3.7 megapixels (a 4K picture traced 8.3 million shadow and
/// occlusion rays a frame), traces the reflections at a third and the scene to 280 m;
/// a card of its own at up to 1440p is exactly as it was. Pure; decided when the ray
/// tracer first draws (the output size is not known when the device opens) and kept for
/// the session, as ray tracing itself is a next-start setting.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct RtGate {
    pub refl_div: u32,
    pub range: f32,
}

pub(crate) fn rt_gate(modest: bool, pixels: u64, refl_full: bool) -> RtGate {
    let reduced = modest || pixels > 3_700_000;
    RtGate {
        refl_div: if refl_full {
            1
        } else if reduced {
            3
        } else {
            2
        },
        range: if reduced { 280.0 } else { 420.0 },
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Ceiling {
    pub msaa: u32,
    /// Whether any ambient occlusion may run at all (`ao_max` is not off).
    pub ssao: bool,
    /// The most ambient occlusion this chip may draw, however it is asked for.
    pub ao_max: AoQuality,
    /// What `ssao=auto` resolves to on this chip.
    pub ao_auto: AoQuality,
    pub shadow_size: u32,
    pub sample_counts: u32,
    pub puddle_reflections: bool,
    /// The most anisotropic filtering this chip may draw with.
    pub anisotropy: u16,
    /// Whether ray tracing may run at all (never on Android or a weak chip).
    pub ray_tracing: bool,
    /// Whether ray tracing is reduced whatever the output size (a modest card).
    pub rt_reduced: bool,
    /// Whether SMAA may run (its three full-screen passes are a weak chip's
    /// bandwidth spent on edges: FXAA's one pass stands in there, post_aa.rs).
    pub smaa: bool,
}

impl Ceiling {
    /// The most samples up to `wanted` the device's targets take, whatever the chip's
    /// ceiling (the player's explicit choice: see `Renderer::rebuild_with`).
    pub fn supported_msaa(&self, wanted: u32) -> u32 {
        [8, 4, 2, 1]
            .into_iter()
            .filter(|&n| n <= wanted.max(1))
            .find(|&n| self.sample_counts & n != 0)
            .unwrap_or(1)
    }

    pub fn msaa_for(&self, wanted: u32) -> u32 {
        let usable = |n: u32| n <= self.msaa && self.sample_counts & n != 0;
        [1, 2, 4, 8]
            .into_iter()
            .filter(|&n| n >= wanted && usable(n))
            .min()
            .or_else(|| [8, 4, 2, 1].into_iter().find(|&n| usable(n)))
            .unwrap_or(1)
    }

    /// The ambient occlusion this chip draws for a setting (see [`ao_for`]).
    pub fn ao_for(&self, mode: AoMode) -> AoQuality {
        match mode {
            AoMode::Auto => self.ao_auto,
            AoMode::Off => AoQuality::Off,
            // `on` asks for the full one, capped at what the chip may hold; where
            // `auto` already gives the full one there is nothing more to ask.
            AoMode::On => AoQuality::Full.min(self.ao_max),
        }
    }
}

pub(super) fn ceiling(info: &wgpu::AdapterInfo, vram: Option<u64>, explicit: bool) -> Ceiling {
    ceiling_for(
        info.backend,
        info.device_type,
        &info.name,
        vram,
        amd_opengl_on_windows(info),
        cfg!(target_os = "android"),
        cfg!(target_os = "ios"),
        explicit,
    )
}

fn ceiling_for(
    backend: wgpu::Backend,
    device_type: wgpu::DeviceType,
    name: &str,
    vram: Option<u64>,
    amd_gl: bool,
    android: bool,
    ios: bool,
    explicit: bool,
) -> Ceiling {
    let gl = backend == wgpu::Backend::Gl;
    let sample_counts = 1 | 2 | 4 | 8;
    // the player's explicit choice is never lightened by a chip ceiling
    // (the ceiling is the first-start default and protection); the crash
    // protections - MSAA on AMD's OpenGL driver for Windows, AO's pipelines
    // not built on OpenGL, no ray tracing on Android nor on the processor's
    // graphics - still hold
    if omsi_cfg::flags::OMSI_FULL_GPU.is_set() || explicit {
        // (ray tracing on a processor's chip, however strong, builds the scene's
        // acceleration structures in the system's memory: with Enhanced+ it ran out
        // and lost the device at a few frames a second (680M, 780M, Arc - see
        // `lighter_picture_on`). A crash protection, not a quality ceiling: only
        // OMSI_FULL_GPU lifts it)
        let integrated = device_type == wgpu::DeviceType::IntegratedGpu
            && !omsi_cfg::flags::OMSI_FULL_GPU.is_set();
        return Ceiling {
            msaa: if amd_gl { 1 } else { 8 },
            ssao: !gl,
            ao_max: if gl { AoQuality::Off } else { AoQuality::Full },
            ao_auto: if gl { AoQuality::Off } else { AoQuality::Full },
            shadow_size: 8192,
            sample_counts,
            puddle_reflections: true,
            anisotropy: 16,
            ray_tracing: !android && !integrated,
            rt_reduced: false,
            smaa: true,
        };
    }
    let msaa = if amd_gl { 1 } else { 8 };
    let pic = picture(backend, device_type, name, vram, android, ios);
    // (the most AO the chip may hold: none on OpenGL - its pipelines are not built -
    // none on an Android chip that is not a flagship or a middle Mali, cheap on a weak
    // desktop chip that was asked for it, on a flagship, a middle Mali and an iPhone,
    // the full one elsewhere)
    let ao_max =
        if gl || (android && !matches!(pic, Picture::FlagshipAndroid | Picture::MidAndroid)) {
            AoQuality::Off
        } else {
            match pic {
                Picture::Weak | Picture::Ios | Picture::FlagshipAndroid | Picture::MidAndroid => {
                    AoQuality::Cheap
                }
                // (a strong integrated chip asked for AO gets the full one,
                // as a modest card does; `auto` still gives it the cheap one)
                Picture::Modest | Picture::IntegratedStrong | Picture::AsAsked => AoQuality::Full,
            }
        };
    let ao_auto = ao_for(pic, AoMode::Auto, ao_max);
    let base = Ceiling {
        msaa,
        ssao: ao_max != AoQuality::Off,
        ao_max,
        ao_auto,
        shadow_size: 8192,
        sample_counts,
        puddle_reflections: true,
        anisotropy: 16,
        ray_tracing: !android,
        rt_reduced: false,
        smaa: true,
    };
    match pic {
        Picture::Weak => Ceiling {
            msaa: 1,
            shadow_size: 1024,
            puddle_reflections: false,
            // (anisotropy was uncapped here: a High preset put 16x on a weak
            // Mali; the phone default of 4 is the ceiling now)
            anisotropy: 4,
            ray_tracing: false,
            smaa: false,
            ..base
        },
        Picture::Modest => Ceiling {
            msaa: msaa.min(2),
            shadow_size: 2048,
            rt_reduced: true,
            ..base
        },
        Picture::Ios => Ceiling {
            msaa: msaa.min(2),
            shadow_size: 2048,
            rt_reduced: true,
            ..base
        },
        Picture::FlagshipAndroid => Ceiling {
            msaa: msaa.min(2),
            shadow_size: 2048,
            anisotropy: 8,
            ray_tracing: false,
            ..base
        },
        Picture::MidAndroid => Ceiling {
            msaa: 1,
            shadow_size: 2048,
            anisotropy: 4,
            ray_tracing: false,
            ..base
        },
        // (like a modest card - 16x anisotropy included - but never ray
        // tracing: its structures would come out of the system's memory)
        Picture::IntegratedStrong => Ceiling {
            msaa: msaa.min(2),
            shadow_size: 2048,
            ray_tracing: false,
            ..base
        },
        // (a first ray-tracing generation - RDNA2, RTX 20, Arc A - is
        // classified in pc_gpu but traces exactly as before: no ceiling in
        // this front lowers a picture a player already had)
        Picture::AsAsked => base,
    }
}

/// The anisotropy drawn with: 16 where a temporal upscaler that wants it runs, else as
/// asked, never past the chip's ceiling.
fn anisotropy_with_temporal(asked: u16, ceiling: u16, temporal_wants_full: bool) -> u16 {
    if temporal_wants_full {
        16.min(ceiling)
    } else {
        asked.min(ceiling)
    }
}

/// The settings `options` lightened for this chip (see [`picture`]); SSAO is off on OpenGL
/// whatever its memory (#422), and MSAA on AMD's OpenGL driver for Windows. OMSI_FULL_GPU=1
/// keeps the settings as they are.
pub(super) fn lighter_picture(
    info: &wgpu::AdapterInfo,
    vram: Option<u64>,
    options: RenderOptions,
) -> RenderOptions {
    lighter_picture_on(
        info,
        vram,
        options,
        cfg!(target_os = "android"),
        cfg!(target_os = "ios"),
    )
}

fn lighter_picture_on(
    info: &wgpu::AdapterInfo,
    vram: Option<u64>,
    options: RenderOptions,
    android: bool,
    ios: bool,
) -> RenderOptions {
    let ceiling = ceiling_for(
        info.backend,
        info.device_type,
        &info.name,
        vram,
        amd_opengl_on_windows(info),
        android,
        ios,
        options.explicit_graphics,
    );
    let ao = ceiling.ao_for(options.ssao_mode);
    // (DLSS and FSR 3 on Windows reconstruct from a smaller picture: their own guidance
    // is the full 16x anisotropy with the mip bias, whatever the preset left it at; the
    // chip's ceiling still caps it, and no other upscaler - and no phone - is raised)
    let anisotropy = anisotropy_with_temporal(
        options.anisotropy,
        ceiling.anisotropy,
        cfg!(windows)
            && matches!(
                options.temporal.map(|t| t.upscaler),
                Some(TemporalUpscaler::Dlss | TemporalUpscaler::Fsr3)
            ),
    );
    let options = RenderOptions {
        ssao: ao != AoQuality::Off,
        ssao_quality: ao,
        anisotropy,
        ray_tracing: options.ray_tracing && ceiling.ray_tracing,
        rt_gi: options.rt_gi && ceiling.ray_tracing,
        rt_reduced: ceiling.rt_reduced,
        ..options
    };
    if omsi_cfg::flags::OMSI_FULL_GPU.is_set() {
        return options;
    }
    if options.explicit_graphics {
        log::info!(
            "{}: the player's explicit graphics choice stands - no chip ceiling lightens it",
            info.name
        );
        // (the one crash protection left: MSAA closes the game on AMD's
        // OpenGL driver for Windows, whatever was asked for)
        return if amd_opengl_on_windows(info) && options.msaa > 1 {
            RenderOptions { msaa: 1, ..options }
        } else {
            options
        };
    }
    let options = if amd_opengl_on_windows(info) && options.msaa > 1 {
        log::warn!(
            "{}: no MSAA on AMD's OpenGL driver, which closes the game with it (OMSI_FULL_GPU=1 keeps the settings)",
            info.name
        );
        RenderOptions { msaa: 1, ..options }
    } else {
        options
    };
    match picture(
        info.backend,
        info.device_type,
        &info.name,
        vram,
        android,
        ios,
    ) {
        Picture::Weak => {
            log::warn!(
                "{}: a small or shared graphics chip - no MSAA, no puddle reflections, no ray tracing, shadow maps of at most 1024{} (OMSI_FULL_GPU=1 keeps the settings)",
                info.name,
                if ao == AoQuality::Off {
                    ", no ambient occlusion"
                } else {
                    ", cheap ambient occlusion as asked for"
                }
            );
            // (ray tracing too: the processor's graphics of the newer laptops - Radeon 680M
            // and 780M, Intel Arc - offer ray queries, but the scene's acceleration structures
            // come out of the system's memory, and with the rest of Enhanced+ on a shared chip
            // they ran it out of memory and lost the device, at a few frames a second)
            RenderOptions {
                msaa: 1,
                shadow_size: options.shadow_size.min(1024),
                street_light: options.street_light.or(Some(false)),
                puddle_reflections: false,
                ..options
            }
        }
        Picture::Modest | Picture::Ios => {
            log::info!(
                "{}: {} MB of its own - at most 2x MSAA and 2048 shadow maps, ambient occlusion {:?} (OMSI_FULL_GPU=1 keeps the settings)",
                info.name,
                vram.unwrap_or(0),
                ao
            );
            RenderOptions {
                msaa: options.msaa.min(2),
                shadow_size: options.shadow_size.min(2048),
                street_light: options.street_light.or(Some(false)),
                ..options
            }
        }
        Picture::FlagshipAndroid => {
            log::info!(
                "{}: a flagship phone chip - at most 2x MSAA, 2048 shadow maps and 8x anisotropy, cheap ambient occlusion, puddle reflections as asked, no ray tracing (OMSI_FULL_GPU=1 keeps the settings)",
                info.name
            );
            RenderOptions {
                msaa: options.msaa.min(2),
                shadow_size: options.shadow_size.min(2048),
                // (the street light's bounce is a phone's thermal budget spent on a
                // second full picture a frame: `auto` stays off even here)
                street_light: options.street_light.or(Some(false)),
                ..options
            }
        }
        Picture::MidAndroid => {
            log::info!(
                "{}: a middle Mali - no MSAA, 2048 shadow maps and 4x anisotropy, cheap ambient occlusion only when asked for, puddle reflections as asked, no ray tracing (OMSI_FULL_GPU=1 keeps the settings)",
                info.name
            );
            RenderOptions {
                msaa: 1,
                shadow_size: options.shadow_size.min(2048),
                street_light: options.street_light.or(Some(false)),
                ..options
            }
        }
        Picture::IntegratedStrong => {
            log::info!(
                "{}: a strong processor chip - at most 2x MSAA and 2048 shadow maps, SMAA, 16x anisotropy, ambient occlusion {:?}, puddle reflections as asked, no ray tracing (OMSI_FULL_GPU=1 keeps the settings)",
                info.name,
                ao
            );
            RenderOptions {
                msaa: options.msaa.min(2),
                shadow_size: options.shadow_size.min(2048),
                street_light: options.street_light.or(Some(false)),
                ..options
            }
        }
        Picture::AsAsked => options,
    }
}

/// What the game holds on the graphics card now (bytes), see [`Renderer::gpu_memory`].
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct GpuMemory {
    /// Every texture of the scene.
    pub textures: u64,
    /// The meshes' vertex and index buffers.
    pub meshes: u64,
    /// Everything else: the render targets and shadow maps, the uniform and instance
    /// buffers, the driver's own - and, as the driver counts, the room wgpu's allocator
    /// holds free in its blocks (see [`Renderer::gpu_memory`]).
    pub other: u64,
    /// What the driver lets the game have now (the DXGI or Vulkan memory budget, Metal's
    /// recommended working set), where it tells.
    pub budget: Option<u64>,
    /// `other` is the driver's own count less the textures and meshes; without one it is
    /// the render targets' and shadow maps' size worked out.
    pub measured: bool,
}

impl GpuMemory {
    pub fn total(&self) -> u64 {
        self.textures + self.meshes + self.other
    }

    /// What the game may hold on the card: `limit` (bytes, 0 = none set) and nine tenths of
    /// the driver's budget, the smaller; 0 = no bound known.
    pub fn cap(&self, limit: u64) -> u64 {
        match (limit, self.budget.map(|b| b / 10 * 9)) {
            (0, None) => 0,
            (0, Some(b)) => b,
            (l, None) => l,
            (l, Some(b)) => l.min(b),
        }
    }
}

/// The driver's last counts (see [`Renderer::gpu_memory`]).
#[derive(Default)]
pub(crate) struct Seen {
    at: Option<std::time::Instant>,
    /// The last three seconds' `other`, newest last.
    other: Vec<u64>,
    budget: Option<u64>,
    measured: bool,
}

impl Seen {
    /// The driver's count taken in: `used`, where it tells one, less `counted`, the textures
    /// and meshes of this moment - the room the allocator holds free in its blocks stays in
    /// the rest (see [`Renderer::gpu_memory`]); where it tells nothing, the targets `worked_out`.
    fn take(&mut self, used: Option<u64>, counted: u64, worked_out: impl FnOnce() -> u64) {
        self.measured = used.is_some();
        self.note(used.map_or_else(worked_out, |used| used.saturating_sub(counted)));
    }

    fn note(&mut self, other: u64) {
        if self.other.len() == 3 {
            self.other.remove(0);
        }
        self.other.push(other);
    }

    /// What the card holds: the textures and meshes as counted now, the rest the least of the
    /// last three counts.
    fn memory(&self, textures: u64, meshes: u64) -> GpuMemory {
        GpuMemory {
            textures,
            meshes,
            other: self.other.iter().copied().min().unwrap_or(0),
            budget: self.budget,
            measured: self.measured,
        }
    }
}

impl Renderer {
    /// What the game holds on the graphics card now: the textures and meshes as counted, and
    /// the rest as the driver tells it (DirectX 12, Vulkan with VK_EXT_memory_budget, Metal),
    /// asked at most once a second: its count less the textures and meshes of that moment.
    /// The room wgpu's allocator holds free in its blocks is in the rest: DirectX 12 and
    /// Vulkan suballocate from blocks and give a block back only once it is empty, so a
    /// texture made smaller leaves a hole the driver still counts - and taken out of the rest
    /// the holes grew to half of a 12 GB card while the total sat under the bound (#2295).
    /// The rest is the least of the last three seconds' counts, and the textures count as they
    /// are now: a texture made smaller is out of the total at once, while the driver's count
    /// falls only once the GPU let the bytes go, or not at all while they are a hole in a
    /// block - so the budget pass's next looks, within the second the count stands, do not
    /// take the same excess out again, and a hole counts once the count has stood for three
    /// seconds, as the card holds it still. Where the driver tells nothing (OpenGL), the
    /// render targets and shadow maps are worked out from their sizes.
    pub fn gpu_memory(&self, scene: &Scene) -> GpuMemory {
        let textures = self.texture_bytes(scene);
        let meshes = self.mesh_bytes(scene);
        let mut seen = self.gpu_memory_seen.borrow_mut();
        if seen
            .at
            .is_none_or(|t| t.elapsed() >= std::time::Duration::from_secs(1))
        {
            seen.at = Some(std::time::Instant::now());
            let info = self.adapter.as_ref().and_then(|a| a.memory_info());
            seen.budget = info.and_then(|m| m.budget_bytes).filter(|b| *b > 0);
            let used = info.and_then(|m| m.usage_bytes).filter(|u| *u > 0);
            seen.take(used, textures + meshes, || self.target_bytes());
        }
        seen.memory(textures, meshes)
    }

    /// The render targets' and the shadow maps' bytes, from their sizes.
    fn target_bytes(&self) -> u64 {
        fn view(v: &wgpu::TextureView) -> u64 {
            let t = v.texture();
            let s = t.size();
            texture_bytes(t.format(), s.width, s.height, t.mip_level_count())
                * t.sample_count() as u64
                * s.depth_or_array_layers as u64
        }
        let some = |v: &Option<wgpu::TextureView>| v.as_ref().map_or(0, view);
        let t = &self.targets;
        let mut bytes = view(&self.shadows.shadow_view) + view(&self.shadows.shadow_view_far);
        bytes += t.depth.as_ref().map_or(0, |d| view(&d.1));
        bytes += self.pane_depth.as_ref().map_or(0, |d| view(&d.1));
        bytes += t
            .msaa_targets
            .values()
            .map(|(c, d)| some(c) + view(d))
            .sum::<u64>();
        if let Some(ao) = &t.ao {
            bytes +=
                view(&ao.depth_view) + view(&ao.ao_view) + view(&ao.blur_view) + view(&ao.fog_view);
        }
        for h in t.hdr_targets.values() {
            bytes += some(&h.msaa_view)
                + view(&h.view)
                + some(&h.mask_msaa)
                + view(&h.mask)
                + view(&h.ldr);
            bytes += h
                .gbuf
                .iter()
                .flatten()
                .map(|(m, r)| some(m) + view(r))
                .sum::<u64>();
            bytes += h.down.iter().chain(&h.up).map(view).sum::<u64>();
        }
        bytes += t.scale_targets.values().map(|(v, _)| view(v)).sum::<u64>();
        bytes += t
            .triple_targets
            .iter()
            .flat_map(|(_, v)| v.iter())
            .map(|(v, _)| view(v))
            .sum::<u64>();
        bytes + some(&t.glass_picture)
    }
}

impl Renderer {
    pub fn allocator_summary(&self) -> Option<String> {
        let report = self.device.generate_allocator_report()?;
        let mut by_name = std::collections::HashMap::<&str, (u64, usize)>::new();
        for a in &report.allocations {
            let e = by_name
                .entry(if a.name.is_empty() {
                    "unnamed"
                } else {
                    a.name.as_str()
                })
                .or_default();
            e.0 += a.size;
            e.1 += 1;
        }
        let mut names: Vec<_> = by_name.into_iter().collect();
        names.sort_by(|a, b| b.1.0.cmp(&a.1.0));
        let top: Vec<String> = names
            .iter()
            .take(12)
            .map(|(n, (bytes, count))| format!("{n}: {} MB in {count}", bytes >> 20))
            .collect();
        Some(format!(
            "{} MB in {} allocations, {} MB reserved in {} blocks; {}",
            report.total_allocated_bytes >> 20,
            report.allocations.len(),
            report.total_reserved_bytes >> 20,
            report.blocks.len(),
            top.join(", ")
        ))
    }
}

#[cfg(all(test, not(target_os = "android")))]
mod tests {
    use super::{
        AoMode, AoQuality, Ceiling, GpuMemory, Picture, Seen, allowance_with_ram,
        anisotropy_with_temporal, ceiling_for as ceiling_on, chip_name, dxgi_names_card,
        lighter_picture_on, one_card, parse_adreno_model, picture as picture_on, rt_gate,
        shared_cap_mb, shared_chip_by_name,
    };

    /// A desktop chip's picture (the phones pass their flags explicitly below).
    fn picture(
        backend: Backend,
        device_type: DeviceType,
        name: &str,
        vram: Option<u64>,
    ) -> Picture {
        picture_on(backend, device_type, name, vram, false, false)
    }

    fn ceiling_for(
        backend: Backend,
        device_type: DeviceType,
        name: &str,
        vram: Option<u64>,
        amd_gl: bool,
    ) -> Ceiling {
        ceiling_on(
            backend,
            device_type,
            name,
            vram,
            amd_gl,
            false,
            false,
            false,
        )
    }
    use wgpu::{Backend, DeviceType};

    /// The game's bound on the card: the setting and nine tenths of the driver's budget,
    /// the smaller; nothing known, none.
    #[test]
    fn video_memory_cap_takes_the_smaller_of_setting_and_budget() {
        let m = |budget| GpuMemory {
            budget,
            ..Default::default()
        };
        assert_eq!(m(None).cap(0), 0);
        assert_eq!(m(None).cap(4_000), 4_000);
        assert_eq!(m(Some(10_000)).cap(0), 9_000);
        assert_eq!(m(Some(10_000)).cap(4_000), 4_000);
        assert_eq!(m(Some(4_000)).cap(8_000), 3_600);
    }

    /// A texture made smaller on DirectX 12 or Vulkan leaves a hole in the allocator's
    /// block, which the driver counts until the block is empty: the hole counts against the
    /// card, as the rest. Taken out of the count, the holes grew to 5.7 GB of a 12 GB card
    /// set to 6 GB while the game's own total read 5.9 GB, and the card paged (#2295).
    #[test]
    fn a_hole_in_an_allocator_block_counts_against_the_card() {
        let mut seen = Seen::default();
        // the driver at 6000 for 4200 of textures and 400 of meshes: 1400 of rest
        seen.take(Some(6_000), 4_600, || unreachable!());
        let m = seen.memory(4_200, 400);
        assert_eq!((m.other, m.total(), m.measured), (1_400, 6_000, true));
        // 800 of textures freed into a block that stays, the driver still at 6000: the hole
        // is in the rest once the count has stood for three seconds
        for _ in 0..3 {
            seen.take(Some(6_000), 3_800, || unreachable!());
        }
        let m = seen.memory(3_400, 400);
        assert_eq!((m.other, m.total()), (2_200, 6_000));
        // the block given back: the driver's count falls, and the rest with it at once
        seen.take(Some(5_200), 3_800, || unreachable!());
        assert_eq!(seen.memory(3_400, 400).total(), 5_200);
        // no driver count (OpenGL): the targets worked out
        seen.take(None, 3_800, || 900);
        let m = seen.memory(3_400, 400);
        assert_eq!((m.other, m.total(), m.measured), (900, 4_700, false));
    }

    /// Two budget passes in a row against a driver count that does not move: the first
    /// shrinks the textures by what the card is over, the second must not shrink the same
    /// excess again. The count is read once a second and does not fall right after a shrink
    /// (on DirectX 12 and Vulkan not at all while the bytes are a hole in a block), so a
    /// bound on the count as read had the passes after streaming, a tenth of a second apart,
    /// take the same excess out again and again: every far texture at 64 px within seconds,
    /// and no room for any to come back.
    #[test]
    fn a_second_pass_against_the_same_driver_count_does_not_shrink_the_same_excess_again() {
        let cap = 6_000;
        let over = |m: &GpuMemory| m.total().saturating_sub(cap);
        let room = |m: &GpuMemory| (cap - cap / 10).saturating_sub(m.total());
        let mut seen = Seen::default();
        // the first pass: the driver at 6500 for 4200 of textures and 400 of meshes
        seen.take(Some(6_500), 4_600, || unreachable!());
        let m = seen.memory(4_200, 400);
        assert_eq!((m.total(), over(&m), room(&m)), (6_500, 500, 0));
        // it shrinks the textures by 500; the next pass, a tenth of a second on, counts them
        // as they are now against the count as read
        let m = seen.memory(3_700, 400);
        assert_eq!(m.total(), 6_000);
        assert_eq!(over(&m), 0, "the same excess is not shrunk again");
        assert_eq!(room(&m), 0, "and nothing comes back into a full card");
        // a second on, the driver still at 6500 (the bytes a hole in a block): the rest stays
        // the least of the last three counts
        seen.take(Some(6_500), 4_100, || unreachable!());
        assert_eq!(over(&seen.memory(3_700, 400)), 0);
        // the hole given back: the count falls, and room opens under nine tenths of the cap
        seen.take(Some(5_000), 4_100, || unreachable!());
        let m = seen.memory(3_700, 400);
        assert_eq!((m.total(), over(&m), room(&m)), (5_000, 0, 400));
    }

    /// OpenGL and ANGLE report a discrete card as "other": its memory, once DXGI tells
    /// it, decides, as on Vulkan; unknown memory on OpenGL stays the weak profile.
    #[test]
    fn opengl_card_with_known_memory_is_not_taken_for_a_weak_chip() {
        assert_eq!(
            picture(Backend::Gl, DeviceType::Other, "", None),
            Picture::Weak
        );
        assert_eq!(
            picture(Backend::Gl, DeviceType::Other, "", Some(4076)),
            Picture::Modest
        );
        assert_eq!(
            picture(Backend::Vulkan, DeviceType::DiscreteGpu, "", Some(4076)),
            Picture::Modest
        );
        assert_eq!(
            picture(Backend::Gl, DeviceType::Other, "", Some(16304)),
            Picture::AsAsked
        );
        assert_eq!(
            picture(Backend::Gl, DeviceType::Other, "", Some(2048)),
            Picture::Weak
        );
        assert_eq!(
            picture(Backend::Dx12, DeviceType::IntegratedGpu, "", Some(8192)),
            Picture::Weak
        );
    }

    #[test]
    fn a_shared_chip_takes_a_tenth_of_the_machines_memory_at_most() {
        // #2720: UHD 730, 16.8 GB, a DX12 budget of ~7.4 GB
        assert_eq!(shared_cap_mb(Some(16_849)), Some(1_684));
        assert_eq!(shared_cap_mb(Some(8_000)), Some(1_000));
        assert_eq!(shared_cap_mb(Some(65_536)), Some(6_553));
        assert_eq!(shared_cap_mb(None), None);
        // a machine of less than 8 GB: an eighth (a 4 GB laptop: 500 MB, not 1000)
        assert_eq!(shared_cap_mb(Some(4_000)), Some(500));
        assert_eq!(shared_cap_mb(Some(6_000)), Some(750));
        assert_eq!(shared_cap_mb(Some(7_900)), Some(987));
        assert_eq!(shared_cap_mb(Some(1_500)), Some(256));
        let igpu = wgpu::AdapterInfo {
            name: String::new(),
            vendor: 0,
            device: 0,
            device_type: wgpu::DeviceType::IntegratedGpu,
            device_pci_bus_id: String::new(),
            driver: String::new(),
            driver_info: String::new(),
            backend: wgpu::Backend::Dx12,
            subgroup_min_size: 0,
            subgroup_max_size: 0,
            transient_saves_memory: false,
        };
        assert_eq!(allowance_with_ram(&igpu, None, None, Some(16_849)), 1_000);
        let mem = wgpu::AdapterMemoryInfo {
            budget_bytes: Some(7_400 << 20),
            ..Default::default()
        };
        assert_eq!(allowance_with_ram(&igpu, None, Some(&mem), None), 2_220);
        assert_eq!(
            allowance_with_ram(&igpu, None, Some(&mem), Some(16_849)),
            1_684
        );
    }

    /// The street-scale light is off on a small or shared chip unless the player asked for it.
    #[test]
    fn the_street_light_is_off_on_a_weak_chip_unless_asked_for() {
        let chip = |device_type, backend| wgpu::AdapterInfo {
            name: String::new(),
            vendor: 0,
            device: 0,
            device_type,
            device_pci_bus_id: String::new(),
            driver: String::new(),
            driver_info: String::new(),
            backend,
            subgroup_min_size: 0,
            subgroup_max_size: 0,
            transient_saves_memory: false,
        };
        let asked = |v| super::RenderOptions {
            street_light: v,
            ..super::RenderOptions::default()
        };
        let after = |info: &wgpu::AdapterInfo, vram, v| {
            super::lighter_picture(info, vram, asked(v)).street_light
        };
        let weak = chip(DeviceType::IntegratedGpu, Backend::Dx12);
        assert_eq!(after(&weak, Some(8192), None), Some(false));
        assert_eq!(after(&weak, Some(8192), Some(true)), Some(true));
        assert!(!super::lighter_picture(&weak, Some(8192), asked(None)).puddle_reflections);
        // no ray tracing on a shared chip; a card of its own keeps what was asked
        let rt = super::RenderOptions {
            ray_tracing: true,
            rt_gi: true,
            ..super::RenderOptions::default()
        };
        let o = super::lighter_picture(&weak, Some(8192), rt);
        assert!(!o.ray_tracing && !o.rt_gi);
        let big = chip(DeviceType::DiscreteGpu, Backend::Vulkan);
        let o = super::lighter_picture(&big, Some(16304), rt);
        assert!(o.ray_tracing && o.rt_gi);
        let modest = chip(DeviceType::DiscreteGpu, Backend::Vulkan);
        assert_eq!(after(&modest, Some(4076), None), Some(false));
        // a big card and an Apple chip keep the automatic setting, which turns it on
        assert_eq!(
            after(
                &chip(DeviceType::DiscreteGpu, Backend::Vulkan),
                Some(16304),
                None
            ),
            None
        );
        assert_eq!(
            after(&chip(DeviceType::IntegratedGpu, Backend::Metal), None, None),
            None
        );
        assert_eq!(
            after(
                &chip(DeviceType::DiscreteGpu, Backend::Vulkan),
                Some(16304),
                Some(false)
            ),
            Some(false)
        );
    }

    #[test]
    fn the_ceiling_of_a_chip_is_what_its_lighter_picture_allows() {
        let c = |b, d, v, amd| ceiling_for(b, d, "", v, amd);
        let all = 1 | 2 | 4 | 8;
        assert_eq!(
            c(Backend::Vulkan, DeviceType::DiscreteGpu, Some(20421), false),
            Ceiling {
                msaa: 8,
                ssao: true,
                ao_max: AoQuality::Full,
                ao_auto: AoQuality::Full,
                shadow_size: 8192,
                sample_counts: all,
                puddle_reflections: true,
                anisotropy: 16,
                ray_tracing: true,
                rt_reduced: false,
                smaa: true
            }
        );
        assert_eq!(
            c(Backend::Vulkan, DeviceType::DiscreteGpu, Some(4076), false),
            Ceiling {
                msaa: 2,
                ssao: true,
                ao_max: AoQuality::Full,
                ao_auto: AoQuality::Cheap,
                shadow_size: 2048,
                sample_counts: all,
                puddle_reflections: true,
                anisotropy: 16,
                ray_tracing: true,
                rt_reduced: true,
                smaa: true
            }
        );
        assert_eq!(
            c(Backend::Dx12, DeviceType::IntegratedGpu, Some(8192), false),
            Ceiling {
                msaa: 1,
                ssao: true,
                ao_max: AoQuality::Cheap,
                ao_auto: AoQuality::Off,
                shadow_size: 1024,
                sample_counts: all,
                puddle_reflections: false,
                anisotropy: 4,
                ray_tracing: false,
                rt_reduced: false,
                smaa: false
            }
        );
        assert_eq!(
            c(Backend::Gl, DeviceType::Other, Some(16304), true),
            Ceiling {
                msaa: 1,
                ssao: false,
                ao_max: AoQuality::Off,
                ao_auto: AoQuality::Off,
                shadow_size: 8192,
                sample_counts: all,
                puddle_reflections: true,
                anisotropy: 16,
                ray_tracing: true,
                rt_reduced: false,
                smaa: true
            }
        );
    }

    #[test]
    fn a_rebuild_takes_a_sample_count_the_device_has() {
        let apple = Ceiling {
            msaa: 8,
            ssao: true,
            ao_max: AoQuality::Cheap,
            ao_auto: AoQuality::Cheap,
            shadow_size: 8192,
            sample_counts: 1 | 4,
            puddle_reflections: true,
            anisotropy: 16,
            ray_tracing: true,
            rt_reduced: true,
            smaa: true,
        };
        assert_eq!(
            apple.msaa_for(2),
            4,
            "2x was not asked for when the device was opened"
        );
        assert_eq!(apple.msaa_for(1), 1);
        assert_eq!(apple.msaa_for(8), 4);
        let modest = Ceiling {
            msaa: 2,
            ssao: true,
            ao_max: AoQuality::Full,
            ao_auto: AoQuality::Cheap,
            shadow_size: 2048,
            sample_counts: 1 | 2 | 4 | 8,
            puddle_reflections: true,
            anisotropy: 16,
            ray_tracing: true,
            rt_reduced: true,
            smaa: true,
        };
        assert_eq!(modest.msaa_for(4), 2);
        assert_eq!(modest.msaa_for(2), 2);
    }

    const ANGLE_7900: &str = "ANGLE (AMD, AMD Radeon RX 7900 XT (0x0000744C) Direct3D11 vs_5_0 ps_5_0, D3D11-32.0.31041.1004)";

    #[test]
    fn graphics_cards_and_shared_chips_are_told_apart_by_name() {
        for card in [
            "AMD Radeon RX 7900 XT",
            ANGLE_7900,
            "AMD Radeon RX 580 Series",
            "AMD Radeon Pro W6800",
            "AMD Radeon RX 7600M XT",
            "AMD Radeon HD 7970M",
            "AMD Radeon RX 7600 (radeonsi, navi33, LLVM 17.0.6, DRM 3.57, 6.8.0)",
            "NVIDIA GeForce RTX 3060/PCIe/SSE2",
            "GeForce GT 530/PCIe/SSE2",
            "ANGLE (NVIDIA, NVIDIA GeForce RTX 4070 (0x00002786) Direct3D11 vs_5_0 ps_5_0, D3D11-32.0.15.6094)",
            "Quadro P1000/PCIe/SSE2",
            "Intel(R) Arc(TM) A770 Graphics",
            "Mesa Intel(R) Arc(TM) B580 Graphics (BMG G21)",
            "AMD Radeon RX 6800S",
            "AMD Radeon RX 7600S",
        ] {
            assert_eq!(shared_chip_by_name(card), Some(false), "{card}");
        }
        for chip in [
            "AMD Radeon(TM) Graphics",
            "ANGLE (AMD, AMD Radeon(TM) Graphics (0x0000164E) Direct3D11 vs_5_0 ps_5_0, D3D11-32.0.21045.5002)",
            "AMD Radeon 780M Graphics",
            "AMD Radeon RX Vega 11 Graphics",
            "AMD Radeon Graphics (radeonsi, renoir, LLVM 15.0.7, DRM 3.49, 6.2.0)",
            "AMD Radeon 890M",
            "AMD Radeon HD 8650G",
            "AMD Radeon 8060S",
            "Intel(R) UHD Graphics 630",
            "Intel(R) Iris(R) Xe Graphics",
            "Intel(R) Arc(TM) Graphics",
            "Intel(R) Arc(TM) 140V GPU (16GB)",
            "ANGLE (Intel, Intel(R) UHD Graphics 620 (0x00005917) Direct3D11 vs_5_0 ps_5_0, D3D11-31.0.101.2111)",
            "Mesa Intel(R) UHD Graphics 620 (KBL GT2)",
            "ANGLE (Microsoft, Microsoft Basic Render Driver (0x0000008C) Direct3D11 vs_5_0 ps_5_0, D3D11)",
            "llvmpipe (LLVM 15.0.7, 256 bits)",
            "ANGLE (Google, Vulkan 1.3.0 (SwiftShader Device (Subzero) (0x0000C0DE)), SwiftShader driver)",
            "Mali-G78",
            "Adreno (TM) 650",
        ] {
            assert_eq!(shared_chip_by_name(chip), Some(true), "{chip}");
        }
        assert_eq!(shared_chip_by_name(""), None);
        assert_eq!(chip_name(ANGLE_7900), "AMD Radeon RX 7900 XT");
    }

    #[test]
    fn opengl_picture_follows_the_name_where_the_memory_is_not_told() {
        assert_eq!(
            picture(Backend::Gl, DeviceType::Other, ANGLE_7900, Some(20421)),
            Picture::AsAsked
        );
        assert_eq!(
            picture(
                Backend::Gl,
                DeviceType::Other,
                "AMD Radeon RX 7900 XT",
                Some(20421)
            ),
            Picture::AsAsked
        );
        assert_eq!(
            picture(
                Backend::Gl,
                DeviceType::Other,
                "AMD Radeon RX 7900 XT",
                None
            ),
            Picture::Weak
        );
        assert_eq!(
            picture(
                Backend::Gl,
                DeviceType::Other,
                "AMD Radeon(TM) Graphics",
                Some(8192)
            ),
            Picture::Weak
        );
        assert_eq!(
            picture(
                Backend::Gl,
                DeviceType::Other,
                "AMD Radeon(TM) Graphics",
                None
            ),
            Picture::Weak
        );
        assert_eq!(
            picture(
                Backend::Gl,
                DeviceType::Other,
                "Intel(R) UHD Graphics 630",
                None
            ),
            Picture::Weak
        );
        assert_eq!(
            picture(
                Backend::Gl,
                DeviceType::Other,
                "Microsoft Basic Render Driver",
                None
            ),
            Picture::Weak
        );
        assert_eq!(
            picture(
                Backend::Gl,
                DeviceType::Cpu,
                "llvmpipe (LLVM 15.0.7, 256 bits)",
                None
            ),
            Picture::Weak
        );
        assert_eq!(
            picture(
                Backend::Gl,
                DeviceType::Other,
                "GeForce GT 530/PCIe/SSE2",
                Some(1024)
            ),
            Picture::Weak
        );
        assert_eq!(
            picture(
                Backend::Vulkan,
                DeviceType::DiscreteGpu,
                "AMD Radeon(TM) Graphics",
                Some(8192)
            ),
            Picture::AsAsked
        );
    }

    #[test]
    fn dxgi_lends_its_memory_to_the_one_card_the_name_tells() {
        assert!(dxgi_names_card(
            "AMD Radeon RX 7900 XT",
            0,
            "AMD Radeon RX 7900 XT",
            0x1002,
            0x744c
        ));
        assert!(dxgi_names_card(
            ANGLE_7900,
            0x1002,
            "AMD Radeon RX 7900 XT",
            0x1002,
            0x744c
        ));
        assert!(!dxgi_names_card(
            ANGLE_7900,
            0x1002,
            "AMD Radeon RX 7900 XT",
            0x1002,
            0x744d
        ));
        assert!(!dxgi_names_card(
            ANGLE_7900,
            0x10de,
            "AMD Radeon RX 7900 XT",
            0x1002,
            0x744c
        ));
        assert!(dxgi_names_card(
            "GeForce GT 530/PCIe/SSE2",
            0,
            "NVIDIA GeForce GT 530",
            0x10de,
            0x0de4
        ));
        assert!(!dxgi_names_card(
            "AMD Radeon RX 7900 XT",
            0,
            "AMD Radeon RX 7900 XTX",
            0x1002,
            0x744c
        ));
        assert!(!dxgi_names_card(
            "AMD Radeon RX 7900 XT",
            0,
            "AMD Radeon(TM) Graphics",
            0x1002,
            0x164e
        ));
        assert!(!dxgi_names_card(
            "",
            0,
            "AMD Radeon RX 7900 XT",
            0x1002,
            0x744c
        ));
        assert_eq!(
            one_card(&[(0x1002, 0x744c, 20421), (0x1002, 0x744c, 20421)]),
            Some(20421)
        );
        assert_eq!(
            one_card(&[(0x10de, 0x2786, 12282), (0x10de, 0x2504, 12288)]),
            None
        );
        assert_eq!(one_card(&[]), None);
    }
    /// A flagship Snapdragon no longer draws as the weakest Adreno there is, and no
    /// other phone chip is unlocked by its name.
    #[test]
    fn a_flagship_snapdragon_is_its_own_tier() {
        for (name, model) in [
            ("Adreno (TM) 650", Some(650)),
            ("Adreno 720", Some(720)),
            ("Adreno (TM) 730", Some(730)),
            ("Adreno (TM) 740", Some(740)),
            ("Adreno (TM) 830", Some(830)),
            ("Mali-G78", None),
            ("", None),
            ("Adreno", None),
        ] {
            assert_eq!(parse_adreno_model(name), model, "{name}");
        }
        let on_android = |name| {
            picture_on(
                Backend::Vulkan,
                DeviceType::IntegratedGpu,
                name,
                None,
                true,
                false,
            )
        };
        assert_eq!(on_android("Adreno (TM) 650"), Picture::Weak);
        assert_eq!(on_android("Adreno 720"), Picture::Weak);
        assert_eq!(on_android("Adreno (TM) 730"), Picture::FlagshipAndroid);
        assert_eq!(on_android("Adreno (TM) 740"), Picture::FlagshipAndroid);
        assert_eq!(on_android("Adreno (TM) 830"), Picture::FlagshipAndroid);
        // a flagship Mali is its own tier too (this asserted Weak before the
        // Mali classification existed - the change is the delivery)
        assert_eq!(on_android("Mali-G715"), Picture::FlagshipAndroid);
        assert_eq!(on_android("Immortalis-G925"), Picture::FlagshipAndroid);
        assert_eq!(on_android("Mali-G78"), Picture::MidAndroid);
        assert_eq!(on_android("Mali-G52"), Picture::Weak);
        assert_eq!(on_android("Mali"), Picture::Weak);
        assert_eq!(on_android(""), Picture::Weak);
        // on OpenGL a flagship stays weak: the SSAO pipelines are not built there
        for name in ["Adreno (TM) 830", "Mali-G715", "Mali-G78"] {
            assert_eq!(
                picture_on(Backend::Gl, DeviceType::Other, name, None, true, false),
                Picture::Weak,
                "{name} on OpenGL"
            );
        }
        // the ceiling: what the preset asked for, capped, and never ray tracing
        let c = ceiling_on(
            Backend::Vulkan,
            DeviceType::IntegratedGpu,
            "Adreno (TM) 830",
            None,
            false,
            true,
            false,
        );
        assert_eq!(c.msaa, 2);
        assert_eq!(c.shadow_size, 2048);
        assert_eq!(c.anisotropy, 8);
        assert!(c.puddle_reflections);
        assert!(!c.ray_tracing);
        assert_eq!(c.ao_auto, AoQuality::Cheap);
        assert_eq!(c.ao_max, AoQuality::Cheap);
        // a non-flagship Android chip: no AO however it is asked for, no ray tracing
        let c = ceiling_on(
            Backend::Vulkan,
            DeviceType::IntegratedGpu,
            "Adreno (TM) 650",
            None,
            false,
            true,
            false,
        );
        assert_eq!(c.ao_max, AoQuality::Off);
        assert_eq!(c.ao_for(AoMode::On), AoQuality::Off);
        assert!(!c.ray_tracing && !c.puddle_reflections);
        assert_eq!(c.anisotropy, 4, "a weak chip's anisotropy is capped");
        assert!(!c.smaa, "no SMAA on a weak chip: FXAA stands in");
        // a flagship Mali: the flagship Snapdragon's ceiling
        let c = ceiling_on(
            Backend::Vulkan,
            DeviceType::IntegratedGpu,
            "Mali-G715",
            None,
            false,
            true,
            false,
        );
        assert_eq!(c.msaa, 2);
        assert_eq!(c.shadow_size, 2048);
        assert_eq!(c.anisotropy, 8);
        assert!(c.puddle_reflections && c.smaa);
        assert!(!c.ray_tracing);
        assert_eq!(c.ao_auto, AoQuality::Cheap);
        // a middle Mali: the conservative step up
        let c = ceiling_on(
            Backend::Vulkan,
            DeviceType::IntegratedGpu,
            "Mali-G78",
            None,
            false,
            true,
            false,
        );
        assert_eq!(c.msaa, 1);
        assert_eq!(c.shadow_size, 2048);
        assert_eq!(c.anisotropy, 4);
        assert!(c.puddle_reflections && c.smaa);
        assert!(!c.ray_tracing);
        assert_eq!(c.ao_auto, AoQuality::Off, "cheap only when asked for");
        assert_eq!(c.ao_for(AoMode::On), AoQuality::Cheap);
    }

    /// The flagship's lighter picture: the preset's own choices stand (puddle
    /// reflections on), the caps bite, ray tracing and the street light's `auto` do not.
    #[test]
    fn a_flagships_picture_is_capped_not_weakened() {
        let info = wgpu::AdapterInfo {
            name: "Adreno (TM) 740".into(),
            vendor: 0,
            device: 0,
            device_type: DeviceType::IntegratedGpu,
            device_pci_bus_id: String::new(),
            driver: String::new(),
            driver_info: String::new(),
            backend: Backend::Vulkan,
            subgroup_min_size: 0,
            subgroup_max_size: 0,
            transient_saves_memory: false,
        };
        let asked = super::RenderOptions {
            msaa: 4,
            anisotropy: 16,
            shadow_size: 4096,
            ray_tracing: true,
            rt_gi: true,
            street_light: None,
            puddle_reflections: true,
            ..super::RenderOptions::default()
        };
        let o = lighter_picture_on(&info, None, asked, true, false);
        assert_eq!(o.msaa, 2);
        assert_eq!(o.anisotropy, 8);
        assert_eq!(o.shadow_size, 2048);
        assert!(o.puddle_reflections, "as the preset asked");
        assert!(!o.ray_tracing && !o.rt_gi, "never on Android");
        assert_eq!(o.street_light, Some(false), "auto stays off on a phone");
        assert_eq!(o.ssao_quality, AoQuality::Cheap);
        assert!(o.ssao);
        // asked for explicitly, the street light is the player's to spend
        let o = lighter_picture_on(
            &info,
            None,
            super::RenderOptions {
                street_light: Some(true),
                ..asked
            },
            true,
            false,
        );
        assert_eq!(o.street_light, Some(true));
    }

    /// `ssao=auto|on|off` against every tier: auto is full only on a card of its own,
    /// cheap on a modest card, a flagship and an iPhone, off on a weak chip; `on` is
    /// respected where safe and stays off on OpenGL and a non-flagship Android chip.
    #[test]
    fn the_ambient_occlusion_resolves_by_tier() {
        let ceiling = |backend, device_type, name, vram, android, ios| {
            ceiling_on(backend, device_type, name, vram, false, android, ios)
        };
        let big = ceiling(
            Backend::Vulkan,
            DeviceType::DiscreteGpu,
            "",
            Some(16304),
            false,
            false,
        );
        let modest = ceiling(
            Backend::Vulkan,
            DeviceType::DiscreteGpu,
            "",
            Some(4076),
            false,
            false,
        );
        let weak = ceiling(
            Backend::Dx12,
            DeviceType::IntegratedGpu,
            "",
            Some(8192),
            false,
            false,
        );
        let gl = ceiling(
            Backend::Gl,
            DeviceType::Other,
            "AMD Radeon RX 7900 XT",
            Some(20421),
            false,
            false,
        );
        let flagship = ceiling(
            Backend::Vulkan,
            DeviceType::IntegratedGpu,
            "Adreno (TM) 830",
            None,
            true,
            false,
        );
        let android_weak = ceiling(
            Backend::Vulkan,
            DeviceType::IntegratedGpu,
            "Mali-G52",
            None,
            true,
            false,
        );
        let android_mid = ceiling(
            Backend::Vulkan,
            DeviceType::IntegratedGpu,
            "Mali-G78",
            None,
            true,
            false,
        );
        let iphone = ceiling(
            Backend::Metal,
            DeviceType::IntegratedGpu,
            "Apple A17 Pro",
            None,
            false,
            true,
        );
        use AoMode::{Auto, Off, On};
        use AoQuality::{Cheap, Full};
        for (c, auto, on) in [
            (big, Full, Full),
            (modest, Cheap, Full),
            (weak, AoQuality::Off, Cheap),
            (gl, AoQuality::Off, AoQuality::Off),
            (flagship, Cheap, Cheap),
            (android_weak, AoQuality::Off, AoQuality::Off),
            (android_mid, AoQuality::Off, Cheap),
            (iphone, Cheap, Cheap),
        ] {
            assert_eq!(c.ao_for(Auto), auto, "{c:?}");
            assert_eq!(c.ao_for(On), on, "{c:?}");
            assert_eq!(c.ao_for(Off), AoQuality::Off, "{c:?}");
        }
        // the cheap one's shape, and the governor's ladder
        assert_eq!((Cheap.divisor(), Cheap.samples()), (4, 8));
        assert_eq!((Full.divisor(), Full.samples()), (2, 12));
        assert_eq!(Full.lighter(), Cheap);
        assert_eq!(Cheap.lighter(), AoQuality::Off);
        // the setting's words, the old boolean's included
        assert_eq!(AoMode::parse("auto"), Auto);
        assert_eq!(AoMode::parse("1"), On);
        assert_eq!(AoMode::parse("0"), Off);
        assert_eq!(AoMode::parse("broken"), Auto);
    }

    /// Ray tracing's gate: a modest card or a picture over 3.7 megapixels traces the
    /// reflections at a third and the scene to 280 m; a card of its own at 1440p is
    /// exactly as it was.
    #[test]
    fn ray_tracing_is_reduced_on_a_modest_card_or_a_big_picture() {
        let full = rt_gate(false, 2560 * 1440, false);
        assert_eq!((full.refl_div, full.range), (2, 420.0));
        assert_eq!(rt_gate(false, 1920 * 1080, false), full);
        let reduced = rt_gate(true, 1920 * 1080, false);
        assert_eq!((reduced.refl_div, reduced.range), (3, 280.0));
        assert_eq!(rt_gate(false, 3840 * 2160, false), reduced, "4K");
        assert_eq!(
            rt_gate(false, 3440 * 1440, false),
            reduced,
            "ultrawide 1440p is 4.95 Mpx"
        );
        // the full-reflections switch still wins the divisor, not the range
        let asked = rt_gate(true, 3840 * 2160, true);
        assert_eq!((asked.refl_div, asked.range), (1, 280.0));
    }

    /// Desktop chips by model (pc_gpu): a strong APU/Arc integrated earns the
    /// modest step without ray tracing, a weak iGPU stays weak exactly as
    /// before, and no discrete card's ceiling is lowered by its generation -
    /// a player who already had good graphics keeps them.
    /// The player's explicit choice is never lightened by detection: a high
    /// preset saved in settings.cfg on a weak chip draws exactly as saved
    /// (MSAA, shadows, anisotropy, SMAA's ceiling, AO, ray tracing, puddle
    /// reflections), and the same settings without the explicit mark are
    /// lightened as before.
    #[test]
    fn an_explicit_high_preset_on_a_weak_chip_stands() {
        use crate::RenderOptions;
        let info = wgpu::AdapterInfo {
            name: "Intel(R) UHD Graphics 620".into(),
            vendor: 0x8086,
            device: 0x5917,
            device_type: DeviceType::IntegratedGpu,
            driver: String::new(),
            driver_info: String::new(),
            backend: Backend::Vulkan,
            device_pci_bus_id: String::new(),
            subgroup_min_size: 0,
            subgroup_max_size: 0,
            transient_saves_memory: false,
        };
        let asked = RenderOptions {
            msaa: 4,
            anisotropy: 16,
            shadow_size: 4096,
            ssao_mode: AoMode::Auto,
            ray_tracing: true,
            puddle_reflections: true,
            explicit_graphics: true,
            ..RenderOptions::default()
        };
        let o = lighter_picture_on(&info, None, asked, false, false);
        // (everything the player asked for stands, but ray tracing: on the processor's
        // graphics it lost the device - a crash protection, not a ceiling)
        assert_eq!(
            (
                o.msaa,
                o.anisotropy,
                o.shadow_size,
                o.ray_tracing,
                o.puddle_reflections
            ),
            (4, 16, 4096, false, true)
        );
        assert_eq!(o.ssao_quality, AoQuality::Full);
        let c = ceiling_on(
            Backend::Vulkan,
            DeviceType::IntegratedGpu,
            &info.name,
            None,
            false,
            false,
            false,
            true,
        );
        assert!(c.smaa && !c.ray_tracing && c.msaa == 8 && c.anisotropy == 16);
        // a card of its own keeps the explicit ray tracing
        let c = ceiling_on(
            Backend::Vulkan,
            DeviceType::DiscreteGpu,
            "",
            Some(2048),
            false,
            false,
            false,
            true,
        );
        assert!(c.ray_tracing && c.msaa == 8);
        // without the mark the same ask is lightened exactly as before
        let o = lighter_picture_on(
            &info,
            None,
            RenderOptions {
                explicit_graphics: false,
                ..asked
            },
            false,
            false,
        );
        assert_eq!(
            (o.msaa, o.shadow_size, o.ray_tracing, o.puddle_reflections),
            (1, 1024, false, false)
        );
    }

    /// The player's explicit MSAA is kept, but only at a sample count the device takes:
    /// 8x asked on targets that take 1, 2 and 4 is 4x, never a count wgpu rejects.
    #[test]
    fn an_explicit_msaa_keeps_to_what_the_device_takes() {
        let mut c = ceiling_on(
            Backend::Vulkan,
            DeviceType::DiscreteGpu,
            "",
            Some(8192),
            false,
            false,
            false,
            true,
        );
        c.sample_counts = 1 | 2 | 4;
        assert_eq!(c.supported_msaa(8), 4);
        assert_eq!(c.supported_msaa(4), 4);
        assert_eq!(c.supported_msaa(2), 2);
        assert_eq!(c.supported_msaa(0), 1);
        c.sample_counts = 1;
        assert_eq!(c.supported_msaa(8), 1);
    }

    #[test]
    fn desktop_chips_are_tiered_by_model() {
        use Backend::{Dx12, Gl, Vulkan};
        use DeviceType::{DiscreteGpu, IntegratedGpu, Other};
        for name in [
            "AMD Radeon 780M Graphics",
            "Intel(R) Arc(TM) 140V GPU (16GB)",
        ] {
            assert_eq!(
                picture(Dx12, IntegratedGpu, name, None),
                Picture::IntegratedStrong,
                "{name}"
            );
            let c = ceiling_for(Dx12, IntegratedGpu, name, None, false);
            assert_eq!(
                (
                    c.msaa,
                    c.shadow_size,
                    c.anisotropy,
                    c.ray_tracing,
                    c.puddle_reflections,
                    c.smaa,
                    c.ao_auto
                ),
                (2, 2048, 16, false, true, true, AoQuality::Cheap),
                "{name}"
            );
        }
        // on OpenGL its old driver keeps it weak (Claude's patch)
        assert_eq!(
            picture(Gl, IntegratedGpu, "AMD Radeon 780M Graphics", None),
            Picture::Weak
        );
        // real driver strings, Claude's table included: a name without a
        // model stays weak, the strong models earn the step on Vulkan too
        for name in [
            "AMD Radeon(TM) 780M",
            "AMD Radeon 780M (RADV PHOENIX)",
            "AMD Radeon 680M",
            "AMD Radeon 760M Graphics",
            "AMD Radeon 880M Graphics",
            "AMD Radeon 890M Graphics",
            "AMD Radeon(TM) 8060S Graphics",
            "Intel(R) Arc(TM) Graphics",
        ] {
            assert_eq!(
                picture(Vulkan, IntegratedGpu, name, None),
                Picture::IntegratedStrong,
                "{name}"
            );
            let c = ceiling_for(Vulkan, IntegratedGpu, name, None, false);
            assert_eq!(c.ao_for(AoMode::On), AoQuality::Full, "{name}");
        }
        for name in [
            "AMD Radeon(TM) Graphics",
            "AMD Radeon Graphics (RADV RENOIR)",
            "AMD Radeon 740M Graphics",
        ] {
            assert_eq!(
                picture(Vulkan, IntegratedGpu, name, None),
                Picture::Weak,
                "{name}"
            );
        }
        // an Android chip no table knows starts neutral, not at the minimum;
        // a known weak model keeps its weak picture
        assert_eq!(
            picture_on(
                Vulkan,
                IntegratedGpu,
                "Samsung Xclipse 940",
                None,
                true,
                false
            ),
            Picture::MidAndroid
        );
        assert_eq!(
            picture_on(Vulkan, IntegratedGpu, "Mali-G52", None, true, false),
            Picture::Weak
        );
        assert_eq!(
            picture_on(Vulkan, IntegratedGpu, "Adreno (TM) 610", None, true, false),
            Picture::Weak
        );
        for name in [
            "AMD Radeon(TM) Vega 8 Graphics",
            "Intel(R) UHD Graphics 620",
            "Intel(R) Iris(R) Xe Graphics",
        ] {
            assert_eq!(
                picture(Dx12, IntegratedGpu, name, None),
                Picture::Weak,
                "{name}"
            );
        }
        // an older generation with the memory for it keeps the picture it
        // already had: generation classifies, it does not lower a ceiling
        for (name, vram) in [
            ("AMD Radeon RX 580 Series", 8192),
            ("NVIDIA GeForce GTX 1080", 8192),
            ("Intel(R) Arc(TM) A380 Graphics", 6144),
        ] {
            assert_eq!(
                picture(Vulkan, DiscreteGpu, name, Some(vram)),
                Picture::AsAsked,
                "{name}"
            );
            let c = ceiling_for(Vulkan, DiscreteGpu, name, Some(vram), false);
            assert_eq!(
                (c.msaa, c.shadow_size, c.anisotropy),
                (8, 8192, 16),
                "{name}"
            );
        }
        for (name, rt) in [
            ("AMD Radeon RX 6600", false),
            ("NVIDIA GeForce RTX 2060", false),
            ("Intel(R) Arc(TM) A770 Graphics", false),
            ("AMD Radeon RX 7900 XT", false),
            ("NVIDIA GeForce RTX 4070", false),
            ("Mesa Intel(R) Arc(TM) B580 Graphics (BMG G21)", false),
        ] {
            assert_eq!(
                picture(Vulkan, DiscreteGpu, name, Some(12288)),
                Picture::AsAsked,
                "{name}"
            );
            assert_eq!(
                ceiling_for(Vulkan, DiscreteGpu, name, Some(12288), false).rt_reduced,
                rt,
                "{name}"
            );
        }
    }

    #[test]
    fn anisotropy_is_full_only_where_a_temporal_upscaler_wants_it() {
        assert_eq!(anisotropy_with_temporal(8, 16, true), 16);
        assert_eq!(
            anisotropy_with_temporal(8, 8, true),
            8,
            "the ceiling caps it"
        );
        assert_eq!(anisotropy_with_temporal(8, 16, false), 8);
        assert_eq!(anisotropy_with_temporal(16, 8, false), 8);
    }
}
