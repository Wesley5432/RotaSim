# RotaSim — Interactivity roadmap

This document defines the implementation order for the six approved interaction areas tracked by [issue #20](https://github.com/Wesley5432/RotaSim/issues/20). It is an engineering plan, not a claim that the features below are already implemented.

## Existing systems to extend

RotaSim already has several useful foundations:

- The passenger simulation models waiting, boarding, ticket sales, riding, stop requests, alighting, transfers, wheelchair access and pedestrian walking.
- Passengers can greet or complain about poor lighting, temperature, humidity, delays and uncomfortable driving. The player can hear ticket requests, payment/change feedback and thanks.
- Pedestrians use the map's footpath network, wait for pedestrian signals and account for approaching traffic.
- AI traffic has lane occupancy, junction reservations, traffic-light requests, pedestrian requests, horn behavior and player/AI vehicle tracking.
- The mobile touch layout already exposes driving, walking, camera, map, timetable and vehicle-panel controls.
- Rail vehicle dynamics and rail driving exist; passenger exchange at rail platforms is a separate integration task.

The goal is to connect and deepen these systems rather than introduce parallel simulations that disagree with OMSI scripts or map data.

## Delivery order

### Phase 1 — Passenger reactions

Extend the existing passenger state machine and event/audio path. Reactions should be contextual to the current service: harsh braking/acceleration, cornering, crowding, missed stop requests, long dwell, delays, temperature and accessibility. Prefer existing OMSI voice/event assets when available; add localized text only where an existing voice is unavailable.

Requirements:
- Keep reactions deterministic in the simulation and avoid per-frame random dialogue.
- Add cooldowns and per-journey event guards to prevent repeated complaints.
- Do not punish a player twice for one incident.
- Keep current behavior as the default for old saves and maps.
- Add unit tests for thresholds, cooldowns, event deduplication and disabled/legacy behavior.

### Phase 2 — Interactive vehicle cabin

Build on the existing touch actions and vehicle script variables. Every visible control must either operate a real vehicle function or be clearly marked unavailable for that vehicle.

Priorities:
- Context-sensitive controls for doors, ramps/lifts, destination signs, lights, wipers, HVAC, ticketing and passenger announcements.
- Clear pressed/active/fault feedback, with visual and optional audio confirmation.
- Respect each vehicle's OMSI scripts and variable conventions; never hard-code one bus's control layout for all buses.
- Avoid duplicate commands from touch, keyboard, controller and multiplayer input.

### Phase 3 — Responsive pedestrians and road traffic

Extend the current footpath and AI traffic models:
- Pedestrians react to nearby buses, horns, emergency vehicles, blocked crossings and unsafe approaches.
- AI vehicles yield consistently to pedestrians and buses pulling out of stops, while respecting traffic-light and junction reservations.
- Reactions are bounded by distance and time; distant agents use cheaper updates.
- Keep deterministic update order and avoid expensive all-to-all proximity checks.

### Phase 4 — Stops, stations and modal interchange

Unify passenger-facing service information without conflating road and rail vehicle physics:
- Show line, direction, destination and accessible boarding information at stops and platforms.
- Improve queues, door selection, boarding/alighting order and capacity feedback.
- Connect bus stops, BRT stations, tram stops, metro platforms and railway platforms through transfer destinations and walking links.
- Use map-authored paths, platforms, stairs, ramps and lifts when present; do not invent geometry when map data is absent.
- Keep the rail station passenger-exchange model isolated behind a clear adapter until it is integrated with the live map/passenger pipeline.

### Phase 5 — Multiplayer event authority

Replicate semantic events and authoritative state, not translated UI strings or local animation details.

Requirements:
- The host/server owns passenger boarding, ticket sale, stop request, door/lift operation and service-state outcomes.
- Clients may predict cosmetic feedback but must reconcile with authoritative state.
- Include stable event IDs or sequence numbers for deduplication.
- Handle reconnects and late joiners with a state snapshot.
- Do not broadcast high-frequency proximity chatter; use local presentation for cosmetic reactions.

### Phase 6 — Mobile-first interaction and HUD

Improve the existing adaptive touch layout instead of layering a second mobile UI:
- Configurable HUD visibility, scale and positions with safe-area awareness.
- Larger touch targets on phones, denser layouts on tablets and gamepad/keyboard parity.
- Contextual cabin panel pages and quick actions without covering the road view.
- Accessibility options for contrast, text size, vibration and audio cues.
- Persist settings with backward-compatible defaults.
- Use capability/performance tiers so low-end devices receive fewer decorative updates without losing gameplay-critical interaction.

## Cross-cutting performance and compatibility

- No feature may require Vulkan-only functionality for core gameplay; presentation must have a fallback path.
- Keep gameplay state in omsi-sim; keep rendering and touch presentation in omsi-app.
- Reuse existing map, vehicle script, localization, audio and multiplayer contracts.
- Bound per-frame work by active nearby agents and use spatial indexes already available.
- Profile low-end Android, mid-range Android, Adreno, Mali and desktop separately.
- Add tests at the simulation boundary; validate visuals and touch behavior in runtime builds before claiming completion.

## Acceptance checklist

- [ ] Passenger reactions have cooldowns, deduplication and tests.
- [ ] Vehicle controls have real actions and state feedback across multiple vehicle types.
- [ ] Pedestrian/traffic reactions are safe, deterministic and bounded.
- [ ] Bus/BRT/rail station transfers work with accessible paths and correct platform/door selection.
- [ ] Multiplayer events are authoritative, deduplicated and reconnect-safe.
- [ ] HUD is configurable, touch-friendly and backward-compatible.
- [ ] Performance is measured on low/mid/high Android hardware and desktop.
- [ ] Existing OMSI 2 maps, vehicles, scripts and saves remain compatible.
