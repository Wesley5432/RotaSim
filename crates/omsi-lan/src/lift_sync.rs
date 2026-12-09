//! RotaSim: the wheelchair lift RotaSim moves on a bus (`VehicleInstance::lift_shift`: a mod's
//! lift its model does not animate, or one split out of a single mesh) as the other players
//! see it. A lift the model animates goes with its variables, as every animation does; this
//! one is moved by no variable, so the driver's game says where it is (`lift-shift ...`), to
//! each player, when it moves.

/// What a bus's driver says of its lift: the meshes moved and how far, of a model of
/// `meshes` meshes (the other games move them only on the same model: the split of a lift
/// out of one mesh adds meshes), or None: at rest.
#[derive(Debug, Clone, PartialEq)]
pub struct LiftShift {
    pub meshes: usize,
    pub moved: Vec<usize>,
    pub by: [f32; 3],
}

/// The command for `shift` (`lift-shift none` at rest); None when it does not fit a command.
pub fn encode(shift: Option<&LiftShift>) -> Option<String> {
    let Some(s) = shift else {
        return Some("lift-shift none".into());
    };
    let list: Vec<String> = s.moved.iter().map(|m| m.to_string()).collect();
    let text = format!(
        "lift-shift {} {:.3} {:.3} {:.3} {}",
        s.meshes,
        s.by[0],
        s.by[1],
        s.by[2],
        list.join(",")
    );
    (text.len() <= omsi_net::MAX_CHAT).then_some(text)
}

/// The lift of `text` (after `lift-shift `): Some(None) at rest, None: not one.
pub fn parse(text: &str) -> Option<Option<LiftShift>> {
    let text = text.trim();
    if text == "none" {
        return Some(None);
    }
    let mut w = text.split_whitespace();
    let meshes = w.next()?.parse().ok()?;
    let mut by = [0f32; 3];
    for b in &mut by {
        *b = w
            .next()?
            .parse()
            .ok()
            .filter(|v: &f32| v.is_finite() && v.abs() < 20.0)?;
    }
    let moved: Vec<usize> = w
        .next()?
        .split(',')
        .map(|m| m.parse().ok().filter(|m| *m < meshes))
        .collect::<Option<_>>()?;
    Some(Some(LiftShift { meshes, moved, by }))
}

/// Whether the lift moved enough since `sent` to be said again.
pub fn moved_since(now: Option<&LiftShift>, sent: Option<&LiftShift>) -> bool {
    match (now, sent) {
        (None, None) => false,
        (Some(a), Some(b)) => {
            a.moved != b.moved
                || a.meshes != b.meshes
                || a.by.iter().zip(&b.by).any(|(x, y)| (x - y).abs() > 0.005)
        }
        _ => true,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_lift_goes_there_and_back() {
        let s = LiftShift {
            meshes: 40,
            moved: vec![12, 13, 39],
            by: [0.85, 0.0, -0.32],
        };
        let text = encode(Some(&s)).unwrap();
        assert_eq!(
            parse(text.strip_prefix("lift-shift ").unwrap()),
            Some(Some(s.clone()))
        );
        assert_eq!(parse("none"), Some(None));
        assert_eq!(encode(None).unwrap(), "lift-shift none");
        // (a mesh the model has not got, a wild shift: not taken)
        assert_eq!(parse("40 0 0 0 40"), None);
        assert_eq!(parse("40 99 0 0 1"), None);
        assert!(moved_since(Some(&s), None));
        assert!(!moved_since(Some(&s), Some(&s)));
        let mut t = s.clone();
        t.by[2] -= 0.01;
        assert!(moved_since(Some(&t), Some(&s)));
    }
}
