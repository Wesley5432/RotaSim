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
        } else if crate::mali::mali_class(name) == crate::mali::MaliClass::Mid {
            Picture::MidAndroid
        } else {
            Picture::Weak
        };
    }
    if ios {
        return if gl { Picture::Weak } else { Picture::Ios };
    }
    let shared = if gl { shared_chip_by_name(name) } else { None };
    let weak = (gl && (shared == Some(true) || vram.is_none()))
        || (device_type == wgpu::DeviceType::IntegratedGpu && backend != wgpu::Backend::Metal)
        || vram.is_some_and(|v| v <= 2560);
    if weak {
        Picture::Weak
    } else if vram.is_some_and(|v| v <= 4200) {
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
/// cannot hold the full one) or `off`. The old boolean file migrates 1 to `on` and 0
/// to `off` (settings.rs), so nobody who had it on loses it (`auto` on a weak or
/// integrated chip is no SSAO at all) and nobody who had it off gets it back.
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
    /// The MSAA cap is a crash protection (AMD's OpenGL driver closes the game with
    /// MSAA), not a tier default: it cuts even a value set by hand.
    pub msaa_hard: bool,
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

    /// This ceiling raised to the values the player set by hand (`options.explicit`):
    /// a tier ceiling is a first-start default, never a downgrade of a manual choice.
    /// Hard crash protections stay: AMD OpenGL MSAA, AO where its pipelines are not
    /// built (`ao_max` off), ray tracing where it lost the device, SMAA on a weak
    /// Android chip. Everything else the player asked for stands.
    pub fn respecting(mut self, options: &RenderOptions) -> Ceiling {
        use crate::ExplicitGraphics as E;
        let e = options.explicit;
        if e.has(E::MSAA) && !self.msaa_hard {
            self.msaa = self.msaa.max(options.msaa);
        }
        if e.has(E::ANISOTROPY) {
            self.anisotropy = self.anisotropy.max(options.anisotropy);
        }
        if e.has(E::SHADOW_SIZE) {
            self.shadow_size = self.shadow_size.max(options.shadow_size);
        }
        if e.has(E::SSAO) && self.ao_max != AoQuality::Off {
            self.ao_max = AoQuality::Full;
        }
        if e.has(E::PUDDLE_REFLECTIONS) {
            self.puddle_reflections = true;
        }
        if e.has(E::RAY_TRACING) && self.ray_tracing {
            self.rt_reduced = false;
        }
        self
    }
}

/// Downgrade notices for the player (Portuguese, one per reason per session): every
/// time a ceiling/fallback actually lowers the picture, the game says so on screen
/// instead of only in the log. The app drains these into its service message.
#[derive(Default)]
struct NoticeQueue {
    seen: Vec<&'static str>,
    pending: Vec<String>,
}

impl NoticeQueue {
    /// Queue `text` under `reason`, once per session: true when it was queued.
    fn push(&mut self, reason: &'static str, text: String) -> bool {
        if self.seen.contains(&reason) {
            return false;
        }
        self.seen.push(reason);
        self.pending.push(text);
        true
    }
    fn take(&mut self) -> Vec<String> {
        std::mem::take(&mut self.pending)
    }
}

static NOTICES: std::sync::Mutex<NoticeQueue> = std::sync::Mutex::new(NoticeQueue {
    seen: Vec::new(),
    pending: Vec::new(),
});

pub fn downgrade_notice(reason: &'static str, text: String) {
    let mut queue = NOTICES.lock().unwrap_or_else(|e| e.into_inner());
    if queue.push(reason, text.clone()) {
        log::warn!("gráficos reduzidos ({reason}): {text}");
    }
}

pub fn take_downgrade_notices() -> Vec<String> {
    NOTICES.lock().unwrap_or_else(|e| e.into_inner()).take()
}

/// The downgrades `result` actually made to `asked`, as (reason, notice) pairs:
/// a notice only where the picture was really lowered - `ssao=auto` resolving
/// cheap is the chip deciding as asked, not a fallback, and FXAA the player
/// chose is not SMAA lost.
fn downgrade_notices(
    asked: &RenderOptions,
    result: &RenderOptions,
    smaa_kept: bool,
) -> Vec<(&'static str, String)> {
    let mut notices = Vec::new();
    if result.msaa < asked.msaa {
        notices.push((
            "msaa",
            format!(
                "MSAA reduzido para {}x nesta placa (ajuste em Configurações → Gráficos).",
                result.msaa
            ),
        ));
    }
    if result.anisotropy < asked.anisotropy {
        notices.push((
            "anisotropy",
            format!(
                "Filtro anisotrópico reduzido para {}x nesta placa.",
                result.anisotropy
            ),
        ));
    }
    if result.shadow_size < asked.shadow_size {
        notices.push((
            "shadow",
            format!("Sombras reduzidas para {} nesta placa.", result.shadow_size),
        ));
    }
    if asked.ssao_mode == AoMode::On && result.ssao_quality < AoQuality::Full {
        notices.push((
            "ssao",
            "Oclusão de ambiente (SSAO) reduzida nesta placa.".into(),
        ));
    }
    if asked.puddle_reflections && !result.puddle_reflections {
        notices.push((
            "puddle",
            "Reflexos nas poças desligados nesta placa.".into(),
        ));
    }
    if asked.ray_tracing && !result.ray_tracing {
        notices.push((
            "ray_tracing",
            "Ray tracing desligado nesta placa (proteção contra falha do driver).".into(),
        ));
    }
    if !smaa_kept && asked.explicit.has(crate::ExplicitGraphics::SMAA) {
        notices.push((
            "smaa",
            "SMAA indisponível neste aparelho: usando FXAA.".into(),
        ));
    }
    notices
}

/// Governor AO restorations allowed in one session: the picture is given back
/// step by step while the card keeps up, but a card that keeps failing is not
/// restored for ever (a device loss on top is recorded in `gpu-lost.cfg` and
/// restarts lighter, at most twice in a row - no crash loop).
pub(crate) const AO_RECOVERY_ATTEMPTS: u32 = 2;

/// One governor AO restoration step: the quality to restore to and the attempts
/// spent, or None when already as asked, held by the thermal cap, or out of
/// attempts.
pub(crate) fn ao_recovery_step(
    wanted: AoQuality,
    asked: AoQuality,
    thermal_cap: AoQuality,
    attempts: u32,
) -> Option<(AoQuality, u32)> {
    if wanted >= asked || thermal_cap <= wanted || attempts >= AO_RECOVERY_ATTEMPTS {
        return None;
    }
    let next = match wanted {
        AoQuality::Off => AoQuality::Cheap,
        _ => AoQuality::Full,
    }
    .min(asked);
    Some((next, attempts + 1))
}

pub(super) fn ceiling(info: &wgpu::AdapterInfo, vram: Option<u64>) -> Ceiling {
    ceiling_for(
        info.backend,
        info.device_type,
        &info.name,
        vram,
        amd_opengl_on_windows(info),
        cfg!(target_os = "android"),
        cfg!(target_os = "ios"),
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
) -> Ceiling {
    let gl = backend == wgpu::Backend::Gl;
    let sample_counts = 1 | 2 | 4 | 8;
    if omsi_cfg::flags::OMSI_FULL_GPU.is_set() {
        return Ceiling {
            msaa: 8,
            msaa_hard: false,
            ssao: !gl,
            ao_max: if gl { AoQuality::Off } else { AoQuality::Full },
            ao_auto: if gl { AoQuality::Off } else { AoQuality::Full },
            shadow_size: 8192,
            sample_counts,
            puddle_reflections: true,
            anisotropy: 16,
            ray_tracing: !android,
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
                Picture::Modest | Picture::AsAsked => AoQuality::Full,
            }
        };
    let ao_auto = ao_for(pic, AoMode::Auto, ao_max);
    let base = Ceiling {
        msaa,
        msaa_hard: amd_gl,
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
            // SMAA->FXAA is a weak Android (tile-based) chip's bandwidth saving; a
            // weak desktop chip/APU keeps the SMAA the player asked for
            smaa: !android,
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
    let asked = options;
    // a value the player set by hand is never downgraded by the tier (see
    // `Ceiling::respecting`); the ceiling only caps defaults and presets
    let ceiling = ceiling_for(
        info.backend,
        info.device_type,
        &info.name,
        vram,
        amd_opengl_on_windows(info),
        android,
        ios,
    )
    .respecting(&options);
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
    let options = if amd_opengl_on_windows(info) && options.msaa > 1 {
        log::warn!(
            "{}: no MSAA on AMD's OpenGL driver, which closes the game with it (OMSI_FULL_GPU=1 keeps the settings)",
            info.name
        );
        RenderOptions { msaa: 1, ..options }
    } else {
        options
    };
    let result = match picture(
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
                msaa: options.msaa.min(ceiling.msaa),
                shadow_size: options.shadow_size.min(ceiling.shadow_size),
                street_light: options.street_light.or(Some(false)),
                puddle_reflections: options.puddle_reflections && ceiling.puddle_reflections,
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
                msaa: options.msaa.min(ceiling.msaa),
                shadow_size: options.shadow_size.min(ceiling.shadow_size),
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
                msaa: options.msaa.min(ceiling.msaa),
                shadow_size: options.shadow_size.min(ceiling.shadow_size),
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
                msaa: options.msaa.min(ceiling.msaa),
                shadow_size: options.shadow_size.min(ceiling.shadow_size),
                street_light: options.street_light.or(Some(false)),
                ..options
            }
        }
        Picture::AsAsked => options,
    };
    // said on screen, not only in the log, whenever the picture was lowered
    for (reason, text) in downgrade_notices(&asked, &result, ceiling.smaa) {
        downgrade_notice(reason, text);
    }
    result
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

/// The AO a setting asks for: off when SSAO is off, else its quality (an unset quality with
/// the switch on is the old full one).
pub(crate) fn ao_asked(options: &crate::RenderOptions) -> AoQuality {
    if !options.ssao {
        AoQuality::Off
    } else if options.ssao_quality == AoQuality::Off {
        AoQuality::Full
    } else {
        options.ssao_quality
    }
}

#[cfg(all(test, not(target_os = "android")))]
#[path = "gpu_memory_tests.rs"]
mod tests;
