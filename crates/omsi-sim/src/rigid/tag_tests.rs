//! RotaSim: the tag axle's steering.

use super::tests::bus;
use super::*;

/// RotaSim: a two-axle bus's rear axle stands on its turning line: tagged, it countersteers
/// all the same (it turned by nothing, whatever the strength).
#[test]
fn a_two_axle_bus_rear_axle_countersteers_when_tagged() {
    let def = bus();
    let mut rb = RigidBody::from_definition(&def, &[]);
    rb.steer_axles(0.5);
    let rear_axle = rb.wheel_axle.iter().copied().max().unwrap();
    let rear = rb.wheel_axle.iter().position(|&a| a == rear_axle).unwrap();
    let plain = rb.wheels[rear].steer;
    rb.set_tag_axle_steering(Some(TagAxleSteering {
        axle: rear_axle,
        multiplier: 1.0,
        fade_start_kmh: 15.0,
        fade_end_kmh: 40.0,
    }));
    assert!(rb.tag_axle_steering.is_some(), "a two-axle bus takes it");
    rb.steer_axles(0.5);
    let front = rb.wheels[0].steer;
    let tagged = rb.wheels[rear].steer;
    assert!(front > 0.0);
    if (def.axles[rear_axle].long - rb.rot_pnt_long).abs() < 0.5 {
        assert!(plain.abs() < 0.01, "on the line: straight untagged");
    }
    assert!(tagged < -0.01, "against the front: {tagged}");
    assert!(tagged.abs() < front.abs(), "less than the front");
    assert!(
        (rb.axle_steer(rear) - tagged).abs() < 0.05,
        "the model's variable with it"
    );
}
