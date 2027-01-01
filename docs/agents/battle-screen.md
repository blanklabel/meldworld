# The battle screen

Feet rings, the order wheel, aiming, the turn-order bar, the command menu and the results cards. Part of the notes indexed in [`AGENTS.md`](../../AGENTS.md).

## Rings at the feet

**THE FIGHT IS READ ON THE BODIES FIGHTING IT.** There is no party HUD along the bottom edge
and no plate floating over a creature: a combatant's health is a **ring on the ground at its
feet** ([`battle_rings.rs`](../../client/crates/meld-client/src/battle_rings.rs) +
`feet_ring.wgsl`), and the orders for whoever is being asked are a **wheel of wedges
around that hero** ([`battle_radial.rs`](../../client/crates/meld-client/src/battle_radial.rs) +
`command_wheel.wgsl`), lying on the ground with the body standing in it. A readout kept
anywhere else makes "how is the Knight doing" a question you answer by looking away from the
Knight, and four heroes against a pack of five put nine of them around the edges of a fight
happening in the middle.

The ring is read as **LIQUID**: a green pool, the red bed a hit opens under it, a dark vessel
holding both, gradients rather than cuts between the three. **Green is life and red is what
life cost** — whose body it is rides the outer hairline, since the body is standing inside the
ring. The pool is centred on the arc nearest the camera and empties toward the BACK, so the
readable half stays full until the fighter is nearly gone; the HP number is written into the
stroke along its own curve, a glyph at a time, each turned to the tangent taken from the
PROJECTION (the ring is an ellipse on screen, so the tangent at an angle is not that angle).
⚠️ **AND IT RIDES THE SURFACE FACING THE VIEWER, NOT THE CENTRE-LINE.** `TEXT_RADIUS` is the
torus's MAJOR radius — the circle through the MIDDLE of the tube, where nothing is drawn — so
digits written there straddle the rim, half on the green and half over the bare ground inside
the hole. That is what *"the text isn't on the glass tube"* looks like, and two attempts to
nudge it with a constant both failed and had to: **the offset is a DIRECTION, not a height.**
The part of a fat tube a camera sees is its centre-line pushed one minor radius straight AT
the camera — outward and upward together, in proportions that change with the pitch — so it is
taken from the camera each frame and stays seated at any angle. A shade past the surface
(1.15x), because a glyph is placed by its centre and read by its mass.
**AND THE NUMBER IS A `ForwardDecal` NOW, PRINTED ONTO THE TUBE**
([`ring_digits.rs`](../../client/crates/meld-client/src/ring_digits.rs)). It is projected onto
whatever is under it, so it takes the tube's curvature FROM the tube instead of being told
about it — and it is a world-space object, so it cannot drift when the camera moves, because it
is not placed relative to the camera at all. The paragraph above is what the screen-space
version cost: three failed attempts at an offset that is a DIRECTION rather than a height, a
rotation that had to be sampled from the projection because a ring on the ground is an ellipse
on screen, and a whole readout rebuilt every time the camera or any body moved.
⚠️ **THIS ENTRY USED TO SAY "BLOCKED", AND THE BLOCKER HAD BEEN GONE FOR A LONG TIME.** Forward
decals need a `DepthPrepass`; this camera had none, because the ground displaces in its vertex
stage and the prepass would have rasterised it FLAT — the world renders as a strip of land over
open sky. The prerequisite written down here was "a prepass vertex entry applying the same
`total_height`" — and `ground_prepass.wgsl` was written later, for an unrelated reason (the
terrain was shadowing itself with exactly that undisplaced sheet), and does precisely that. The
shadow pass and the depth prepass take their vertex stage from the SAME hook, so the blocker
died the day that file landed and the note was the only thing still saying otherwise. **A
recorded blocker is a fact with a timestamp on it**; re-check the cause before believing one.
⚠️ **AND IT IS OUR OWN DECAL MATERIAL, NOT `bevy_pbr`'s — ONE LINE OF ITS SHADER IS WHY.**
`get_forward_decal_info` recovers a decal's scale as `(world_from_local * vec4(1,1,1,0)).xyz`,
which is the SUM OF THE MATRIX'S THREE BASIS COLUMNS and equals `(sx, sy, sz)` only when the
rotation is IDENTITY. It divides the tangent by that to build a TBN and parallax-corrects the UV
in tangent space — fine for the axis-aligned decal stamped on flat ground that the engine ships
for. Every glyph quad here is rotated, and each one differently (they follow the arc AND turn to
face the camera), so that divisor is an arbitrary vector — measured on a failing glyph,
`(0.141, -0.065, 0.280)`, negative in one axis and an order of magnitude apart between them. The
TBN is skewed by an amount that depends purely on orientation, and the UV with it: glyphs at one
end of every number came out smeared, then missing, ANTISYMMETRICALLY along the arc, worse the
further the quad stood off its surface and indifferent to the quad's size.
⚠️ **FOUR ROUNDS OF TUNING CONSTANTS MOVED WHICH DIGITS WERE LOST AND NEVER FIXED IT**, which is
the tell that it was never a constant — reported from play as *"seems like you might be hitting
your head against a wall"*, and the right answer was to read the engine's shader instead of
permuting inputs to it. `ring_digit.wgsl` projects ORTHOGRAPHICALLY ALONG THE QUAD'S OWN NORMAL:
read the prepass depth, rebuild the world point under the pixel, drop it into the quad's frame
(a dot against each column over its squared length — no matrix inverse, no assumption about the
rotation), and use the two in-plane coordinates as the UV. There is no tangent space, so there
is nothing for a rotation to corrupt; it is both correct and shorter. A fragment landing outside
its own box is REJECTED rather than smeared, which is also what makes the quads safe to overlap
and safe to hang past the tube.
⚠️ **AND A DECAL NEEDS A `depth_bias` TO WIN AGAINST THE THING IT IS PRINTED ON.** The quads
stand `CLEARANCE` off the tube, and 0.035 of a world unit is nothing at the far rank — so a
distant creature's trailing digits resolved against the tube behind them and were never drawn,
while the creature beside it was perfect. ⚠️ **It was found by making the shader SAY what it was
doing**: painting the out-of-box and no-depth branches in flat colours showed there were no quad
fragments there at all — neither on target nor missing — and a one-shot log then proved the
placement was fine (`label="44/60" placed=[0,1,2,3,4]`). Between those two facts the fragments
could only have been killed before the shader ran. A/B'd in ONE binary at one window size,
because the two captures that first suggested it were taken at different resolutions and depth
precision was exactly what was in question: bias 0 draws `44/6`, bias 1000 draws `44/60`.
⚠️ **ONE DECAL PER GLYPH, NOT ONE PER NUMBER.** A single quad carrying the whole label is half
the draw calls and is the obvious shape — and a flat quad over a CURVED arc only touches the
tube in the middle, so the ends of the number hang off into the hole and smear down the ground.
⚠️ **AND THE TRANSPARENT MARGIN IN THE ATLAS IS LOAD-BEARING.** Under Order-Independent
Transparency — which this camera runs — `pbr.wgsl` hands the fragment to `oit_draw` and
DISCARDS it *before* the decal's own edge-fade alpha is applied, so the fade that normally stops
a decal printing on distant geometry never runs. What keeps the digits on the tube is that a
fragment which misses it lands in margin.
The glyphs are baked from the menus' pixel font (`make_menu_font.py`) by
`client/scripts/make_digit_atlas.py`, one 9-texel file each. Twelve immutable materials and a handle swap,
never a material write: `Assets::get_mut` rebuilds a bind group, and that would be up to
sixty-three of them a frame for a readout that changes a few times a second.
⚠️ The red bed **holds** before it drains — a bar that starts closing on the frame it opened
shows a fifth of a bar for a third of a second, which neither a capture nor an eye catches.

⚠️ **THE VESSEL IS THE SAME TORUS AS ITS CONTENTS, AND IT WAS TWO FOR A WHILE.** The glass was
its own slightly fatter mesh — a `StandardMaterial` with `specular_transmission`/`ior`/
`thickness`, real refraction, the shape the reference art is drawn in. It does not survive the
size a feet ring actually occupies: a twenty-pixel stroke seen nearly edge-on, where two
concentric tori read as **two rings stacked on one body** rather than as liquid in a vessel
(reported from play in exactly those words). And the shell ATE the readout it was decorating —
alpha-blended over the pool it greyed it down, so a fighter at FULL health, the case with the
most green to show, drew as a bare grey ring. The two failures its own comment had recorded
(transmit everything and the empty half vanishes; tint it enough to see and the full half goes
grey) were never a narrow band to be threaded; they were the shape being wrong. `feet_ring.wgsl`
draws the empty part of the tube as empty glass instead of `discard`ing it, so vessel and
contents cannot separate — and a test asserts there is no second mesh, because re-adding one is
re-adding the bug.
⚠️ **It also fixed a corpse wearing a health bar.** `drive_rings` hides a ring at `hp == 0`, and
the shell carried no `CombatantRing`, so the hiding never reached it: every downed body kept an
empty ring at its feet for the rest of the fight. **A second entity beside the one a system
drives is a second entity that system does not drive.**

⚠️ **THE METER ROLLS; IT DOES NOT SNAP** (EarthBound's). The shown level counts toward the
real one and the DIGITS read the shown level, so the number and the liquid can never disagree
about how far through a hit they are. A second blow part-way through only moves the target, so
the meter carries on from where it had got to rather than restarting.

⚠️ **AND THE WAVES RUN THE WAY THE LEVEL IS GOING, ONLY WHILE IT IS GOING.** An ambient swell
was built first and did not land: a sine travelling round a stroke twenty pixels thick, on
textured ground, in perspective, is not liquid — it is a bar that will not hold still. The
ripple's amplitude IS the flow, so a settled bar is perfectly flat, and its phase runs in the
axis the pool drains along, so a crest travels toward the empty end while draining and back
toward full while filling.
A **Barrier** is not on the ring: its plates stand in front of the feet (`threats::drive_worn_plates`).
**The rings and the wheel are drawn in the sprites' own texels** (`DG-82`, `ring_texel.wesl`): 32 to
a world unit, an ink outline, five flat tones a colour, lit from the upper left, the wheel in the
menus' timber and brass. Never put a smooth gradient on one. The fighter's NAME sits inside the circle in its own side's colour.
⚠️ **AND THE RING FOLLOWS THE BODY.** The lunge, recoil and shake are written onto the sprite
BILLBOARD and the ring is its SIBLING, so a hero that stepped forward to swing left its health
bar behind it. `ring_follows_body` copies the sprite's own horizontal offset rather than
re-deriving the motion; the digits and the command wheel both anchor on the RING.

**AND WHAT YOU HAVE BANKED IS A SECOND RING, INSIDE THE FIRST.** The class RESOURCE — a
Hunter's Adrenaline, a Psyker's held Focus — is the number a player of that class watches
between turns, and it had nowhere: Adrenaline existed only as a figure greying out menu rows,
Focus only as indented entries on a page that is not on screen during anybody else's turn. A
thinner hoop lies INSIDE the health ring and fills from the same arc
([`battle_rings.rs`](../../client/crates/meld-client/src/battle_rings.rs) + `resource_ring.wgsl`).
⚠️ **Inside, because outside is full**: the health tube reaches 0.915 and the command wheel's
inner wall stands at 0.941, and the hole in the middle is the only ground left — which is the
right place anyway, since the resource matters most on the hero being asked for an order, which
is exactly when the wheel is open around it.
⚠️ **IT IS CHARGE, NOT LIQUID.** Health is a pool with a surface, a bed and waves; this has no
surface, flickers harder the more of it there is, and runs a light round itself at capacity.
Drawn in the same language two concentric tori read as **two rings stacked on one body**, which
is the exact reading the health ring's own glass shell was deleted for — so the gap between them
is wider than the hoop itself and the hoop is under 70% of the tube's thickness, both asserted at
COMPILE TIME beside the constants rather than in a test, and the MESH is built from those
constants instead of repeating them.
⚠️ **AND IT IS THE FRONT ARC ONLY, WHICH ONLY A RENDER COULD HAVE SHOWN.** The hoop is 0.98
across with a hero standing in the middle of it, so about the front HALF is ever on screen and a
robed class hides the rest outright — run a 0..1 level round the whole circle and half its range
lands where nothing can be seen. Measured: a Psyker holding two of four slots drew exactly like
one holding none, and a Hunter at 75 exactly like one at 100, which is the difference between
affording Frenzy (80) and not. **Both fill directions were tried and both failed the same way**,
which is the tell that the direction was never the problem. The tube's rear is DISCARDED (it was
never on screen, so this costs nothing) and the whole range is laid across the arc that is
actually visible, ending at the two points where the projected ellipse is widest — picked as the
WORST case, the robe, so it is fully visible for every class rather than for most of them. The
body standing inside completes the circle for the eye. ⚠️ The health ring keeps its full sweep
and does not want this: its interesting end is already at the front, and a pool needs a vessel
that goes all the way round to drain into.
⚠️ **AND THE RESOURCE IS READ OFF THE WIRE, NEVER OFF A CLASS NAME.** `resource_of` asks for
`adrenaline_max:` and `focus_slots:`, which only a fighter that HAS the thing ever sends, so a
class that gains a resource gets a hoop the day the server sends one; `match class {…}` is the
hand-written list of ability keys this repo has deleted twice, wearing a different hat. **Focus
carries division notches and Adrenaline does not** — slots are whole things and "two of four
held" is countable, while Adrenaline banks 25 a swing against costs of 30/35/40/80, so a grid at
any granularity would make three notches read as *affordable* and buy nothing.
⚠️ **ONE FOLLOW SYSTEM, REGISTERED PER HOOP** (`AtTheFeetOf`), because a ring a system does not
drive is a ring that stays behind when the body lunges and hangs over it when it falls — the
glass shell's bug, one hoop in. Whether the hoop is drawn at all is ONE predicate
(`resource_shown`), so it can be asserted instead of buried in a system nothing can build a
`World` for.
⚠️ `MELD_BATTLE=1` puts the Hunter in the ACTIVE slot deliberately: the hard case is the wheel
open around the same body, and with an Explorer there it was unreachable in a capture.
`mock_resource` banks it in swings and spends it in one, since a still frame cannot show a bar
filling.

## The order wheel

**THE WHEEL IS LAID OUT ON THE ARENA, NOT ON A LIST.** It lies on the ground the fight is
happening on, so its bearings mean something: the enemies are north of every hero and the way
out is south. **FLEE takes the south wedge**, **ATTACK and SKILL the two facing the enemy
line**, **ITEM and DEFEND the flanks** — both are things you do to yourself and neither has a
direction. A player who has understood the arena has already understood the menu, and the
tests assert it by BEARING rather than by array index.

⚠️ **THE WHEEL IS CENTRED ON THE BODY, AND THE CAMERA PAID FOR IT.** Setting it back keeps the
near wedge on screen and costs the only thing the shape is for — the hero stops being INSIDE
its own menu. `battle_camera` aims nearer the party (`z = 0.4`, was `-1.6`) so the formation
lifts off the bottom edge and a centred ground wheel fits. ⚠️ Its inner wall must also clear
the health band's outer one (`W_IN × 0.7 × scale > 0.907`) or the wheel is drawn over the bar
it grew out of — at the first scale that left the ring as a green thread under a dark plate.
Nesting it INSIDE the ring the way the reference art does is impossible here: that caps an
inner wheel at ~73px of screen radius for five words.

**THE RING HAS A HOLE IN IT, AND THE HOLE FACES THE ENEMY.** It carries one more sector than it
has verbs and the spare one is centred on the FAR arc, so nothing stands between the hero and
the creatures it is being pointed at. ⚠️ The first cut put the hole on the NEAR arc and that was
backwards twice over: the near arc is the half you look THROUGH to read the fight, and it is
where the wheel is widest on screen, so it is at once the worst place to spend on nothing and
the best place to put buttons. ⚠️ **And the hole is what lets every bearing rule hold at once** —
with it at the front, FLEE could not also be due south and the rules genuinely fought; with it
at the back the sector opposite is due south, so **Flee is south, Attack and Skill flank the
hole facing the enemy line, and Item and Defend take the flanks**. A layout in which every
stated rule is satisfiable is the tell that the hole is on the right side.
⚠️ **TWO ORIGINS MEET IN `slot_turns` AND THEY ARE HALF A TURN APART**: sectors are numbered
from the GAP (far arc) while `wheel_point` measures from the NEAR arc. Forgetting the half turn
put FLEE exactly in the hole — the one sector nothing is drawn in.
⚠️ **THE DISC MUST NOT CAST A SHADOW.** The mesh is a full circle and the wedges are cut out in
the fragment stage — but a shadow is rasterised from the GEOMETRY, not from what the shader kept,
so the sun threw a solid disc on the ground and everything the material discards (the hub the
hero stands in, the seams, the gap) came back as a dark ellipse underneath. Reported as the
missing spot "not being transparent", which is exactly what it was: transparent, over its own
shadow. `NotShadowCaster`.

**AND THE WEDGES CARRY ICONS, NOT WORDS.** A sector seen in perspective is a different shape at
every bearing and every camera distance, and a six-character word is the thing that will not fit
the narrow ones — DEFEND ran over the hero standing beside the wheel, and each attempt to make
it fit was a smaller word in a shape that was still wrong. An icon is one glyph: it fits any
sector at any zoom by construction. What the highlighted verb IS is said once, in full, in the
CAPTION above the wheel, where there is room for a sentence.
⚠️ **AND THE ICON STEPS IN SIZE; IT DOES NOT SLIDE.** Fitted to its sector every frame, it grew and
shrank under the player's hand (*"when I scale out or scale in with the camera, the text
moves"*). Its pixels are the wheel's own, rounded down to whole screen pixels (`icon_texel`). The
five are cells on the menus' item sheet (`order_*` in `make_menu_art.py`). Perspective squashes the
far wedges, so lay a long picture along its wedge; `every_icon_fits_its_wedge` fails if one hangs
over.

⚠️ **AND THE WHEEL IS SMALL, BECAUSE A BIG ONE READS AS UNCENTRED.** A thicker band was asked
for; the only way to get one is to shrink the hole and grow the wheel, since `W_OUT` is already
at the disc's own edge and the hole is pinned by the health ring beneath it. Grown that way
(`W_IN` 0.46, scale 2.95) the band really is ~28% thicker and the outer wall lands 2.00 world
units out against heroes standing 2.7 apart — reported at once as *"the circle is TOO huge
now"*, and it also made the sectors so large that an icon at a sector's true centre read as
lost in it rather than centred on it. **The band is squeezed between the health ring's outer
wall at 0.915 and the next hero at 2.7, and only the OUTER wall can move** — so every unit the
wheel comes in is a unit off the button's depth. At scale 2.40 / `W_IN` 0.56 the inner wall is
0.941 (clear by 0.026, the tightest number here) and the band is 0.689: a calm wheel that sits
well clear of the bodies either side, bought with ~16% of the button's thickness.

⚠️ **AND THE WORD IS SIZED AND PLACED BY THE WEDGE, NOT BY A CONSTANT.** The wheel lies on the
GROUND, so its five sectors are five different shapes on screen — the near and far ones face the
camera, the side ones are nearly edge-on at a fraction of the width. Three consequences, all of
them things a fixed layout got wrong: a fixed word size that is comfortable on the near wedge is
wider than the whole sector on a side one (**DEFEND ran off its wedge and over the hero standing
beside it**); the hit box must be clamped UP to stay clickable while the word is fitted DOWN to
the sector, so the two are sized by different rules on purpose; and the band's radial midpoint
is NOT its midpoint on screen, because perspective widens the half nearer the camera's line of
sight through the hub — so `label_radius` is weighted toward the outer wall, which is what
*"all the action items are off centre"* actually was. The tilt cap matters for the same reason a
sector is not a rectangle: its far corners are the first thing a rotated word runs out of.
Every line carries a `TextShadow`, because the face beneath is dark GROUND seen in perspective
with grass, a sprite and a health ring showing through — a thin unshadowed word on that reads as
scratched into the dirt rather than printed on a face.

⚠️ **A TILE IS A WEDGE, NOT A PLATE ON ONE.** The wedge is the button's face — the UI carries
only an icon, a word and a hit box, and both the cursor and the hover are drawn by the shader.
A rectangle lit on top of a sector is what made the tiles read as five plates parked near a
hero, which is the one thing the wheel exists not to be.
⚠️ **EVERY LABEL READS LEFT TO RIGHT.** They used to take a share of the arc's tangent so they
would "belong to the curve", damped and capped because following it fully stands the side
wedges on their ends. It was wrong at any strength: on a wheel you do not read round, you read
the wedge you are pointing at — and a tilted word is also the thing that leaves a sector through
its corners, so the whole class of overhang went with the tilt.

⚠️ **AND THE ARROWS ARE NOT A D-PAD ANY MORE.** The cross mapped `ArrowDown` to FLEE and
`ArrowRight` to DEFEND — the hazard `swallow_the_key_you_walked_in_on` exists to catch. ←/→
run the cursor round the wheel (it WRAPS; a wheel has no ends), Enter picks, every wedge
carries its own letter key, and **Flee is off the arrows entirely**. Auto-battle is its own corner chip, because it
is a decision about the FIGHT and the menu it used to sit in is gone between turns.

## Aiming and the arena

**AND AIMING HAPPENS IN THE ARENA, NOT IN A LIST.** There is no Target page any more. While
an order is in flight every body it may legally land on wears a **floating gem** over its own
head, in that order's own colour, and the one under the cursor burns brightest and spins —
so choosing who to hit is done by looking at the fight. The page it replaces was a column of
`Bog Stinger  31/48` rows, and every fact in it is already drawn on the body it belongs to:
the name under its own ring, the numbers inside it. It was a second, worse copy of the arena,
printed over the arena. ←/→ walk the line (↑/↓ too, since that page used to be a list), Enter
commits, and clicking a body has always worked.

**RED STRIKES, BLUE IS A SKILL, GREEN MENDS** (`battle_radial`'s `INTENT_*`) — the wedge that
chooses an order and the gem that aims it wear the SAME constants, so the menu teaches the
language and the arena speaks it. ⚠️ **An order's colour comes from the side it lands on, not
from its name**: the obvious reading is "a skill is blue", and that is wrong for the whole
mender roster, whose kit is skills aimed at allies. `intent_hue` asks `order_side`, which also
keeps it from becoming the hand-written list of ability keys this repo has twice deleted.
⚠️ **The gem is a MESH** (`hd2d::diamond_mesh`), and that is a revert: #83 swapped it for a
PixelLab billboard and it was asked for back by name. A faceted solid glints facet by facet as
it turns, which is the entire read of a gem, and a flat diamond on a camera-facing quad
presents the same silhouette from every angle however fast it spins. It is also what makes the
tint work — a mesh takes its hue off its own material instead of fighting the pixels already
painted on it.
⚠️ **AND A HERO IS A TARGET TOO.** The gem was spawned on creatures alone, which was invisible
while aiming was a list and would have been fatal without one: a heal, a barrier or a poured
potion would have had nothing to put a marker on. ⚠️ **It carries its OWN light rather than a
`NightLamp`** — every other carried light in the arena is night-scaled by
`illuminate_players`, which is right for a lantern and wrong for a readout: an orb that says
*this is what your blow lands on* cannot go out because the sun is up. `highlight_target` is
its one writer, the same single-writer rule `animate_battle_actors` follows for a battle
sprite's emissive.
⚠️ `MELD_AIM=attack|skill|heal` is the fixture — aiming lives between two key presses and the
mockup resolves nothing, so the gems are otherwise unreachable in a capture. It runs in
**Update, not at startup**: `mock_battle_setup` only asks for `Screen::Battle` and
`enter_battle` resets the menu on the way in, so an order begun at startup is wiped before
anything draws — a fixture that silently does nothing, which is what `MELD_GEAR_TIER` and `MELD_WIN`
were too ([`screenshots-and-flags.md`](screenshots-and-flags.md), [`performance.md`](performance.md)).

**AND THE ARENA BUILDS OUT FROM THE CENTRE.** `x = (i - (n-1)/2) * 2.7` at every party size —
the retired HUD row spawned four slots and filled the empty ones with flex-grow spacers, so
two heroes bunched against the LEFT edge with a hole on the right, which reads as a missing
panel rather than as a smaller party.

**A number belongs to the combatant it landed on — anchor to the ACTOR, never to a role.**
`render_hit_fx` used to place a floating number by identity: `monster_combatant` (which is
only ever `enemies.first()`) drew top-centre and everything else fell through a
`your_ids.position(…).unwrap_or(0)`, so every enemy past the first — and every joined ally —
printed its damage over **hero slot 0's cell**. Packs are standard and the deep rungs added a
wave of all-enemy abilities, so one Purging Light sprayed four numbers onto the first hero.
Every number is now projected over its own arena actor, the way `render_enemy_panel` hangs the
HP bars; the hero-cell path is a fallback and only for a hero we actually field. Numbers that
land together **stack** rather than overstriking, since a sweep resolves them onto one pixel.
The battle's timings and magnitudes live in one runtime-tunable place
([`feel.rs`](../../client/crates/meld-client/src/feel.rs) `BattleFeel`, `MELD_FEEL=` / `?feel=`) —
they are a *look*, so they stay client-side; authoritative pacing (`tick_ms`,
`gauge_fill_divisor`, `turn_timeout_ms`) is a *rule* and stays in `balance.toml`.

## The turn-order bar

**EVERYBODY CHARGES AT ONCE, AND NOW YOU CAN SEE IT** (`UX-13`,
[`turn_order.rs`](../../client/crates/meld-client/src/turn_order.rs)). A charging line across the
top of the arena: every combatant rides one shared track as its own south-facing sprite —
the SAME art the arena spawns, resolved the same way, since an icon that disagreed with the
body it stands for is worse than no icon — sliding left to right with its gauge, dragging a
sparkling charge line behind it. At the GO end an icon **bounces and glows** until the turn
is spent.

**FOUR RAILS AT MOST, EVER**: what you are fighting, your own party, everybody else's heroes
(a co-op merge fields sixteen across four parties — a rail each would be a stave, so every
ally shares one), and whoever is **charging faster than they should be** — braced, hastened,
or fresh off a catch-up. So "why is that one moving quicker" is answered by where it is
standing. The lane says SPEED, the colour says SIDE, and **a rail exists only when somebody is on it**
(`LaneSet`): the ally rail when somebody else's heroes are actually here, the FAST rail only
while somebody is actually braced, hastened or fresh off a catch-up. An ordinary solo fight
draws TWO.
⚠️ **The fast rail used to be permanent, and its own comment argued for that** — a rail that
appears when a fighter hops onto it resizes the panel at the moment the player is reading it.
That cost is real and is still paid; what it bought was worse. Most fights never have anybody
fast in them, so the permanent version was an empty line across the top of nearly every fight
— the same "no empty rail under a lane" rule below, applied to the one rail that was exempt
from it. ⚠️ Whether a fighter is fast is asked through `lane_of` and never by re-reading the
statuses, or the two copies drift into the worst shape available: a rail with nobody on it, or
a fighter sent to a rail that was never drawn.
⚠️ **The lane is written EVERY FRAME, never baked in at spawn**: a fighter hops rails
mid-fight the moment a guard goes up, and rebuilding the bar for that would tear the node
tree down on a state change the animator absorbs for free. The same goes for a PILE — every
fighter at a full gauge sits on the same pixel, so two heroes whose turns came up together
drew as one icon on the very bar whose point is that one turn arriving does not stop anybody
else's. `fan_pile` spreads them, which is a bounded lie (up to `PILE_GAP` per stacked body)
told only when the truth would be invisible.
⚠️ **NO EMPTY RAIL UNDER A LANE.** The first cut drew a faint full-width line per lane for
the charge lines to run along, which put four unfilled lines across the panel on top of the
filled ones and read from play as "the additional lines". A lane is legible from what is ON
it; the only full-height line left is the GO end, which is the finish rather than a lane.
⚠️ **And anything else that wants the top of the screen starts BELOW it**
(`turn_order::bar_bottom`), asked rather than hard-coded: the bar grows a rail when allies
join, so a constant would be right solo and wrong in every merge.
**There is no strip of ally health up there** (DG-58): every ally stands in the arena with a
health ring at its feet and an icon on this bar, and a second copy of both was clutter.

**A FAST FIGHTER BURNS**, and it is a SHADER — `turn_fire.wgsl`, a `UiMaterial`
(`turn_order::FireTrail`). A tongue of flame with a white-hot core on the sprite, licking
backwards down that fighter's own charge line in that line's own colour: an ally burns
blue-white, a creature red-white, so the colour still says whose it is.

⚠️ **FOUR CUTS OF THIS WERE BUILT OUT OF `Node`s FIRST AND ALL FOUR FAILED THE SAME WAY.** A
lightning bolt as one node per segment sized to bridge its neighbour (a jump became a wide
tall block — a torn paper ribbon); the same bolt as runs plus vertical joints (a clean
stepped arc that read as a square wave printed on the panel); a comet as stacked lozenges (a
smudge under the sprite); and forty ember particles per fighter (a row of dots). **A UI node
is an alpha-blended rounded rectangle**, and fire is made of two things a rectangle cannot
do: a colour that RAMPS through a gradient, and light that ADDS where it overlaps. A
`UiMaterial` does both — `specialize` sets the additive blend, so the icon underneath is
never occluded (`sprite_material`'s trap, recorded there three times). It also replaced ~47
CPU-moved nodes per fast fighter with ONE quad whose motion is a noise field scrolling inside
it.

⚠️ **Three things that shader got wrong first, all of them invisible to every test.** The
noise was sampled at four cells across a four-hundred-pixel quad, so the "fire" was an
airbrushed cone with no structure in it. The vertical falloff ran out to the quad's own edge,
so the flame was sliced off in straight lines — a searchlight in a box. And the nose and core
were sized in UV on a quad whose width IS the fighter's charge line (~30px at the start of
the track, ~600 at the GO end), so the head glow swelled twentyfold as a fighter charged;
both are in pixels now, off `UiVertexOutput::size`.

**AND THE BAR DRAWS ALL THREE.** A recoil is a **grey ball that arcs up from the bottom
right** — the direction the fighter was charging — peaks ON the body, which is where it
lands, and falls away to the bottom left until it is off the lane. It comes in almost
transparent, is nearly solid at the moment of impact, and fades out as it passes beyond. The
apex IS the hit: that is what makes it read as the top of a swing rather than as something
flying past at the body's height. ⚠️ **The beat is the whole effect**: a blow travelling at a
constant speed reads as something passing BY, and hitstop is what makes it read as something
landing. Its whole path lives in Rust — one parameter (`punch_u`) drives the
travel, the arc, the opacity and the icon's own jolt, so the ball cannot be somewhere its
fade or its impact disagree with — rather than in the shader,
so it can be tested and so the icon's own jolt runs off the same numbers — the body does not
move at all until the ball arrives, which the first cut got wrong by decaying the knock from
the moment the effect started, sending the icon flying before the thing that hit it got
there. The overshoot then decays to nothing so the icon settles exactly on the position its
real gauge says it has, and the punch starts on the wire status's RISING edge, so one knock
draws one hit however many ticks the status rides for. A held fighter is pressed up against a **little
wall** standing across its lane, and a staggered one has **purple neon raining down on it**,
shoving its icon into the lane's floor. Both come out of ONE `UiMaterial` with a `kind`
(`turn_state.wgsl`), the way `ability_fx` carries sixteen damage types — and **staggered
outranks held**, because being wide open is the news you act on.
⚠️ **A ring was the first cut and it looked like what it was**: the best a rounded rectangle
can do. A wall says *impeded* in a way a ring around a body cannot — the thing is trying to
go somewhere and cannot — and neon bearing down says *held open* rather than merely marked.
⚠️ **Two bugs that only a captured frame could show, both in the tail.** Its direction is
handed IN, because the ball follows an arc and a tail that assumed horizontal motion hangs
off the side of the curve — and `dir` arrives already in the shader's units, so scaling its x
by the aspect a second time skewed it back toward horizontal. Then the falloff used
`max(along, 0)`, which gives every pixel IN FRONT of the ball a distance of zero, i.e. full
tail brightness: the streak drew ahead of the ball on every frame, pointing the punch
backwards.
⚠️ **Everything in that shader is measured in QUAD HEIGHTS, not in uv** — except the ball,
which is sized against the ICON it is hitting. The quad's height changes with the arc's drop,
so a ball in quad-heights silently doubled the moment the arc was made taller. These quads
are several times wider than they are tall, so a radius in raw uv draws an ellipse the width
of the lane — the punch's first cut was a forty-pixel white blob with an eighty-pixel streak
that swallowed the icon and half the rail. `UiVertexOutput` carries the node's pixel `size`,
so the aspect never has to be passed in.
⚠️ **The state quads draw OVER the icons while the charge lines draw under them.** A line
through a sprite reads as a rendering fault; rain that only shows around a sprite's edges is
not pressing on anything. Additive, so it lights the body rather than covering it.
⚠️ **Every line is spawned before every icon**, in two passes — spawn order is draw order in
a UI hierarchy, so building each fighter's line and then its icon interleaved let a LATER
fighter's charge line draw over an EARLIER fighter's sprite.
⚠️ **And an effect drawn BEHIND a sprite has to be bigger than it.** The impact was first
drawn at exactly icon size, centred, behind 30px of opaque art: it fired on 198 frames and
was invisible in every capture. The fixture has the same trap one level up — seeding it on a
body that is also carrying a white-hot flame hides it just as completely.

⚠️ **The material is written every frame while a fighter is fast**, against
`UI REDRAWS ON CHANGE`: a flame that holds still is not a flame. It is one small uniform per
fast fighter, and the quad is `Display::None` for everybody else — most of the cast, most of
a fight. Before it, the only gauges on
screen were the four hero bars along the bottom edge and a 5px enemy bar gated behind the
TOP rung of the Hunter's Predator's Eye, so "who goes next, them or me" — the question a
player asks every second of a fight — had no answer for either side. ⚠️ **Getting to go does
not stop anybody else going, and this is where that becomes visible**: an icon sitting at the
GO end while five others keep sliding toward it IS the rule
(`one_hero_thinking_does_not_stop_the_fight`). ⚠️ It **rebuilds on the CAST and animates on
the clock** — folding the gauges into its redraw key would tear the node tree down ten times
a second, which is the exact cost `UI REDRAWS ON CHANGE` exists to avoid.

## The command menu and the results

**THE COMMAND MENU IS AN EVENT, NOT A FRAME.** `pick_active` hands back a hero only when that
hero's gauge is FULL and it has no order locked in; `None` hides the panel. It used to fall
back to "any un-ordered live hero", so the window was up for the whole fight asking a hero
with a quarter-full gauge what it would like to do in six seconds — and the one thing the
panel has to say, *somebody is waiting on you*, was never news. One predicate (`commandable`)
answers for the panel, TAB, the number keys and a tap on a party cell, so none of them can
offer a hero the panel would then refuse to draw.
⚠️ **`BattleData::ready` therefore had to stop being a latch.** It was set by
`battle.turn_ready` and cleared only when this client fired something — but a turn ends by
paths that send this client nothing at all (the 15 s auto-defend, a paralysis, a frenzy), so
a hero stayed "ready" forever. Harmless while the panel was always up; with the panel gated
on that set it would leave an unusable menu on screen for the rest of the fight. It is
re-derived from every `gauge_update` now, and a hero mid-round-trip sits in `acting` so the
panel does not flicker back over one that is already swinging.

**A FIGHT ALSO FINISHES ON ITS OWN SCREEN.** The tally drew over the arena and gated the walk
back out (`LootReport::gate_return`); the LEVEL-UP screens it earned did not — they were
registered on Overworld/City/Ended and *despawned on the way INTO* a fight, so a victory read
`tally → the world → LEVEL UP! over a world you are already walking around in`. The gate is
HANDED from one card to the other (`LevelUpQueue::gate_return`) rather than spent, so the
sequence is `tally → LEVEL UP! → the world` and all of it happens where the XP was earned.
The CL-1 **unlock banner deliberately does not come along**: a class unlock is ACCOUNT news
that merely landed during a fight, and a modal "you may now field a Resonant" over a
corpse-strewn arena is an interruption rather than a reward.
⚠️ **AND THE COMMAND MENU CAME BACK BETWEEN THE TWO CARDS.** It is hidden while the tally
is up, and the tally now goes DOWN before the stat screens play — so Attack/Flee reappeared
under them, clickable, in a fight that was over. Worse, the stat screen's own footer reads
`[Space] next hero` and Space is exactly what `menu_keyboard` takes as ATTACK, so mashing
through the scroll queued an order per hero. `battle::results_showing` is the one predicate
both the keyboard guard and `rebuild_command_menu`'s `show` ask; hiding the WINDOW is also
what stops the click path, since with no rows spawned there is no `Interaction` to press.
⚠️ **A ROOT WITH NO Z IS A ROOT THE BATTLE HUD DRAWS THROUGH.** Bevy orders separate UI roots
arbitrarily, and the battle HUD's nameplates are roots — moving the stat block into the arena
put the enemy names and their HP bars straight through the middle of "HP 52 → 62". Both cards
carry an explicit `GlobalZIndex` (opening 90, level-up 95, tally 100); on the overworld the
stat block had nothing to collide with, which is why it had never needed one.

## Opening cards

**AND IT IS A POP-UP, NOT A BUBBLE OVER SOMEBODY'S HEAD.** The first cut of the tell was a
head-height `Callout` on hero slot 0 — the same machinery a poison tick uses, in the corner
of the arena, at the one instant the eye is everywhere at once because the battle screen has
just arrived. That is the wrong LOUDNESS for the biggest swing a fight can hand you unasked:
`BattleOpening` draws a centred card instead (red ambush, green surprise). It is **one word
and nothing else**: a second line saying who moves first was read as clutter in play, and the
turn-order bar above it already shows it.
Deliberately not a `glass::scrim` and — measured by RENDERING it — deliberately **below the
pack**: at a third of the way down the card sat squarely over the creatures and their HP
bars, hiding the formation the grace beat exists for you to read. It lives exactly
`feel.opening_ttl` (2 s), which is that beat; `MELD_OPENING=ambush|surprise` is the fixture,
since the static mockup never receives a `battle.started` to raise it.

**AND THE GRACE BEAT SAYS WHAT IT IS.** `open_grace_ms` holds the whole arena still for two
seconds, and the ordinary opening drew no card at all — the deliberate pause was
indistinguishable from a hang (*"the whole screen is frozen and then it suddenly flickers and
starts"*). A **FIGHT!** card now fills it. ⚠️ The test that used to assert the opposite
("a card on the rolled case is a card on every fight, which is a card nobody reads") is
recorded in its replacement: the wallpaper risk is answered by LOUDNESS rather than silence —
AMBUSHED! and SURPRISE! are alarm-coloured because they cost or bought you a round, and
FIGHT! wears the ordinary title gold.
