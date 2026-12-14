use super::{
    AO_RECOVERY_ATTEMPTS, AoMode, AoQuality, Ceiling, GpuMemory, NoticeQueue, Picture, Seen,
    allowance_with_ram, anisotropy_with_temporal, ao_recovery_step, ceiling_for as ceiling_on,
    chip_name, downgrade_notices, dxgi_names_card, lighter_picture_on, one_card,
    parse_adreno_model, picture as picture_on, rt_gate, shared_cap_mb, shared_chip_by_name,
};

/// A desktop chip's picture (the phones pass their flags explicitly below).
fn picture(backend: Backend, device_type: DeviceType, name: &str, vram: Option<u64>) -> Picture {
    picture_on(backend, device_type, name, vram, false, false)
}

fn ceiling_for(
    backend: Backend,
    device_type: DeviceType,
    name: &str,
    vram: Option<u64>,
    amd_gl: bool,
) -> Ceiling {
    ceiling_on(backend, device_type, name, vram, amd_gl, false, false)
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
            msaa_hard: false,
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
            msaa_hard: false,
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
            msaa_hard: false,
            ssao: true,
            ao_max: AoQuality::Cheap,
            ao_auto: AoQuality::Off,
            shadow_size: 1024,
            sample_counts: all,
            puddle_reflections: false,
            anisotropy: 4,
            ray_tracing: false,
            rt_reduced: false,
            // a weak desktop chip keeps SMAA; only weak Android falls to FXAA
            smaa: true
        }
    );
    assert_eq!(
        c(Backend::Gl, DeviceType::Other, Some(16304), true),
        Ceiling {
            msaa: 1,
            msaa_hard: true,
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
        msaa_hard: false,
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
        msaa_hard: false,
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

/// A value set by hand is never downgraded by the tier: a weak desktop chip
/// (an APU) keeps the player's MSAA, anisotropy, shadow map, full AO and puddle
/// reflections; the same values from a default/preset are still capped. Hard
/// protections still cut: AMD OpenGL MSAA, AO on OpenGL, RT on the weak chip.
#[test]
fn a_manual_choice_is_never_downgraded_by_the_tier() {
    use crate::ExplicitGraphics as E;
    let info = wgpu::AdapterInfo {
        name: "AMD Radeon 780M Graphics".into(),
        vendor: 0x1002,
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
        ssao: true,
        ssao_mode: AoMode::On,
        ssao_quality: AoQuality::Full,
        puddle_reflections: true,
        ray_tracing: true,
        explicit: E(E::MSAA
            | E::ANISOTROPY
            | E::SHADOW_SIZE
            | E::SSAO
            | E::PUDDLE_REFLECTIONS
            | E::RAY_TRACING),
        ..super::RenderOptions::default()
    };
    let o = lighter_picture_on(&info, Some(8192), asked, false, false);
    assert_eq!(
        (o.msaa, o.anisotropy, o.shadow_size),
        (4, 16, 4096),
        "as set by hand"
    );
    assert_eq!(o.ssao_quality, AoQuality::Full);
    assert!(o.puddle_reflections);
    assert!(
        !o.ray_tracing,
        "RT on a shared chip lost the device: hard protection"
    );
    // the same picture without the manual mark: the tier caps it as before
    let o = lighter_picture_on(
        &info,
        Some(8192),
        super::RenderOptions {
            explicit: E::default(),
            ..asked
        },
        false,
        false,
    );
    assert_eq!((o.msaa, o.anisotropy, o.shadow_size), (1, 4, 1024));
    assert_eq!(o.ssao_quality, AoQuality::Cheap);
    assert!(!o.puddle_reflections);
    // SMAA: desktop Weak keeps it, weak Android falls to FXAA
    assert!(
        ceiling_for(
            Backend::Vulkan,
            DeviceType::IntegratedGpu,
            "AMD Radeon 780M",
            Some(8192),
            false
        )
        .smaa
    );
    assert!(
        !ceiling_on(
            Backend::Vulkan,
            DeviceType::IntegratedGpu,
            "Mali-G52",
            None,
            false,
            true,
            false
        )
        .smaa
    );
}

/// A notice only on a real fallback, with its reason, once per session:
/// no lowering, no notice; `ssao=auto` resolving cheap and FXAA the player
/// chose are not fallbacks; the same reason twice is one notice.
#[test]
fn a_notice_only_on_a_real_fallback_once_per_reason() {
    use crate::ExplicitGraphics as E;
    let asked = super::RenderOptions {
        msaa: 4,
        ssao: true,
        ssao_mode: AoMode::On,
        ssao_quality: AoQuality::Full,
        explicit: E(E::SMAA),
        ..super::RenderOptions::default()
    };
    assert!(
        downgrade_notices(&asked, &asked, true).is_empty(),
        "no fallback, no notice"
    );
    let lowered = super::RenderOptions {
        msaa: 1,
        ssao_quality: AoQuality::Cheap,
        ..asked
    };
    let notices = downgrade_notices(&asked, &lowered, false);
    let reasons: Vec<_> = notices.iter().map(|(r, _)| *r).collect();
    assert_eq!(reasons, ["msaa", "ssao", "smaa"]);
    assert!(notices.iter().all(|(_, text)| !text.is_empty()));
    // auto resolving cheap is the chip deciding as asked; FXAA chosen is the player's
    let auto = super::RenderOptions {
        ssao_mode: AoMode::Auto,
        explicit: E::default(),
        ..asked
    };
    assert!(
        downgrade_notices(&auto, &lowered, false)
            .iter()
            .all(|(r, _)| *r == "msaa")
    );
    let mut queue = NoticeQueue::default();
    assert!(queue.push("msaa", "uma".into()));
    assert!(!queue.push("msaa", "outra".into()), "once per session");
    assert!(
        queue.push("ssao", "outra".into()),
        "another reason is another notice"
    );
    assert_eq!(queue.take(), ["uma", "outra"]);
    assert!(queue.take().is_empty());
    assert!(
        !queue.push("msaa", "de novo".into()),
        "drained is not forgotten"
    );
}

/// Governor AO recovery is bounded: two restorations a session, then the
/// lighter picture stands (no lighten/restore oscillation for ever).
#[test]
fn governor_ao_recovery_is_bounded() {
    let (q, n) = ao_recovery_step(AoQuality::Off, AoQuality::Full, AoQuality::Full, 0).unwrap();
    assert_eq!((q, n), (AoQuality::Cheap, 1));
    let (q, n) = ao_recovery_step(q, AoQuality::Full, AoQuality::Full, n).unwrap();
    assert_eq!((q, n), (AoQuality::Full, AO_RECOVERY_ATTEMPTS));
    // lowered again after both attempts: no third restoration
    assert_eq!(
        ao_recovery_step(AoQuality::Cheap, AoQuality::Full, AoQuality::Full, n),
        None
    );
    // as asked, or held by the thermal cap: nothing to restore
    assert_eq!(
        ao_recovery_step(AoQuality::Full, AoQuality::Full, AoQuality::Full, 0),
        None
    );
    assert_eq!(
        ao_recovery_step(AoQuality::Off, AoQuality::Full, AoQuality::Off, 0),
        None
    );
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
