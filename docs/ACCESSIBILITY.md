# Accessibility file (`rotasim_acessibilidade.cfg`)

RotaSim carries wheelchair passengers and, in multiplayer, a conductor (cobrador). For each bus it works out by itself:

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
