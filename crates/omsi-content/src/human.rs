//! `.hum` humans (unit `mc_human`).

use omsi_cfg::CfgFile;
use std::path::{Path, PathBuf};

/// A human model's `[seatheight]`, made safe to seat somebody with. It is the drop from
/// the seat's hip point (`[passpos]`) to the seated model's origin - about 9 cm less
/// than the hip joint's height, 0.82 m or so for an adult - not the height of the seat
/// surface. A mod that omits it (0), writes it in centimetres (82), gives the seat
/// surface instead (0.45 for an adult) or writes something non-finite otherwise anchors
/// the seated body that far from its seat: the pelvis floats above the seat or sinks
/// through it and the legs fold to compensate, which reads as a distorted passenger.
/// `hip_z` is the `[links]` hip joint's height, when the file gives a usable one.
pub fn sane_model_seat_height(raw: f32, hip_z: f32) -> f32 {
    let hip = (hip_z.is_finite() && (0.30..=1.40).contains(&hip_z)).then_some(hip_z);
    let fallback = hip.map_or(0.82, |h| ((h - 0.09) * 1000.0).round() / 1000.0);
    if !raw.is_finite() || raw <= 0.0 {
        return fallback;
    }
    // centimetres, as some authors write every length in the file
    let raw = if (10.0..=150.0).contains(&raw) { raw / 100.0 } else { raw };
    match hip {
        // far from this body's own hip, it cannot be this body's seated drop
        Some(h) if raw < h - 0.28 || raw > h + 0.02 => fallback,
        Some(_) => raw,
        None => raw.clamp(0.35, 1.15),
    }
}

/// A seat's own height (the fourth `[passpos]` value: the hip point over the floor the
/// feet rest on), made safe for a seated pose. The caller has already decided the place
/// is a seat, so a missing, negative or non-finite height falls back to an ordinary
/// seat; centimetres are read as centimetres, and the rest is kept to what a vehicle
/// or bench seat can be. Unclamped, a height near zero folds the thighs and knees to
/// their limit and one of 45 (centimetres) puts the procedural pose's floor 45 m under
/// the seat, stretching the legs straight at it.
pub fn sane_place_seat_height(raw: f32) -> f32 {
    if !raw.is_finite() || raw <= 0.0 {
        return 0.45;
    }
    let raw = if (10.0..=200.0).contains(&raw) { raw / 100.0 } else { raw };
    raw.clamp(0.35, 1.10)
}

#[derive(Debug, Clone, PartialEq, Default)]
pub struct Human {
    pub path: PathBuf,
    pub model: String,
    pub seat_height: f32,
    pub feet_dist: f32,
    pub height: f32,
    pub links: Vec<f32>,
    pub voice: String,
    pub walk_param: [f32; 5],
    pub mass: f32,
    pub age: Option<i32>,
    /// openOMSI's `[priority_seat]`: a preferential seat is for them.
    pub priority_seat: bool,
}

impl Human {
    pub fn load(path: &Path) -> Result<Human, omsi_cfg::CfgError> {
        let f = CfgFile::read(path)?;
        let mut h = Human {
            path: f.path.clone(),
            walk_param: [1.4, 66.0, 1.0, 1.0, 0.0],
            ..Default::default()
        };
        let mut r = f.reader().disabled_blocks();
        while let Some(k) = r.next_keyword() {
            match k.as_str() {
                "model" => h.model = r.str().to_string(),
                "seatheight" => h.seat_height = r.f32(),
                "humangeom" => {
                    h.feet_dist = r.f32();
                    h.height = r.f32();
                }
                "links" => h.links = (0..22).map(|_| r.f32()).collect(),
                "voice" => h.voice = r.str().to_string(),
                "walk_param" => h.walk_param = r.f32s::<5>(),
                "mass" => h.mass = r.f32(),
                "age" => h.age = Some(r.i32()),
                "priority_seat" => h.priority_seat = true,
                _ => {}
            }
        }
        // (see `sane_model_seat_height`: every seated anchor subtracts this, so a bad
        // value in one `.hum` distorts every passenger of that type on every seat)
        h.seat_height = sane_model_seat_height(h.seat_height, h.links.get(2).copied().unwrap_or(0.0));
        Ok(h)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_models_seat_height_is_kept_only_when_it_fits_its_body() {
        // an ordinary adult and an ordinary child keep theirs
        assert_eq!(sane_model_seat_height(0.83, 0.92), 0.83);
        assert_eq!(sane_model_seat_height(0.48, 0.55), 0.48);
        // missing, negative and non-finite: the hip's own drop
        for raw in [0.0, -0.83, f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
            assert_eq!(sane_model_seat_height(raw, 0.92), 0.83, "{raw}");
        }
        // centimetres are read as centimetres
        assert_eq!(sane_model_seat_height(83.0, 0.92), 0.83);
        // the seat surface's height written for an adult, and other absurd lengths
        for raw in [0.45, 0.02, 2.0, 45.0, 820.0] {
            assert_eq!(sane_model_seat_height(raw, 0.92), 0.83, "{raw}");
        }
        // without a usable hip joint the value is at least bounded
        assert_eq!(sane_model_seat_height(0.0, 0.0), 0.82);
        assert_eq!(sane_model_seat_height(82.0, f32::NAN), 0.82);
        assert_eq!(sane_model_seat_height(9.0, 92.0), 1.15);
        assert_eq!(sane_model_seat_height(0.1, -1.0), 0.35);
    }

    #[test]
    fn a_seats_height_is_bounded_for_a_seated_pose() {
        assert_eq!(sane_place_seat_height(0.45), 0.45);
        assert_eq!(sane_place_seat_height(0.85), 0.85);
        // centimetres, a height near zero, and a height past any seat
        assert_eq!(sane_place_seat_height(45.0), 0.45);
        assert_eq!(sane_place_seat_height(0.02), 0.35);
        assert_eq!(sane_place_seat_height(9.0), 1.10);
        for raw in [0.0, -0.45, f32::NAN, f32::INFINITY] {
            assert_eq!(sane_place_seat_height(raw), 0.45, "{raw}");
        }
    }

    #[test]
    fn loading_a_human_repairs_its_seat_height() {
        let dir = std::env::temp_dir().join(format!("omsi-human-seat-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let links = "0.09\n0\n0.92\n0.09\n-0.03\n0.53\n0.02\n1.17\n0.18\n-0.05\n1.43\n\
                     0.44\n-0.04\n1.41\n-0.02\n1.55\n0.69\n-0.03\n1.43\n0.9\n-0.03\n1.43\n";
        for (seat, want) in [("0.83", 0.83), ("0", 0.83), ("83", 0.83), ("0.45", 0.83)] {
            let path = dir.join("person.hum");
            std::fs::write(&path, format!("[model]\nmodel.cfg\n\n[seatheight]\n{seat}\n\n[links]\n{links}")).unwrap();
            assert_eq!(Human::load(&path).unwrap().seat_height, want, "{seat}");
        }
        std::fs::remove_dir_all(&dir).ok();
    }
}
