//! ARM Mali (and Immortalis) chips on Android: telling them apart by the name the
//! driver reports, so a flagship Mali is not drawn as the weakest Mali there is.
//!
//! The classification is pure - name in, class out - so it is testable without a
//! phone, like the Adreno one in `gpu_memory`. It is deliberately conservative:
//! the name does not tell how many cores a chip has (a Mali-G78 MP10 is not an
//! MP24), so the middle tier is capped hard and anything unrecognised stays on
//! the weak profile exactly as before this module existed.

/// ARM's PCI vendor id, as wgpu reports it for a Mali adapter.
pub(crate) const ARM_VENDOR: u32 = 0x13b5;

/// A Mali model as the driver names it: `Mali-G715`, `Mali-T880`,
/// `Immortalis-G925` (the flagship line dropped the Mali word).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct MaliModel {
    /// `G` (the current line) or `T` (the old Midgard line).
    pub series: u8,
    pub model: u32,
    pub immortalis: bool,
}

/// How much picture a Mali chip may draw on Android (Vulkan only; on OpenGL
/// every phone chip stays weak, as a flagship Adreno already did).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum MaliClass {
    /// G31/G52, the T series, a generic `Mali` and anything unrecognised:
    /// the weak profile, unchanged.
    Weak,
    /// G57/G68/G76/G77/G78/G610/G615: a conservative step up (2048 shadow
    /// maps, 4x anisotropy, cheap ambient occlusion only when asked for,
    /// puddle reflections; still no MSAA and no ray tracing).
    Mid,
    /// G710 and up, and the Immortalis line: the same ceiling as a flagship
    /// Snapdragon (2x MSAA, 2048 shadow maps, 8x anisotropy, cheap ambient
    /// occlusion, puddle reflections as asked, never ray tracing).
    Flagship,
}

/// The Mali model a driver name tells, if any. A name that is not a Mali's, or
/// a Mali with no model (`Mali`, `Mali-400`), tells nothing.
pub(crate) fn parse_mali_model(name: &str) -> Option<MaliModel> {
    let lower = name.to_ascii_lowercase();
    let (rest, immortalis) = if let Some(at) = lower.find("immortalis") {
        (&lower[at + "immortalis".len()..], true)
    } else if let Some(at) = lower.find("mali") {
        (&lower[at + "mali".len()..], false)
    } else {
        return None;
    };
    // the series letter and the model number after it, skipping `-`, spaces
    // and the like (`Mali-G715`, `Mali G78`, `Immortalis-G925`)
    let mut chars = rest.chars().peekable();
    let series = loop {
        match chars.next() {
            Some(c @ ('g' | 't')) => break c as u8,
            Some(c) if c.is_ascii_alphanumeric() => return None,
            Some(_) => {}
            None => return None,
        }
    };
    let digits: String = chars.take_while(|c| c.is_ascii_digit()).collect();
    if digits.is_empty() {
        return None;
    }
    Some(MaliModel {
        series: series.to_ascii_uppercase(),
        model: digits.parse().ok()?,
        immortalis,
    })
}

/// Whether a name is a Mali's at all (model or not), Immortalis included.
pub(crate) fn is_mali_name(name: &str) -> bool {
    let lower = name.to_ascii_lowercase();
    lower.contains("mali") || lower.contains("immortalis")
}

/// The class of the Mali a name tells; not a Mali, or one that tells no
/// model, is weak - the profile every Mali drew with before.
pub(crate) fn mali_class(name: &str) -> MaliClass {
    let Some(m) = parse_mali_model(name) else {
        return MaliClass::Weak;
    };
    if m.series != b'G' {
        return MaliClass::Weak;
    }
    if m.immortalis || m.model >= 710 {
        MaliClass::Flagship
    } else if matches!(m.model, 57 | 68 | 76 | 77 | 78 | 610 | 615) {
        MaliClass::Mid
    } else {
        MaliClass::Weak
    }
}

/// Whether a Vulkan adapter gets the conservative device limits (the WebGPU
/// defaults for the storage-buffer and buffer sizes instead of the largest
/// the driver advertises - the Intel Vulkan precedent in `gpu/open.rs`).
/// A precaution for Mali drivers, declared as such: no device evidence says
/// the advertised maxima break a Mali, and nothing the renderer binds comes
/// near them, so the defaults cost nothing.
pub(crate) fn conservative_limits(backend: wgpu::Backend, vendor: u32, name: &str) -> bool {
    backend == wgpu::Backend::Vulkan && (vendor == ARM_VENDOR || is_mali_name(name))
}

/// Whether the previous run's log says a Mali driver went down while the
/// shaders were being compiled - the case where Android's `code_cache` (the
/// driver's own compiled pipelines) is thrown away before the next start, as
/// it already was after every run on an Adreno 6xx-8xx. A normal Mali run
/// keeps its cache: recompiling ~110 pipelines is seconds of black screen.
pub fn prev_run_mali_shader_crash(prev_log: &str) -> bool {
    if !is_mali_name(prev_log) {
        return false;
    }
    let last = prev_log
        .lines()
        .rev()
        .find(|l| !l.trim().is_empty())
        .unwrap_or("");
    last.contains("renderer: compiling")
        || last.contains("cloud noise made")
        || last.contains("opening graphics device")
        || last.contains("compiling renderer pipelines")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mali_models_are_read_from_the_driver_name() {
        for (name, series, model, immortalis) in [
            ("Mali-G52", b'G', 52, false),
            ("Mali-G57", b'G', 57, false),
            ("Mali-G68", b'G', 68, false),
            ("Mali-G76", b'G', 76, false),
            ("Mali-G77", b'G', 77, false),
            ("Mali-G78", b'G', 78, false),
            ("Mali-G610", b'G', 610, false),
            ("Mali-G615", b'G', 615, false),
            ("Mali-G710", b'G', 710, false),
            ("Mali-G715", b'G', 715, false),
            ("Mali-G720", b'G', 720, false),
            ("Mali-T880", b'T', 880, false),
            ("Immortalis-G715", b'G', 715, true),
            ("Immortalis-G925", b'G', 925, true),
            ("Mali-G78 MP24", b'G', 78, false),
        ] {
            assert_eq!(
                parse_mali_model(name),
                Some(MaliModel {
                    series,
                    model,
                    immortalis
                }),
                "{name}"
            );
        }
        for name in ["Mali", "Mali-400", "", "Adreno (TM) 830", "Apple A17 Pro"] {
            assert_eq!(parse_mali_model(name), None, "{name}");
        }
    }

    #[test]
    fn mali_classes_are_conservative() {
        for name in [
            "Mali-G710",
            "Mali-G715",
            "Mali-G720",
            "Mali-G725",
            "Immortalis-G715",
            "Immortalis-G925",
        ] {
            assert_eq!(mali_class(name), MaliClass::Flagship, "{name}");
        }
        for name in [
            "Mali-G57",
            "Mali-G68",
            "Mali-G76",
            "Mali-G77",
            "Mali-G78",
            "Mali-G610",
            "Mali-G615",
        ] {
            assert_eq!(mali_class(name), MaliClass::Mid, "{name}");
        }
        // weak exactly as before: the small ones, the old line, no model,
        // and not a Mali at all
        for name in [
            "Mali-G31",
            "Mali-G52",
            "Mali-T880",
            "Mali",
            "",
            "Adreno (TM) 830",
        ] {
            assert_eq!(mali_class(name), MaliClass::Weak, "{name}");
        }
        assert!(is_mali_name("Immortalis-G715"));
        assert!(!is_mali_name("Adreno (TM) 830"));
    }

    #[test]
    fn conservative_limits_are_for_vulkan_mali_only() {
        use wgpu::Backend;
        assert!(conservative_limits(Backend::Vulkan, ARM_VENDOR, ""));
        assert!(conservative_limits(Backend::Vulkan, 0, "Mali-G78"));
        assert!(conservative_limits(Backend::Vulkan, 0, "Immortalis-G715"));
        assert!(!conservative_limits(Backend::Gl, ARM_VENDOR, "Mali-G78"));
        assert!(!conservative_limits(
            Backend::Vulkan,
            0x5143,
            "Adreno (TM) 830"
        ));
        assert!(!conservative_limits(Backend::Dx12, ARM_VENDOR, "Mali-G78"));
    }

    #[test]
    fn only_a_mali_shader_crash_throws_the_cache_away() {
        let crash = "graphics adapter: Mali-G78 (IntegratedGpu, Vulkan)\n\
                     opening graphics device: Mali-G78, compiling renderer pipelines";
        assert!(prev_run_mali_shader_crash(crash));
        // a normal run that ended after drawing keeps its cache
        let fine = "graphics adapter: Mali-G78 (IntegratedGpu, Vulkan)\n\
                    renderer: Mali-G78 (Vulkan), Rgba8UnormSrgb, 1x MSAA";
        assert!(!prev_run_mali_shader_crash(fine));
        // another chip's crash is not this rule's (the Adreno one is separate)
        let adreno = "graphics adapter: Adreno (TM) 740 (IntegratedGpu, Vulkan)\n\
                      compiling renderer pipelines";
        assert!(!prev_run_mali_shader_crash(adreno));
        assert!(!prev_run_mali_shader_crash(""));
    }
}
