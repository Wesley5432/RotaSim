# Accessibility file (`rotasim_acessibilidade.cfg`)

RotaSim carries wheelchair passengers, passengers with reduced mobility and, in multiplayer, a conductor (cobrador).

## Passengers

- **Wheelchair passengers** (`pax_wheelchair_percent`, 3 % of the adults at the stops by default): they wait at the kerb, board by the ramp or the lift into the wheelchair space, ride free, and ask for the pram and wheelchair space when they get off.
- **Reduced-mobility passengers** (`pax_reduced_mobility_percent`, 8 % by default; older passengers, pregnancy, an injury, a visual impairment): they walk and board more slowly, board and alight with priority (wheelchair users first), take the preferential seat — the free seat nearest a door, never a standing place by choice and never a wheelchair space — and ask for their stop earlier, so the slower walk to the exit is not all done with the bus already standing there. They pay as anybody does; the ticket pack's age ranges price an older passenger's ticket. A timetable bus waits for them as for anybody boarding, and no longer: that hold is capped, so a slow passenger never keeps a bus at its stop for good. Set either share to 0 % for OMSI 2's passengers.

## The lift, and leaving with it out

The bus you drive has a lift at the door nearest the middle (or its own lift or ramp; `pax_wheelchair_lift`, Alt+L). It moves only with the bus stopped and that door open.

The lift is universal: a bus with no animated lift and no separate lift mesh gets RotaSim's own generic platform (deck, yellow guards and handrails) at that door, and a wheelchair rider boards and alights by it in full. That holds even where the mod's cabin file is thin — doors that name no path point, or no door at all: the threshold is then worked out from the cabin's path network and places, and any open door lets it move. A lift found by name alone does not suppress the generic platform: if the mod's lift meshes are hidden (another layout) or its variable is read by no shown mesh, the generic platform is drawn and ridden instead, so the bus is never left with no platform. A working lift of the mod's own — animated, unanimated and moved by RotaSim, or driven by `RotaSim_Lift_Out` — is used as before, with no second platform. Timetable (AI) buses show the generic platform too, coming out and down while a wheelchair rider's ramp runs at their door and going away after they roll in or out; their own lift meshes are not animated, so the generic platform is what is seen there. There is no interlock holding your bus — a bus script may make one: `RotaSim_Lift_Interlock` is 1 while the platform is not stowed (with `RotaSim_Lift_Out`, `RotaSim_Lift_Low` and `RotaSim_Lift_Goal` beside it), so a script can hold its stop brake until the lift is away. Without one, the warning comes early and keeps coming: as the door shuts on the platform still out, before the bus moves at all, and again every few seconds while it rolls with it out.

## Station elevators (prepared, not built)

Accessibility today is the vehicle's: the ramp, the lift and the wheelchair space. There is no station or bus-terminal (rodoviária) elevator yet, and no map object is read as one. The design it would follow, so maps and mods can prepare: a scenery object marked as a station lift would give a step-free path between the platform and the street for wheelchair and reduced-mobility passengers waiting there — they would arrive at the platform by it instead of appearing at the waiting place, and a rider getting off would leave by it — worked by itself like a timetable bus's ramp (a fixed ride time, nobody held for good: the same capped hold as boarding). Until that exists, waiting places on a platform are reached as they always were.

For each bus RotaSim works out by itself:

- the bus's own wheelchair lift or ramp: its meshes and the variables that move it (`elevador`, `elev`, `pcd`, `acessibilidade`, `plataforma`, `rampa`, `Rampe`, `Hublift`, `ascensor`, `lift` in their names), whether a variable runs the wrong way round, and a lift modelled as one mesh (`TS_Elevador.o3d`); a lift the mod does not animate, or animates by variables none of its scripts has, is animated by RotaSim itself;
- the wheelchair spaces (*box do cadeirante*): the places under a `passengercabin.cfg` heading such as `Passageiros em Pe Cadeirante`, or else an open floor space across from the lift door;
- the conductor's seat: the free seat nearest the cash desk.

Where it guesses wrong, put a file called `rotasim_acessibilidade.cfg` in the bus's folder (next to the `.bus`) or in its model's folder (next to the `model.cfg`). RotaSim takes what the file says and still works out what it leaves out. Restart the game (or load the bus again) after changing the lift part; the door, the spaces and the conductor's seat are read again within a couple of seconds.

The file is plain text in the style of OMSI's `.cfg` files: a keyword in brackets, then its values one per line. Text after `#` is a comment. A decimal comma works as well as a point.

## Keywords

| Keyword | Values | What it says |
| --- | --- | --- |
| `[elevador]` | door number | The bus has a platform lift at that door, counted from the front, 1 first. `0` leaves the door to RotaSim (the kerb-side door nearest the middle of the bus). |
| `[rampa]` | door number | As `[elevador]`, for a ramp: it folds out to the kerb and a wheelchair rolls straight over it. |
| `[elevador_variavel]` | name, part, end value, inverted | One block per script variable of the mod's lift. **part**: `saida` (out of the floor), `descida` (down to the kerb) or `tudo` (both, the default). **end value**: its value with the lift down at the kerb (default 1). **inverted**: `1` if the mod has the lift stowed at the end value and down at 0. |
| `[elevador_malha]` | mesh file | One block per mesh of the platform, as `model.cfg` names it. With variables, the wheelchair rides on these meshes (without any, on every mesh the variables move). Without variables: animated meshes give their variables; unanimated ones are moved by RotaSim itself, out of the door and down to the road. |
| `[elevador_animar]` | - | RotaSim animates the lift itself, out of the door and down to the road: the meshes of `[elevador_malha]`, or without any the lift it found. The mod's own animations of them stay at rest. For a mod whose lift animation is missing, broken or never driven. |
| `[box_cadeirante]` | x, y, z | One block per wheelchair space, in the bus's frame as in `passengercabin.cfg` (x right, y forward, z up). Each is the standing place nearest it in plan, within 0.6 m. With any of these, the cabin's headings no longer count. |
| `[cobrador]` | x, y, z | Where the conductor sits: the free seat nearest this point. |

`[lift]`, `[ramp]`, `[lift_var]`, `[lift_mesh]`, `[lift_animate]`, `[wheelchair_space]` and `[conductor]` are the same keywords in English.

## Example

The Caio Apache VIP IV: lift at the second door, two layouts each driven by its own switch (the second one the wrong way round), and its wheelchair space: the open floor on the left wall across from the lift door (standing place 66 of its `passengercabin-IV.cfg`). See [examples/accessibility/rotasim_acessibilidade.cfg](examples/accessibility/rotasim_acessibilidade.cfg).

```
[elevador]
2

[elevador_variavel]
cp_dummy_sw02
tudo
1
0

[elevador_variavel]
cp_dummy_sw03
tudo
1
1

[box_cadeirante]
-0.71935
-0.06193
1.25482
```

## Finding the values

- **Variables**: the lift's switches in `model.cfg` (`[newanim]` … `anim_trans`/`anim_rot`, the line after it) or in the cockpit script's `{trigger:…}`.
- **Positions**: `passengercabin.cfg` lists every `[passpos]` with its x, y and z; copy the ones of the wheelchair space and the conductor's seat.
- **What RotaSim found**: the game's log has a line `own lift of …` for each bus (its variables, whether it is a ramp, its wheelchair meshes) and `rotasim_acessibilidade.cfg read: …` when a file was used.
