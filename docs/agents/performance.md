# Performance

Measuring a frame, what costs one, and when UI may redraw. Part of the notes indexed in [`AGENTS.md`](../../AGENTS.md).

## Measuring a frame

⚠️ **A FRAME MEASUREMENT THROUGH VSYNC MEASURES THE DISPLAY.** `MELD_FPS=1` prints
`frame_time`, and Bevy presents with `AutoVsync` by default — so a GPU that finishes inside
the refresh interval reports the INTERVAL, and every A/B comes back "no change" however much
work is removed. Measured through the cap, **30x fewer pixels and 15.5x fewer ground vertices
BOTH read as no change**; uncapped (`MELD_VSYNC=0`) the same two arms moved -69% and -74%.
Two hypotheses were "refuted" by a clamp before anyone noticed. **Uncap before concluding
anything about where a frame goes** — and cap it again to play, since the uncapped renderer
is not the game's pacing.
⚠️ **AND `DepthOfField` WAS INERT FOR AS LONG AS IT EXISTED — the fourth of these.** The camera
spawned it unconditionally and it did nothing: Bevy's DoF reads the depth texture and this
camera had no prepass, so the authored tilt-shift never once ran. Adding the prepass for the HP
decals switched it on by accident, and at the authored `aperture` 2.2 it softened the whole
arena, pixel-art sprites included — which is the one thing this renderer must not do. It is
`Look::aperture = 0` (off) now, and any positive f-stop turns it on. The rule these four share:
**a feature nobody could see was never tuned**, so switching one on is a LOOK CHANGE and belongs
in its own pass rather than riding in on an unrelated one.

⚠️ **THE COST OF A FRAME IS ITS PIXELS** (`DG-85`, [`world_view.rs`](../../client/crates/meld-client/src/world_view.rs)).
On a Retina screen the world is drawn at 1440 lines and enlarged, and the menus at the screen's own
size by a camera of their own, so never look for the UI's camera with `Camera3d`. `MELD_LINES=<n>`
sets the lines, 0 for the screen's own. `MELD_FPS=1` prints `game only` beside each frame time: the
part that is the game's own work and not drawing. Compare whole runs of 15 seconds or more, taken in
turns; swapping something in and out several times a second does not show what the GPU pays for it.

⚠️ **And `MELD_WIN` was INERT for as long as it existed**, which is the third time this repo
has tuned through a broken instrument (`MELD_GEAR_TIER`, the MCP backpack). `mode` was
`default_window_mode()` unconditionally, so the window always took the monitor's video mode
and `resolution` stayed the *windowed fallback* its own comment names — the pixel count never
moved, and the fill-rate A/B its comment promises answered confidently about nothing. It
leaves fullscreen when asked now. `MELD_GROUND_SUB=<n>` is its counterpart for the half
`MELD_WIN` structurally cannot see: the ground is ONE mesh of 161,604 vertices, each running
`total_height` five times (once to displace, four for `terrain_normal`), and none of that
scales with pixels.
⚠️ **Any timing taken on this box while other agents build is noise** — measured at load
average 29-49, identical configs drifted 24 -> 35 ms back-to-back and produced a 92 ms
"baseline" that was pure contamination. Prefer a SAME-PROCESS A/B (`LOOK_FILE` toggles flip
live) over separate runs, and read a suspicious result as the instrument before the code.
⚠️ **AND A LIGHT-DENSE SCENE OVERFLOWS THE CLUSTER INDEX LIST, WHICH BEVY ONLY LEARNS A FRAME
LATE.** GPU clustering writes one `u32` per (froxel, light) pair into a single per-view list,
sized at 65,536 by default, and detects the overflow by reading the GPU's own count BACK — so
an overflowing scene renders with TRUNCATED light lists ("the scene lighting may have been
corrupted for a few frames") before the resize lands. Last City is over the line: a `NightLamp`
per townsperson plus the magitech pylons is ~30 point lights of real range standing in one
plaza. `ClusterCapacity` ([`main.rs`](../../client/crates/meld-client/src/main.rs)) sizes the list up
front, in `Plugin::finish` — the resource does not exist until `PbrPlugin::finish` builds it
from the `RenderAdapter`, so neither `build` nor a `Startup` system can reach it in time.
⚠️ **Do not round the capacity up "to be safe":** the whole list is zeroed and re-uploaded
EVERY frame, per view, so capacity is per-frame bandwidth and not a one-time allocation.
`MELD_CLUSTER_INDICES=<n>` is how it gets re-measured — set it LOW and the resize warning
reports `next_power_of_two` of the TRUE demand, since the GPU counts what it needed regardless
of what the buffer could hold, so one warning from a tiny start answers outright instead of a
ladder of doublings.

## UI, materials and lights

**UI REDRAWS ON CHANGE, NOT ON FRAME.** Thirteen panels tore their node trees down and
rebuilt them every frame (layout plus glyph shaping, for text that changes ten times a
second at most). The pattern is `is_changed()` on every input at the top of the system —
and a resource that is aged every frame has to be touched only when something is live
(`advance_hit_fx`, `advance_atb_flash`), or its flag is always on. A plate that FOLLOWS
something (the action HUD, a mob nameplate) keeps a content key and is moved in place;
`glass::redraw_key` hashes the inputs. Write a `Transform`, `Visibility` or material only
when the value moved — a `DerefMut` write flags it changed whether or not it did, and every
flagged transform is re-propagated and re-extracted. **A material most of all**: `Assets::
get_mut` flags the asset modified and the render thread rebuilds its bind group, so a system
that re-sets the same texture or tint on every sprite in view every frame costs the frame
6 ms (measured, `SC-10`). Read with `get` first and take `get_mut` only when the value moved;
a continuous pulse gets quantised so its writes land a few times a second. **And ONE cube
shadow map per scene**: a shadowed point light is six scene passes a frame, so `illuminate_players`
lets only the strongest lit lamp cast — a night fight with six lamps ran 37 views a frame and
18.6 ms of render thread, 3.0 ms with one caster.

## Terrain height

**`terrain_height` MUST NOT ALLOCATE.** It runs per entity that moved, per detail cell, per
grass blade, and per minimap tile; every landform table behind it is an `Arc<Vec<_>>`
(`shore_data()` is seven refcount bumps). A caller that needs an owned, sorted copy clones
the `Arc`'s contents explicitly (`(*ridges()).clone()`) so the cost is visible at the site.
