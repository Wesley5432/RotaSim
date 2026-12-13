# Suspension types

A vehicle can give each axle a different kind of suspension: leaf springs, air bellows or a
progressive coil. This page is for vehicle modders.

OMSI 2 has one kind: a coil spring with a damper, read from each axle's `achse_feder`,
`achse_daempfer` and `achse_maxforce`. openOMSI keeps exactly that for every axle without a
`[suspension]` block. OMSI 2 skips the block, so the axle stays a coil strut there.

## Example

A bus with air suspension at the front and leaf springs at the rear. Add to the `.bus`:

```text
[suspension]
axle 0
type air

[suspension]
axle 1
type leaf
friction 3000
```

## Keys

Each line of the block is `key value`. Text after `//` is a comment.

| Key | Meaning | Default |
|---|---|---|
| `axle` | Axle index in the order of the `[newachse]` blocks, 0 = first | All axles |
| `type` | `coil`, `progressive`, `leaf` or `air` | `coil` |
| `friction` | Dry friction of the leaves, in N (leaf only) | 1500 |
| `progression` | Extra stiffness at 10 cm of compression, as a fraction of the spring rate | Depends on the type |
| `level_time` | Time constant of the levelling valve, in s (air only, 0.2-120) | 4 |
| `anti_roll` | Anti-roll bar strength, as a multiple of the axle's spring roll stiffness (0-3) | 0 |
| `cornering_factor` | Multiplier of the realistic tyre's cornering stiffness for this axle (0.25-2.5) | 1 |

- The last block that names an axle wins.
- A block without `axle` is the default for every axle no other block names.
- The spring rate (`achse_feder`), the damper and the maximum force stay those of the axle. The
  type only changes how they act.
- `kind` is accepted instead of `type`. An unknown type is a coil.

## Types

| Type | Also accepted | Behaviour | Default `progression` |
|---|---|---|---|
| `coil` | `spring`, `steel` | OMSI 2's linear strut, unchanged | 0 |
| `progressive` | | The spring stiffens with compression | 0.5 |
| `leaf` | `leaf_spring`, `ressort` | Stiffens, and the leaves add dry friction to the damper | 0.8 |
| `air` | `airbag`, `bellows`, `pneumatic` | Air bellows with a levelling valve | 0.35 |

### Leaf springs

The dry friction of the leaves damps even small movements. A leaf-sprung axle does not rock back
and forth on a smooth road.

### Air suspension

The levelling valve holds the empty vehicle's ride height whatever the load. It fills or bleeds
the bellows with the time constant `level_time`, so bumps pass by too fast for it while loading
is compensated. The bellows stiffen with compression.

Scripts still scale the spring rate with `Axle_Springfactor_*`, for kneeling and raising.

## Directional and fixed axles

Without a declaration every axle keeps OMSI's geometric steering angle, so an axle behind
the `[rot_pnt_long]` line counter-steers. A bus with a real steering tag axle can declare it
in its `.bus` (or in the rear section's file for a bi-articulated bus's last axle):

```text
[eixo_direcional]
axle 2
max_angle_deg 12
fade_start_kmh 15
fade_end_kmh 40
mode counter
fixed_axle 1
```

`mode counter` counter-steers in manoeuvres and straightens with speed, as most bus systems
do; `mode same` crosses to a smaller same-direction angle at speed. `fixed_axle` may repeat
and declares an axle that never steers (a fixed third axle drags and cuts the bend instead
of counter-steering). The manual tag-axle override in the options still wins over a
declaration.

## Articulation

Coupled sections follow kinematically, with a joint damper, a bounded share of the
section tyres' lateral force at the coupling, section roll from its own lateral
acceleration, and pusher anti-jackknife traction protection
(`articulation_<n>_anti_jackknife` reports the traction scale, 1 = no cut):

```text
[articulacao]
damping 1
lateral_gain 0.25
anti_jackknife 1
```

Those are also the defaults. `damping 0`, `lateral_gain 0` and `anti_jackknife 0` restore
the old undamped joint. Angles and gains here are estimates from real-bus behaviour, not
manufacturer data; measure a bus with
`cargo run -p omsi-sim --example handling -- --synthetic`.

The steering wheel feels the same physics: aligning torque is scaled by front-axle
load and front-tyre grip (weather, surface and standing water), parking scrub by
load and grip, and the sections' sway reaches the wheel and gamepad rumble. It is
calibrated to the old feel on dry asphalt at rest load and is scaled or switched
off with the existing force-feedback settings (per-wheel steering force,
self-centring, parking resistance and vibration, or `ff_enabled` off). Body roll
and pitch, the sections' own roll and the driver's head movement already follow
the body; there is no dedicated bellows-creak sound channel, so none is faked.
