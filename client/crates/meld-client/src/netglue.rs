//! Net glue: pump server messages into game state/screens, the demo driver,
//! the shared `despawn::<T>` helper, and the UI font install.
//! Extracted from `main.rs` during the module reorg.


use meld_client::net::{ClientCmd, CombatantView, ServerMsg};

use super::*;

pub(crate) fn despawn<T: Component>(mut commands: Commands, q: Query<Entity, With<T>>) {
    for e in &q {
        commands.entity(e).despawn();
    }
}

/// The bundled UI font — JetBrainsMono Nerd Font (OFL): a monospace text face with
/// Font-Awesome / Material-Design icons baked in at private-use codepoints, so the
/// HUD renders both Latin text and real icons instead of the ASCII-only default
/// (which drew `⚡`/`◆`/… as tofu boxes). See `assets/fonts/`.
///
/// The bundled symbol-capable UI face, compiled in. Module scope so a test can ask the same
/// bytes the game installs whether a glyph is really in there — a Nerd Font codepoint the
/// face happens not to carry draws as a tofu box, and nothing at runtime complains.
pub(crate) const UI_FONT_BYTES: &[u8] =
    include_bytes!("../assets/fonts/JetBrainsMonoNerdFont-Regular.ttf");

/// The family name the bundled face announces itself under (`name` id 16).
///
/// Nothing SELECTS by it — the face is installed as Bevy's default asset instead, see
/// below — but the test beside it pins which face these bytes actually are. That is worth
/// keeping precisely because selecting by name is the thing that went wrong: this face
/// carries two names (`JetBrainsMono NF` at id 1, `JetBrainsMono Nerd Font` at id 16) and
/// asking for the wrong one resolves to nothing at all, silently.
#[cfg(test)]
pub(crate) const UI_FONT_FAMILY: &str = "JetBrainsMono Nerd Font";

/// Install the bundled face AS BEVY'S DEFAULT FONT, by overwriting the default asset.
///
/// ⚠️ REPLACE THE DEFAULT; DO NOT RETRO-FIT A DIFFERENT ONE ONTO EVERY NODE. Bevy installs
/// its own face by inserting at `AssetId::default()` (`TextPlugin::build`), and every
/// `TextFont::default()` is `FontSource::Handle(Handle::default())` — the same id. So
/// putting our bytes there means every text node in the game is already pointing at us,
/// with no per-frame patching system and no call site threading a handle.
///
/// Doing it in `Startup` is load-bearing: `load_font_assets_into_font_collection` runs in
/// `PostUpdate` and registers each asset id ONCE, so replacing the bytes before that first
/// run is what makes the collection register OURS. Replace them later and the id is already
/// marked loaded, so the collection keeps serving the old face.
///
/// ⚠️ WHAT THIS REPLACES, AND WHY THAT FAILED. The old code added a SECOND font asset and
/// ran a system every frame rewriting `TextFont::font` to point at it. Neither addressing
/// mode landed: `FontSource::Handle` resolves through an `asset_id:` alias, and
/// `FontSource::Family` needs the face's TYPOGRAPHIC name (id 16, `JetBrainsMono Nerd
/// Font`) rather than its family name (id 1, `JetBrainsMono NF`) — I tried both and both
/// still fell back. Bevy's fallback is `FiraMono-subset.ttf`, which carries Latin and
/// nothing else, so the words rendered in a monospace face that looked near enough to ours
/// while EVERY non-ASCII codepoint drew as tofu — the icons, and an em dash too.
///
/// That last detail is the one worth keeping: the bug read as "the icons are broken", so it
/// looked like an icon-table problem. It was never about icons. The font was simply not the
/// font, and a plain em dash in the tutorial text was showing it the whole time.
pub(crate) fn load_ui_font(mut fonts: ResMut<Assets<Font>>) {
    let _ = fonts.insert(
        bevy::asset::AssetId::<Font>::default(),
        Font::from_bytes(UI_FONT_BYTES.to_vec()),
    );
}

// --------------------------------------------------------------- net pump --

/// Drain server messages every frame, update resources, drive transitions.
#[allow(clippy::too_many_arguments)]
/// Where a payout came FROM and where it is going, for `UX-26`'s motes.
///
/// The source is whatever is in REACH — which is what a harvest, a chest and a pickup all
/// have in common, and is already the one predicate the interact prompt asks. Loot lying on
/// the ground has nothing in reach to have come from, so it falls back to the player's own
/// feet rather than inventing a source: a burst thrown from the wrong place is worse than
/// one thrown from under you.
fn payout_path(world: &Overworld, session: &Session) -> Option<(Vec3, Vec3)> {
    let me = world.entities.get(&session.player_id)?;
    let to = Vec3::new(me.x, crate::world_render::terrain_height(me.x, me.y) + 1.1, me.y);
    let from = match crate::overworld::interact_target(world, session) {
        Some(crate::overworld::Interact::Harvest { entity_id, .. })
        | Some(crate::overworld::Interact::OpenChest { entity_id, .. }) => world
            .entities
            .get(&entity_id)
            .map(|e| Vec3::new(e.x, crate::world_render::terrain_height(e.x, e.y) + 0.4, e.y))
            .unwrap_or(to),
        _ => to,
    };
    Some((from, to))
}

pub(crate) fn pump_net(
    net: NonSend<NetRes>,
    mut session: ResMut<Session>,
    mut world: ResMut<Overworld>,
    mut battle: ResMut<BattleData>,
    mut end: ResMut<EndInfo>,
    mut menu: ResMut<BattleMenu>,
    mut hitfx: ResMut<HitFx>,
    mut inv: ResMut<InventoryData>,
    mut prog: ResMut<ProgressData>,
    mut lobby: ResMut<LobbyData>,
    mut backpack: ResMut<RunBackpack>,
    // Grouped as one tuple param to stay within Bevy's 16-param system limit.
    mut world_res: (
        ResMut<WorldPath>,
        ResMut<WorldFrame>,
        ResMut<Terrain>,
        ResMut<LootReport>,
        ResMut<PerksRes>,
        ResMut<AccountHeroNames>,
        ResMut<LoadoutData>,
        ResMut<RunGearData>,
        ResMut<WorldWeb>,
        ResMut<crate::world_render::DungeonSceneRes>,
        ResMut<VanguardBoardData>,
        ResMut<ShopData>,
        ResMut<Notice>,
        Res<Time>,
        ResMut<CraftData>,
        // Nested so the tuple stays inside Bevy's 16-element system-param limit.
        (
            ResMut<crate::overworld::ExploredMap>,
            ResMut<crate::overworld::StationUi>,
            ResMut<crate::smithy::Work>,
            ResMut<HarvestPops>,
            ResMut<HuntBoardData>,
            ResMut<BountyData>,
            ResMut<crate::ShiftTell>,
            ResMut<crate::battle_fx::BattleFx>,
            ResMut<crate::battle::BattleOpening>,
            ResMut<crate::screens::Descent>,
            ResMut<crate::world_render::Sky>,
            ResMut<WorldListData>,
            ResMut<crate::world_fx::WorldFx>,
            (ResMut<crate::sound::Ears>, ResMut<crate::sfx::Sfx>, Res<crate::feel::BattleFeel>, ResMut<crate::quips::Quips>),
            ResMut<crate::library::BestiaryData>,
        ),
    ),
    mut roster: ResMut<PartyRoster>,
    mut announce: Announce,
    state: Res<State<Screen>>,
    mut next: ResMut<NextState<Screen>>,
) {
    let (world_path, world_frame, terrain, report, perks, hero_names, loadouts, run_gear, world_web, dungeon_scene, vanguard, shop, notice, clock, craft, (explored, station, heat, pops, hunts, bounties, tell, battle_fx, opening_card, descent, sky, world_list, world_fx, (ears, sfx, feel, quips), bestiary)) = &mut world_res;
    net.0.poll();
    while let Some(msg) = net.0.try_recv() {
        crate::sound::heard(&msg, &battle, craft, clock.elapsed_secs_f64(), feel.other_hand, ears, sfx);
        match msg {
            ServerMsg::Backpack { items, chits, gear } => {
                backpack.items = items;
                backpack.chits = chits;
                backpack.gear = gear;
            }
            ServerMsg::Pouches { pouches, capacity } => {
                backpack.pouches = pouches;
                backpack.pouch_capacity = capacity;
            }
            ServerMsg::Party { heroes, synergies, combos, abilities, ability_costs, ability_knocks, cut_off } => {
                session.can_disarm = heroes.iter().any(|h| h.class_key == "shifter" && h.hp > 0);
                roster.heroes = heroes;
                // A party message with an empty roster is a formation/rename echo;
                // don't let it wipe the depth lines the full roster carried.
                if !synergies.is_empty() || !combos.is_empty() || !roster.heroes.is_empty() {
                    roster.synergies = synergies;
                    roster.combos = combos;
                }
                // Same rule for the same reason: a formation/rename echo carries no
                // ability table, and dropping it would blank every tooltip mid-run.
                if !abilities.is_empty() {
                    roster.ability_effects = abilities.into_iter().collect();
                    roster.ability_costs = ability_costs.into_iter().collect();
                    roster.ability_knocks = ability_knocks.into_iter().collect();
                    roster.cut_off = cut_off;
                }
            }
            ServerMsg::Perks { perks: p } => perks.0 = p,
            ServerMsg::Worn(w) => announce.wardrobe.0 = w,
            ServerMsg::Tactics(t) => announce.auto.told(t),
            ServerMsg::Supplies(s) => roster.supplies = s,
            ServerMsg::OnboardingStatus { town_seen, run_seen, lessons } => {
                *announce.coach = crate::delve_coach::DelveCoach::recalling(&lessons);
                announce.tutorial.loaded = true;
                announce.tutorial.town_seen = town_seen;
                announce.tutorial.run_seen = run_seen;
            }
            ServerMsg::Unlocked { newly, owned, party_slots, banner, deepest_ever } => {
                // `owned` is the server's full set every time, so this is a
                // replace, never a merge.
                roster.locked = crate::overlays::locked_roster_lines(&owned);
                roster.party_slots = party_slots;
                announce.unlocks.owned = owned;
                announce.unlocks.party_slots = party_slots;
                craft.classes = crate::city::fieldable_classes(&announce.unlocks);
                announce.unlocks.loaded = true;
                announce.unlocks.deepest_ever = deepest_ever;
                if banner {
                    announce.unlocks.pending.extend(newly);
                }
            }
            ServerMsg::HeroJoins(j) => {
                let slot = j.slot.max(0) as usize;
                if session.party.len() <= slot {
                    session.party.resize(slot + 1, "explorer".to_string());
                }
                session.party[slot] = j.class_key;
                if j.path.is_empty() {
                    if let Some(id) = battle.your_ids.get(slot) {
                        hitfx.callouts.push(Callout {
                            combatant_id: id.clone(),
                            text: j.says,
                            age: 0.0,
                            ttl: j.says_ms as f32 / 1000.0 + 1.0,
                            flashing: false,
                        });
                    }
                    continue;
                }
                announce.joining.0 = Some(crate::joining::Newcomer {
                    slot,
                    name: j.name,
                    says: j.says,
                    path: j.path.iter().map(|p| Vec2::new(p.x as f32, p.y as f32)).collect(),
                    walk: j.walk_ms as f32 / 1000.0,
                    says_for: j.says_ms as f32 / 1000.0,
                    t: 0.0,
                    in_line: false,
                });
            }
            ServerMsg::LevelUp { new_run_level, heroes, .. } => {
                // Enqueue each leveled hero for the old-school stat screen.
                if announce.watching.name.is_none() {
                    announce.levelup.run_level = new_run_level;
                    announce.levelup.pending.extend(heroes);
                }
            }
            ServerMsg::WorldPath { points } => {
                world_path.points = points.iter().map(|(x, y)| (*x as f32, *y as f32)).collect();
                world_path.drawn = false;
            }
            ServerMsg::WorldWeb { edges } => {
                world_web.edges = edges
                    .iter()
                    .map(|((ax, ay), (bx, by))| ((*ax as f32, *ay as f32), (*bx as f32, *by as f32)))
                    .collect();
                world_web.drawn = false;
            }
            ServerMsg::TerrainSection { section } => {
                // A streamed section extends the clear-path trail (initial-chain
                // sections carry no path — that already rode run.started).
                if !section.path.is_empty() {
                    for (x, y) in &section.path {
                        world_path.points.push((*x as f32, *y as f32));
                    }
                    world_path.drawn = false;
                }
                // Streamed sections carry their own authored mountains, keyed by section so
                // the ground shader + entity Y raise them as the player walks out — and so
                // a RE-sent section (how a Shift retiles the ground) replaces its own
                // mountains rather than growing a second one beside each of the first.
                crate::world_render::set_section_peaks(section.index, &section.peaks);
                crate::world_render::set_section_ridges(section.index, &section.ridges);
                // …and its STRAITS (WG-7 continents), keyed the same way and for the same
                // reason. ⚠️ A Shift does NOT re-cut the coastline (a continent does not
                // wander), so the server re-sends a retiled section's straits unchanged —
                // if it ever stops, this drops a sea it is still colliding against.
                crate::world_render::set_section_straits(section.index, &section.straits);
                // …and the SPANS carrying the trail over one. `run.started` only ever holds
                // the initial chain's, so without this every bridge past section 7 was a
                // crossing the client did not know existed — open water underfoot, walked
                // over because the SERVER's `is_land` says the span is there.
                crate::world_render::set_section_bridges(section.index, &section.bridges);
                crate::world_render::set_section_lobes(section.index, &section.lobes);
                crate::world_render::set_section_water(
                    section.index,
                    &section.basins,
                    &section.rivers,
                );
                terrain.sections.insert(section.index, section);
            }
            ServerMsg::DungeonScene { active, theme, look, floor, width, height, delve, place } => {
                // Before the snapshot that follows is stood on the ground.
                crate::world_render::set_ground_flat(active && delve);
                // DG-6b: flip the client-only dungeon re-skin. Mark dirty only on a real
                // change so the enclosure builder rebuilds on descent / floor-change /
                // exit, not every message.
                let changed = dungeon_scene.active != active
                    || dungeon_scene.theme != theme
                    || dungeon_scene.floor != floor
                    || dungeon_scene.width != width
                    || dungeon_scene.height != height
                    || dungeon_scene.delve != delve;
                dungeon_scene.active = active;
                dungeon_scene.theme = theme;
                dungeon_scene.look = crate::flags::look_flag().filter(|_| delve).unwrap_or(look);
                dungeon_scene.floor = floor;
                dungeon_scene.width = width;
                dungeon_scene.height = height;
                dungeon_scene.delve = delve;
                dungeon_scene.place = place;
                dungeon_scene.dirty |= changed;
                if changed {
                    dungeon_scene.stair_ask = None;
                }
            }
            ServerMsg::FloorGoal(g) => {
                let any = g.boss_beaten.is_some()
                    || g.reach_level.is_some()
                    || g.time_limit_ms.is_some()
                    || g.survive_ms.is_some()
                    || g.elites_left.is_some()
                    || g.shop;
                if dungeon_scene.goal.as_ref().is_some_and(|old| old.floor != g.floor) {
                    dungeon_scene.shop = None;
                }
                dungeon_scene.goal = any.then(|| crate::flags::goal_flag().unwrap_or(g));
            }
            ServerMsg::DelveShop(s) => {
                if s.keeper == meld_proto::keepers::Keeper::Vault.wire() {
                    net.0.fetch_inventory();
                }
                dungeon_scene.shop = Some(s);
            }
            ServerMsg::StairAsk(a) => dungeon_scene.stair_ask = Some(a),
            ServerMsg::WorldFrame { x_min, x_max, lateral, west_return_border, radial_arc_degrees, seams } => {
                world_frame.have = true;
                world_frame.x_min = x_min as f32;
                world_frame.x_max = x_max as f32;
                world_frame.lateral = lateral as f32;
                world_frame.west_return_border = west_return_border as f32;
                world_frame.radial_arc_degrees = radial_arc_degrees as f32;
                world_frame.seams = seams;
            }
            ServerMsg::Connected { player_id } => {
                session.player_id = player_id;
                // Post-auth home is the hub city (The Last City). From there the player
                // steps through the gate to dive (solo or co-op). This is what
                // makes the city the always-there base of the extract-or-die loop.
                session.status = "arrived in The Last City".to_string();
                net.0.send(ClientCmd::StairMode { ask: crate::delve_coach::someone_to_teach() });
                if *state.get() == Screen::Join {
                    next.set(Screen::City);
                }
            }
            ServerMsg::RunStarted {
                terrain_off,
                peaks,
                ridges,
                bridges,
                straits,
                world_seed,
                lobes,
                basins,
                rivers,
                regions,
                tutorial,
                sky: world_sky,
                world_tick,
                conditions,
            } => {
                session.conditions_on = conditions;
                dungeon_scene.leave_delve();
                // Seed this run's terrain BEFORE the ground/entities render, so the shader
                // + every entity Y grow the same per-run-varied hills (no "same hill by the
                // hub every run").
                crate::world_render::set_terrain_offset(terrain_off.0, terrain_off.1);
                end.worn.clear();
                // Replace any prior run's mountains with this run's authored peaks (the
                // initial-chain sections' peaks all ride here on run.started).
                crate::world_render::set_peaks(peaks);
                // …and the RANGES this world grew. Before the first frame, because the ground
                // shader draws them and `terrain_height` stands every entity on them.
                crate::world_render::set_ridges(ridges);
                // …and the SPANS carrying the trail over a strait.
                crate::world_render::set_bridges(bridges);
                // …and this world's CONTINENTS (WG-7): the straits its ground shader ramps a
                // beach over and its prop placement culls against. The initial chain's all
                // ride here, as the peaks do.
                crate::world_render::set_straits(straits);
                // …and remember which WORLD this is, so the player can read and share its
                // name (CANON D19). Taken from the server rather than from whatever we
                // asked for — see `RunStarted::world_seed`.
                crate::world_render::set_world_seed(world_seed);
                // …and HOW this world is partitioned. The ground shader derives every
                // fragment's cell from this, so it has to land before the first frame.
                crate::world_render::set_regions(regions);
                // …and THE SKY (FS-5). Its constants and the world clock they are read
                // against, so this client derives the same hour and the same storm as
                // everyone else standing in this world instead of animating its own.
                // Absent only from a server too old to say, and there the local sky
                // keeps running: a world with no clock still has to look like something.
                match world_sky {
                    Some(s) => sky.adopt(s, world_seed, world_tick),
                    None => sky.forget_world(),
                }
                crate::world_render::set_lobes(lobes);
                crate::world_render::set_water(basins, rivers);
                // Fresh dive: drop any terrain from the previous run before the new
                // section stream arrives (server sends them right after this).
                terrain.sections.clear();
                // Which hunts are taken, for the goal line.
                net.0.fetch_hunts();
                // A new dive is a blank map: the previous run's walk belonged to a
                // world that no longer exists (instances are discarded on close).
                explored.forget();
                // The dive can start from the City (solo, via the gate) or
                // the Lobby (co-op).
                // …or from `Descending`, the screen that covers the wait while the server
                // builds the world. Leaving it OUT of this match would strand a diver on the
                // transition screen forever, which is a worse failure than the one it fixes.
                if matches!(*state.get(), Screen::City | Screen::Lobby | Screen::Descending)
                    && !crate::flags::descend_preview_flag()
                {
                    next.set(Screen::Overworld);
                }
                // Arm the first-dive briefing only once the server has actually
                // confirmed the run — never at the Dive button press, since the
                // server hasn't ruled yet at that point. Optimistic ack: mark it
                // seen and send the C2S now rather than waiting on dismiss, so a
                // disconnect mid-briefing doesn't re-show it every reconnect.
                if announce.tutorial.loaded && !announce.tutorial.run_seen && announce.watching.name.is_none() {
                    announce.tutorial.run_seen = true;
                    net.0.send(ClientCmd::OnboardingRunSeen);
                    announce.tutorial.show_run_popup = true;
                }
                // Arm the guided walkthrough from the SERVER's answer about the world we
                // actually landed in — never from our own [T] keypress. The old intent flag
                // was cleared only when a dive started, so a T-press whose `enter_maze` was
                // refused stayed armed and put a walkthrough over the player's next,
                // randomized dive. And the world's tutorial-ness was never the caller's to
                // decide: the flag is set when a world is CREATED, so a normal dive that
                // joins a live tutorial world IS a tutorial run whatever it asked for, and
                // a `[T]` dive into a world that already exists is not one.
                announce.tutorial_run.guided = tutorial;
                announce.tutorial_run.fought = false;
                if tutorial {
                    announce.tutorial_run.step = Some(TutorialStep::Harvest);
                    announce.tutorial_run.harvested = false;
                    announce.tutorial_run.chest_opened = false;
                    announce.tutorial_run.battle_intro = None;
                    announce.tutorial_run.chest_explain = false;
                    announce.tutorial_run.chest_explained = false;
                } else {
                    announce.tutorial_run.step = None;
                }
            }
            ServerMsg::LobbyState { code, host, members, invited, seed, dungeon_mode, delve, conditions, conditions_open } => {
                lobby.conditions = conditions;
                lobby.conditions_open = conditions_open;
                lobby.in_lobby = true;
                lobby.refused.clear();
                lobby.code = code;
                lobby.seed = seed;
                lobby.dungeon_mode = dungeon_mode;
                lobby.delve = delve;
                lobby.my_ready = members
                    .iter()
                    .find(|m| m.id == session.player_id)
                    .is_some_and(|m| m.ready);
                lobby.invitations.clear();
                lobby.invited = invited;
                lobby.host = host;
                lobby.members = members;
            }
            ServerMsg::LobbyInvited(i) => {
                lobby.invitations.retain(|old| old.code != i.code);
                lobby.invitations.push(i);
            }
            ServerMsg::LobbyUninvited { code } => lobby.invitations.retain(|i| i.code != code),
            ServerMsg::LobbyDeclined { username } => {
                lobby.news = Some((format!("{username} said no."), clock.elapsed_secs_f64()));
            }
            // FS-5 — the world clock, restated. A SNAP, not a nudge: both sides hold the
            // same integer, so there is nothing to reconcile, and a client that stalled
            // has to catch up rather than converge slowly on a time already gone by.
            ServerMsg::SkyTick { tick } => sky.sync(tick),
            ServerMsg::LobbyClosed { kicked } => {
                lobby.forget_group();
                if kicked {
                    let said = "The leader put you out of the group.".to_string();
                    lobby.news = Some((said, clock.elapsed_secs_f64()));
                }
            }
            ServerMsg::Watching { player_id, username } => {
                announce.watching.name = Some(username);
                announce.watching.my_heroes = std::mem::take(&mut roster.heroes);
                session.player_id = player_id;
            }
            ServerMsg::WatchingEnded { player_id, why } => {
                session.player_id = player_id;
                notice.say(announce.watching.farewell(&why), clock.elapsed_secs_f64());
                announce.watching.name = None;
                roster.heroes = std::mem::take(&mut announce.watching.my_heroes);
                *backpack = RunBackpack::default();
                run_gear.gear.clear();
                dungeon_scene.leave_delve();
                session.channeling = false;
                battle.spectating = false;
                battle.combatants.clear();
                next.set(Screen::City);
            }
            ServerMsg::Snapshot { entities, last_input_seq, delta, removed, fog } => {
                world.last_input_seq = last_input_seq;
                world.fog = fog;
                // A full snapshot replaces the world; a delta upserts what changed and drops
                // what left. Everything else in the map is still exactly what the server
                // holds — that is the contract `wm::Snapshot::delta` states.
                if !delta {
                    world.entities.clear();
                }
                for id in removed {
                    world.entities.remove(&id);
                }
                for e in entities {
                    world.entities.insert(
                        e.id,
                        OwEntity {
                            x: e.x as f32,
                            y: e.y as f32,
                            kind: e.kind,
                            name: e.monster_kind,
                            faction: e.faction,
                            radius: e.radius as f32,
                            battling: e.battling,
                            clashing: e.clashing,
                            level: e.level,
                            opened: e.opened,
                            chest_tier: e.chest_tier,
                            mob_level: e.mob_level,
                            hp: e.hp,
                            max_hp: e.max_hp,
                            encounter_class: e.encounter_class,
                            aggression: e.aggression,
                            quarry: e.quarry,
                            expects_parties: e.expects_parties,
                            twist: e.twist,
                            held: e.held,
                            boss: e.boss,
                            bodies_required: e.bodies_required,
                            sensed: e.sensed,
                            player: e.player,
                        },
                    );
                }
                // Mark a fresh snapshot so the interpolation buffer captures it.
                world.seq = world.seq.wrapping_add(1);
            }
            ServerMsg::BattleStarted {
                battle_id,
                your_combatant_id: _,
                your_combatant_ids,
                combatants,
                monster_combatant,
                spectating,
                opening,
                room,
                room_ms,
            } => {
                battle.room = room.as_deref().and_then(meld_proto::rooms::room);
                battle.room_beats = 0;
                battle.room_left = room_ms as f32 / 1000.0;
                battle.room_every = battle.room_left;
                battle.room_struck.clear();
                // Told again about the fight it is in, as when a watcher joins it, it has kept these.
                if battle.battle_id != battle_id {
                    battle.profiles.clear();
                }
                battle.battle_id = battle_id;
                battle.your_ids = your_combatant_ids;
                battle.watched_ids = combatants
                    .iter()
                    .filter(|c| announce.watching.name.is_some() && c.player_id.as_ref() == Some(&session.player_id))
                    .map(|c| c.id.clone())
                    .collect();
                battle.monster_combatant = monster_combatant;
                battle.combatants = combatants;
                battle.ready.clear();
                battle.acting.clear();
                battle.queued.clear();
                battle.trial_news.clear();
                battle.windups.clear();
                battle.stopped.clear();
                battle.shrugged_off = None;
                battle.rescued = None;
                battle.wrongs = crate::what_went_wrong::Wrongs::at_the_start(&battle);
                battle.spectating = spectating;
                if !spectating {
                    session.channeling = false;
                    session.extracting = false;
                    session.channel_fill_ms = 0;
                }
                // NOBODY is being commanded yet. The command panel is raised by a hero's
                // gauge filling (`pick_active`), and pointing it at hero 1 before the bell
                // put an unusable menu on screen for the whole opening grace beat.
                battle.active = None;
                // **SAY HOW IT OPENED, AS A POP-UP.** An ambush costs the party a whole
                // round and a surprise hands it one; both were previously invisible — the
                // gauges simply started somewhere different and the player was left to
                // infer it. A watcher is told nothing, because the opening was not theirs.
                //
                // It was first shipped as a head-height `Callout` over hero slot 0 — the
                // same bubble a poison tick draws, in the corner of the arena, at the one
                // moment the eye is everywhere at once because the battle screen has just
                // arrived. The biggest swing a fight can hand you unasked deserves the
                // middle of the frame: `BattleOpening` (see `battle.rs`).
                // Nor for a party that walked in on somebody else's fight.
                let walked_in = opening == "rolled" && battle.combatants.iter().any(|c| c.is_player && !battle.your_ids.contains(&c.id));
                if !spectating && !walked_in {
                    opening_card.raise(&opening);
                }
                battle.opening = opening;
                reset_menu(&mut menu);
                let over_results = crate::overlays::a_new_fight_begins(report, &mut announce.levelup);
                if *state.get() != Screen::Battle || over_results {
                    next.set(Screen::Battle);
                }
            }
            ServerMsg::WatchEnded { battle_id, .. } => {
                // Only ever leaves a WATCHED screen. A fight of our own can start while a
                // feed is still closing (the server sends our `battle.started` first, the
                // sweep drops the watch a tick later) — acting on this unconditionally
                // would walk us straight back out of the fight we were just pulled into.
                if battle.spectating && battle.battle_id == battle_id {
                    battle.spectating = false;
                    battle.combatants.clear();
                    battle.ready.clear();
                    battle.acting.clear();
                    battle.queued.clear();
                    battle.active = None;
                    if *state.get() == Screen::Battle {
                        next.set(Screen::Overworld);
                    }
                }
            }
            ServerMsg::LootPickedUp { items } => {
                if let Some((from, toward)) = payout_path(&world, &session) {
                    world_fx.payouts.push(crate::world_fx::PayoutBurst {
                        from,
                        toward,
                        rgb: crate::world_fx::payout_rgb(meld_client::net::Payout::Pickup),
                    });
                }
                // The same banner a chest raises, because it answers the same question.
                // Auto-pickup used to be silent, so a creature that died fighting another
                // creature and left something behind was indistinguishable from one that
                // left nothing.
                report.raise("SPOILS", None, 0, items, Vec::new());
            }
            ServerMsg::TurnReady { combatant_id } => {
                // Said again when an order is refused, which is then no longer in flight.
                battle.turn_is(combatant_id);
            }
            ServerMsg::Telegraph { combatant_id, text, lands_in, target } => {
                battle.stopped.remove(&combatant_id);
                // A monster shouted a channeled cast (spec §3/§6): flash the
                // bubble for the channel window and put the caster in its
                // charging pose.
                hitfx.callouts.retain(|c| c.combatant_id != combatant_id);
                if crate::trial_feed::performed(&battle, &combatant_id, &text) {
                    battle.trial_news.push(crate::trial_feed::Said::Opened);
                    hitfx.act_clip.insert(combatant_id, crate::boss_moves::CAST.to_string());
                } else {
                    // One that turned on somebody else is still the same blow.
                    let before = battle.windups.iter().find(|w| w.who == combatant_id).map_or(0.0, |w| w.total);
                    battle.windups.retain(|w| w.who != combatant_id);
                    battle.windups.push(crate::turn_preview::WindupView {
                        who: combatant_id.clone(),
                        target,
                        left: lands_in,
                        total: before.max(lands_in),
                    });
                    // Straining, throwing spores and howling are not blows (`growing`).
                    if text.is_empty() {
                        hitfx.act_clip.remove(&combatant_id);
                    } else {
                        hitfx.act_clip.insert(combatant_id.clone(), crate::boss_moves::CAST.to_string());
                    }
                    hitfx.callouts.push(Callout {
                        combatant_id,
                        text,
                        age: 0.0,
                        ttl: lands_in + 0.5,
                        flashing: true,
                    });
                }
            }
            ServerMsg::RoomPulse { effects, next_ms, .. } => {
                battle.room_beats += 1;
                battle.room_left = next_ms as f32 / 1000.0;
                battle.room_every = battle.room_left;
                battle.room_struck = effects.iter().map(|e| e.target.clone()).collect();
                for e in effects {
                    if let Some(c) = battle.combatants.iter_mut().find(|c| c.id == e.target) {
                        c.hp = e.hp_after;
                    }
                    if crate::battle_fx::is_enemy_death(&e.kind, &e.target, &battle.combatants)
                        && !battle_fx.deaths.contains(&e.target)
                    {
                        battle_fx.deaths.push(e.target.clone());
                    }
                    push_hit_fx(&mut hitfx, &e, true, 0.0);
                }
            }
            ServerMsg::ActionResolved {
                actor,
                action,
                callout,
                damage_type,
                ability,
                effects,
            } => {
                // ⚠️ THE WIND-UP ENDS WHEN THE CAST LANDS. A TELEGRAPHED ability resolves
                // with `callout_text: None` — it already shouted via `Telegraph` — so the
                // flashing callout that drives both the bubble and the charge swell is not
                // replaced here and would sit out its full 3 s TTL. The creature would keep
                // winding up for three seconds after the blow it was winding up FOR, which
                // is worse than no tell at all: it says "brace" while nothing is coming.
                hitfx.callouts.retain(|c| !(c.combatant_id == actor && c.flashing));
                crate::what_went_wrong::note(&mut battle, &actor, &effects);
                battle.windups.retain(|w| w.who != actor);
                battle.stopped.remove(&actor);
                for e in effects.iter().filter(|e| e.status.as_deref() == Some("interrupted")) {
                    hitfx.callouts.retain(|c| !(c.combatant_id == e.target && c.flashing));
                    battle.windups.retain(|w| w.who != e.target);
                    battle.stopped.insert(e.target.clone());
                }
                if effects.iter().any(|e| e.status.as_deref() == Some(meld_proto::statuses::RESCUED)) {
                    battle.rescued = Some(std::mem::take(&mut battle.wrongs));
                    opening_card.raise(meld_proto::statuses::RESCUED);
                }
                let resisted = effects.iter().find(|e| e.status.as_deref() == Some("steadied"));
                if let Some(e) = resisted.filter(|_| battle.your_ids.contains(&actor)) {
                    battle.shrugged_off = Some((e.target.clone(), damage_type));
                }
                // An instant monster ability's shout pops briefly over the
                // arena (telegraphed ones already arrived via `Telegraph`).
                let said = crate::trial_feed::said_by(&effects);
                battle.trial_news.extend(crate::trial_feed::got_home(&effects));
                battle.trial_news.extend(said);
                if let Some(text) = callout.filter(|_| said.is_none()) {
                    hitfx.callouts.retain(|c| c.combatant_id != actor);
                    hitfx.callouts.push(Callout {
                        combatant_id: actor.clone(),
                        text,
                        age: 0.0,
                        ttl: 1.4,
                        flashing: false,
                    });
                }
                // Elemental WEAK!/RESIST!/IMMUNE!/ABSORB! feedback is Psyker
                // threat-sight (spec §6): unlocked when the party's Psyker perk
                // is live, plain numbers otherwise.
                let show_elements = perks.0.hunter_threat > 0;
                let step = ability.as_deref().map_or(footwork::Move::Stand, footwork::of);
                let moves = step != footwork::Move::Stand;
                let arrives = if moves { footwork::secs(step, feel.blink) * footwork::LANDS } else { 0.0 };
                let mut met: Vec<String> = Vec::new();
                for e in effects.iter().filter(|e| e.target != actor) {
                    if !met.contains(&e.target) {
                        met.push(e.target.clone());
                    }
                }
                if let Some(ability) = ability.clone() {
                    let touched = effects.iter().map(|e| e.target.clone()).collect();
                    battle_fx.called.push(crate::ability_scene::Called { ability, actor: actor.clone(), touched, wait: arrives });
                }
                let mut did_damage = false;
                // Who the blow actually landed on, and how hard relative to their own
                // pool — `battle_fx` sizes its burst off that, so a scratch and an
                // apocalypse do not draw the same thing. Collected here because this is
                // where the authoritative numbers are; the arena's transforms are a frame
                // away, which is why the cast is QUEUED rather than spawned.
                let mut struck: [Vec<(String, i32, i32)>; 2] = default();
                let mut hand = 0;
                // …and who it MENDED, which is the other half. `queue_mend` draws care in
                // its own shape — a column, not an impact — because a slash or a plume over
                // an ally the healer just tended reads as the healer attacking them.
                let mut mended: Vec<String> = Vec::new();
                // A crit should LOOK like one — the number already says so, and text alone
                // being the loudest feedback in a fight is the thing this closes.
                let mut crit = [false; 2];
                let mut blocked = None;
                for e in effects {
                    if e.status.as_deref() == Some(meld_proto::statuses::OTHER_HAND) {
                        hand = 1;
                        continue;
                    }
                    // Reflect the authoritative HP immediately + spawn feedback.
                    if let Some(c) = battle.combatants.iter_mut().find(|c| c.id == e.target) {
                        c.hp = e.hp_after;
                    }
                    if e.kind.eq_ignore_ascii_case("heal")
                        && e.amount.unwrap_or(0) > 0
                        && !mended.contains(&e.target)
                    {
                        mended.push(e.target.clone());
                    }
                    if e.status.as_deref() == Some(meld_proto::statuses::BLOCKED) {
                        did_damage = true;
                        blocked.get_or_insert_with(|| e.target.clone());
                    }
                    if e.kind.eq_ignore_ascii_case("damage") && e.amount.unwrap_or(0) > 0 {
                        did_damage = true;
                        crit[hand] |= e.crit;
                        let max = battle
                            .combatants
                            .iter()
                            .find(|c| c.id == e.target)
                            .map(|c| c.max_hp)
                            .unwrap_or(0);
                        struck[hand].push((e.target.clone(), e.amount.unwrap_or(0), max));
                    }
                    // A FELLED BODY COMES APART. The arena stops drawing it the moment
                    // `hp > 0` goes false, so without this the thing you have been hitting
                    // is replaced by nothing between two frames and the KO! number is the
                    // only evidence it was ever there. Enemies only: a hero going down is
                    // somebody you are about to raise, and showering the party in ash reads
                    // as a loss rather than as a setback.
                    if crate::battle_fx::is_enemy_death(&e.kind, &e.target, &battle.combatants)
                        && !battle_fx.deaths.contains(&e.target)
                    {
                        battle_fx.deaths.push(e.target.clone());
                    }
                    push_hit_fx(&mut hitfx, &e, show_elements, arrives + hand as f32 * feel.other_hand);
                }
                // A damaging action makes its actor lunge in to strike — AT the body it
                // hit. The first target rather than a centroid: an all-enemy blast has no
                // single direction to step in, and stepping at the middle of the pack is a
                // motion nobody reads as aimed at anything.
                if did_damage || moves {
                    hitfx.acts.insert(actor.clone(), 0.0);
                    if moves {
                        hitfx.moving.insert(actor.clone(), step);
                    } else {
                        hitfx.moving.remove(&actor);
                    }
                    if hand > 0 {
                        hitfx.twice.insert(actor.clone());
                    } else {
                        hitfx.twice.remove(&actor);
                    }
                    if let Some(first) = struck.iter().flatten().next().map(|s| &s.0).or(blocked.as_ref()) {
                        met.retain(|m| m != first);
                        met.insert(0, first.clone());
                    }
                    let hero = |id: &String| battle.view(id).is_some_and(|c| c.is_player);
                    if let Some(side) = met.first().map(hero) {
                        met.retain(|m| hero(m) == side);
                    }
                    hitfx.act_target.insert(actor.clone(), met);
                }
                // …and throws its element over everyone it hit. An IMMUNE hit is
                // deliberately not in `struck` (it did 0), so "your fire did nothing"
                // reads as the number it is rather than as a fireball that worked.
                for (i, (struck, crit)) in struck.iter().zip(crit).enumerate() {
                    crate::battle_fx::queue_cast(battle_fx, damage_type, struck, crit, arrives + i as f32 * feel.other_hand);
                }
                // A mend only lifts the screen when the action did NOTHING else: an
                // ability that damages and heals (the Resonant's Transfuse pays out of its
                // own HP, the Keeper drains as it strikes) is a blow, and it should read
                // as one rather than as two effects arguing over the same frame.
                if !did_damage {
                    crate::battle_fx::queue_mend(battle_fx, &mended, arrives);
                }
                // A non-damaging skill (heal/buff) still plays its clip, just no lunge.
                let clip = match action.as_str() {
                    "attack" => Some("attack".to_string()),
                    "skill" => {
                        let fired = battle.last_skill.get(&actor).map(String::as_str);
                        Some(crate::battle::action_clip(ability.as_deref(), fired).to_string())
                    }
                    _ => None,
                };
                if let Some(clip) = clip {
                    hitfx.act_clip.insert(actor, clip);
                }
            }
            ServerMsg::CombatantsJoined { combatants } => {
                for c in combatants {
                    use meld_proto::statuses::{CALLED_TOKEN, HALVED_TOKEN, OFF_TOKEN};
                    let halved = c.statuses.iter().any(|s| s.starts_with(HALVED_TOKEN));
                    let of = c.statuses.iter().find_map(|s| s.strip_prefix(OFF_TOKEN).or(s.strip_prefix(CALLED_TOKEN)));
                    let known = battle.combatants.iter().any(|x| x.id == c.id);
                    if let Some(done) = if known { halved.then_some(c.id.as_str()) } else { of } {
                        battle.windups.retain(|w| w.who != done);
                        hitfx.callouts.retain(|c| !(c.combatant_id == done && c.flashing));
                    }
                    if let Some(old) = battle.combatants.iter_mut().find(|x| halved && x.id == c.id) {
                        (old.hp, old.max_hp, old.statuses) = (c.hp, c.max_hp, c.statuses);
                    } else if !battle.combatants.iter().any(|x| x.id == c.id) {
                        if !battle.spectating && c.is_player && c.player_id.as_ref() == Some(&session.player_id) {
                            battle.your_ids.push(c.id.clone());
                        }
                        battle.combatants.push(c);
                    }
                }
            }
            ServerMsg::Grew { combatants } => {
                for c in combatants {
                    if let Some(old) = battle.combatants.iter_mut().find(|x| x.id == c.id) {
                        (old.hp, old.max_hp) = (c.hp, c.max_hp);
                    }
                }
            }
            // CR-11: say what just walked in. The leader's own shout arrived with its
            // resolution; this is the answer to it, over the same body — creatures
            // appearing mid-fight with nothing to explain them reads as the game cheating,
            // which is the same argument the gang-up mark is shouted for.
            ServerMsg::Reinforcements { called_by, arrived, another_pack } => {
                if arrived > 0 {
                    hitfx.callouts.retain(|c| c.combatant_id != called_by);
                    hitfx.callouts.push(Callout {
                        combatant_id: called_by,
                        text: if another_pack {
                            "ANOTHER PACK! YOU ARE SURROUNDED".to_string()
                        } else if arrived == 1 {
                            "THE PACK ANSWERS!".to_string()
                        } else {
                            format!("THE PACK ANSWERS \u{2014} {arrived} MORE!")
                        },
                        age: 0.0,
                        ttl: 2.2,
                        flashing: true,
                    });
                }
            }
            ServerMsg::BossProfiles { bosses } => battle.profiles = bosses.into_iter().collect(),
            ServerMsg::Gauge { updates } => {
                for (id, gauge, hp, statuses) in updates {
                    if let Some(c) = battle.combatants.iter_mut().find(|c| c.id == id) {
                        c.gauge = gauge;
                        c.hp = hp;
                        c.take_statuses(statuses);
                    }
                }
                // **WHOSE TURN IT IS COMES OFF THE GAUGE, EVERY TICK.** `battle.turn_ready`
                // is an edge and turns end by paths that send no message to this client at
                // all (the 15 s auto-defend, a paralysis, a frenzy), so a latched `ready`
                // went stale — and the command panel, which now hides unless somebody owns a
                // turn, would have stayed up forever offering orders the server refuses.
                // A hero mid-round-trip keeps its order: its gauge is still full.
                let ids = battle.your_ids.clone();
                for id in ids {
                    let full = battle.view(&id).map(|c| c.gauge >= 1.0).unwrap_or(false);
                    if full {
                        if !battle.acting.contains(&id) {
                            battle.ready.insert(id);
                        }
                    } else {
                        battle.acting.remove(&id);
                        battle.ready.remove(&id);
                    }
                }
            }
            ServerMsg::BattleEnded { outcome, xp, xp_base, xp_bonuses, chits, items, gear_drops, worn } => {
                // Victory returns to the overworld (go extract!) and pops up the
                // after-action report; defeat ends the run.
                if outcome == "victory" {
                    // Stay on the battle screen and show the tally THERE; dismissing
                    // it is what walks you back out (`render_loot_report`).
                    let title = if battle.it_got_away() { "IT GOT AWAY" } else { "VICTORY" };
                    report.raise(title, Some(xp), chits, items, gear_drops);
                    report.xp_base = xp_base;
                    report.xp_bonuses = xp_bonuses;
                    report.worn = worn;
                    report.gate_return = *state.get() == Screen::Battle;
                    report.boss = battle.boss().is_some();
                } else if outcome == "fled" {
                    // Fleeing keeps the run alive — back to the overworld, not the
                    // death screen. The server already charged the toll and mirrored
                    // it into the backpack; here we just surface what it cost. (For
                    // the Fled outcome, `chits`/`items` carry what was DROPPED.)
                    if *state.get() == Screen::Battle {
                        next.set(Screen::Overworld);
                    }
                    let dropped: i32 = items.iter().map(|(_, q)| *q).sum();
                    let mut line = if chits > 0 || dropped > 0 {
                        format!("Fled — dropped {chits} chits, {dropped} item(s)")
                    } else {
                        "Fled the battle".to_string()
                    };
                    // You still paid for whoever went down before you got out.
                    if !worn.is_empty() {
                        let names: Vec<&str> = worn.iter().map(|(n, ..)| n.as_str()).collect();
                        line.push_str(&format!(" - {} fell; kit worn", names.join(", ")));
                        // Fleeing shows no report card, so this line is the ONLY place the
                        // burn would be spoken — and an ephemeral piece lost on the way out
                        // of a fight you ran from is exactly the loss a player would
                        // otherwise discover much later, in a menu, with no explanation.
                        let burned: usize = worn.iter().map(|(.., b)| b.len()).sum();
                        if burned > 0 {
                            line.push_str(&format!(", {burned} ephemeral piece(s) burned"));
                        }
                    }
                    session.status = line;
                } else {
                    end.outcome = outcome;
                    end.banked = 0;
                    end.chits = 0;
                    end.gear = 0;
                    end.worn = worn;
                    next.set(Screen::Ended);
                }
            }
            ServerMsg::ChestOpened { chits, items, gear } => {
                if let Some((from, toward)) = payout_path(&world, &session) {
                    world_fx.chest = Some(from.with_y(from.y - 0.4));
                    world_fx.payouts.push(crate::world_fx::PayoutBurst {
                        from,
                        toward,
                        rgb: crate::world_fx::payout_rgb(meld_client::net::Payout::Chest),
                    });
                }
                announce.coach.learn(crate::delve_coach::Lesson::Chest);
                report.raise("TREASURE!", None, chits, items, gear);
                // Order-independent: a curious player can open the chest before
                // harvesting (nothing blocks it, and a chest can't be reopened to
                // fix a missed advance later), so this must not require
                // `harvested` first — only gate on it to decide whether BOTH are
                // now done.
                if announce.tutorial_run.step == Some(TutorialStep::Harvest)
                    && !announce.tutorial_run.chest_opened
                {
                    announce.tutorial_run.chest_opened = true;
                    if announce.tutorial_run.harvested {
                        announce.tutorial_run.step = Some(TutorialStep::Equip);
                    }
                }
                // A one-shot explainer, first chest EVER this dive — additive to the
                // loot toast above, not a replacement for it (see `chest_explain_card`).
                // Gated on `chest_explained` (never re-armed), not `chest_explain`
                // (which clears again once dismissed) — otherwise a LATER chest, e.g.
                // the dungeon's own loot chest, would show it a second time.
                if announce.tutorial_run.step.is_some() && !announce.tutorial_run.chest_explained {
                    announce.tutorial_run.chest_explained = true;
                    announce.tutorial_run.chest_explain = true;
                }
            }
            ServerMsg::Generating { step, index, total, biome, attempt } => {
                // Straight onto the descent screen's resource. Kept even if we are no
                // longer on that screen: the messages are cheap, and dropping them would
                // mean the readout depended on which frame the screen switch landed in.
                if crate::flags::descend_stage_flag().is_none() {
                    **descent = crate::screens::Descent { step, index, total, biome, attempt };
                }
            }
            ServerMsg::ChannelStarted { fill_ms, method, .. } => {
                session.channeling = true;
                // The bar restarts from empty on every fill, so the client only needs
                // the fill length and when this one began.
                session.channel_fill_ms = fill_ms;
                session.extracting = !method.starts_with("harvest");
                session.status = if session.extracting {
                    "extracting...".to_string()
                } else {
                    "gathering...".to_string()
                };
            }
            ServerMsg::ChannelInterrupted => {
                session.channeling = false;
                session.extracting = false;
                session.channel_fill_ms = 0;
                session.status = String::new();
            }
            ServerMsg::RunEnded { result, banked, chits, gear, haul } => {
                end.waiting = result == ending::ENDING;
                if !end.waiting {
                    dungeon_scene.leave_delve();
                }
                session.channeling = false;
                end.outcome = result;
                end.banked = banked;
                end.chits = chits;
                end.gear = gear;
                end.haul = haul;
                end.guided = announce.tutorial_run.guided;
                if !end.waiting {
                    next.set(Screen::Ended);
                }
                // Dying, fleeing, or extracting some other way than the tutorial's
                // own "Go back to town" button must not leave stale walkthrough
                // state armed for the player's next, non-tutorial dive.
                announce.tutorial_run.step = None;
                announce.tutorial_run.battle_intro = None;
                announce.tutorial_run.chest_explain = false;
                announce.tutorial_run.chest_explained = false;
            }
            ServerMsg::InventoryData {
                chits,
                materials,
                gear,
                pending,
            } => {
                inv.chits = chits;
                inv.materials = materials;
                inv.gear = gear;
                inv.pending = pending;
                inv.loaded = true;
            }
            ServerMsg::ProgressData { skills, classes } => {
                prog.skills = skills;
                prog.classes = classes;
                prog.loaded = true;
            }
            ServerMsg::ShopStock { vendor, items } => {
                shop.vendor = vendor;
                shop.items = items;
                shop.loaded = true;
            }
            ServerMsg::GearShopStock { gear } => {
                shop.gear = gear;
            }
            ServerMsg::BrokerQuotes { quotes } => {
                shop.quotes = quotes;
            }
            ServerMsg::Recipes { recipes, work } => {
                (craft.recipes, craft.prices) = (recipes, work);
                craft.loaded = true;
                craft.cursor = craft.cursor.min(craft.recipes.len().saturating_sub(1));
            }
            ServerMsg::TempoStarted { job_id, service, piece, bands } => {
                heat.begin(job_id, service, piece, bands, clock.elapsed_secs_f64());
            }
            ServerMsg::SmithResult { message, ok, uses_left, gear_id } => {
                let now = clock.elapsed_secs_f64();
                craft.last = message.clone();
                if heat.job_id.take().is_some() {
                    heat.done = Some(crate::smithy::Outcome { ok, message: message.clone(), gear_id, at: now });
                }
                // The field bench has no panel of its own to print into, so the smith's
                // answer lands where every other field refusal does — the notice line.
                notice.say(message, clock.elapsed_secs_f64());
                if ok {
                    station.jobs = uses_left.max(0) as u8;
                    if uses_left <= 0 {
                        station.open = None;
                    }
                }
            }
            ServerMsg::TrapSprung { kind, hp_lost, fumbled, rescued } => {
                pops.stung(&kind, hp_lost);
                if fumbled {
                    pops.say("Your Shifter slipped");
                }
                if rescued {
                    pops.say("Tansy picked everybody up");
                }
            }
            ServerMsg::FloorBeaten(sheet) => {
                let went = crate::quips::Went { close: sheet.close, fallen: sheet.falls > 0, quick: sheet.quick, clean: sheet.clean };
                report.raise(&format!("Floor {} beaten", sheet.floor), Some(sheet.xp), 0, Vec::new(), Vec::new());
                report.floor = Some(FloorCard::of(&sheet, quips.next(went, crate::quips::roll(clock.elapsed_secs_f64()))));
            }
            ServerMsg::TrapDisarmed { kind } => pops.say(&format!("{} trap disarmed", crate::world_render::title_case(&kind))),
            ServerMsg::Harvested { kind, qty } => {
                announce.coach.learn(crate::delve_coach::Lesson::Gather);
                pops.banked(&kind, qty);
                if let Some((from, toward)) = payout_path(&world, &session) {
                    world_fx.payouts.push(crate::world_fx::PayoutBurst {
                        from,
                        toward,
                        rgb: crate::world_fx::payout_rgb(meld_client::net::Payout::Harvest),
                    });
                }
                // Order-independent (see the matching comment on ChestOpened): a
                // player may open the chest before harvesting, so this only
                // requires this half to advance the shared step.
                if announce.tutorial_run.step == Some(TutorialStep::Harvest)
                    && !announce.tutorial_run.harvested
                {
                    announce.tutorial_run.harvested = true;
                    if announce.tutorial_run.chest_opened {
                        announce.tutorial_run.step = Some(TutorialStep::Equip);
                    }
                }
            }
            ServerMsg::VaultNotice { text } => notice.say(text, clock.elapsed_secs_f64()),
            ServerMsg::Dressed { text } => notice.say(crate::city::capital(&text), clock.elapsed_secs_f64()),
            ServerMsg::CraftResult { text } => {
                craft.last = text;
                // The book's `craftable` flags are the server's answer at fetch time, so
                // a craft that changed a level or a stack invalidates them.
                net.0.fetch_recipes();
            }
            ServerMsg::WorldList { worlds } => world_list.worlds = worlds,
            ServerMsg::Bestiary(beasts) => {
                bestiary.beasts = beasts;
                bestiary.loaded = true;
            }
            ServerMsg::DelveBoards(boards) => {
                if boards.world_mode_open {
                    net.0.fetch_vanguard();
                }
                vanguard.delves = Some(*boards);
            }
            ServerMsg::VanguardBoard { season, entries, you } => {
                vanguard.season = season;
                vanguard.entries = entries;
                vanguard.you = you;
                vanguard.loaded = true;
            }
            ServerMsg::Bounties { board } => {
                bounties.rank = board.rank;
                bounties.rank_title = board.rank_title;
                bounties.rank_xp_to_next = board.rank_xp_to_next;
                bounties.notice = board.notice.clone();
                bounties.active = board.active;
                bounties.history = board.history;
                bounties.loaded = true;
            }
            ServerMsg::HuntBoard { hunts: rows } => {
                let mut rows = rows;
                // Finished work first, then what is still in hand, then what has been paid.
                // Sorted HERE and not in `hunts_view`, because the board's row order IS the
                // claim order: the digit keys and `CounterRowButton` both index straight into
                // this list, so a view that sorted its own rows would claim a different hunt
                // than the one under the number. Stable, so the server's ordering survives
                // inside each group.
                rows.sort_by_key(|h| h.board_order());
                hunts.cursor = hunts.cursor.min(rows.len().saturating_sub(1));
                hunts.hunts = rows;
                hunts.loaded = true;
            }
            ServerMsg::HuntProgress { name, progress, target, complete } => {
                // The goal line reads these rows, and the board is only re-read in town.
                if let Some(h) = hunts.hunts.iter_mut().find(|h| h.name == name) {
                    h.progress = progress;
                    h.target = target;
                    h.claimable = complete;
                }
                notice.say(
                    if complete {
                        format!("{name} complete - claim it at the Bounty Board")
                    } else {
                        format!("{name}  {progress}/{target}")
                    },
                    clock.elapsed_secs_f64(),
                );
            }
            ServerMsg::ShiftHeld { anchors } => {
                tell.armed = false;
                let lost = anchors.iter().filter(|a| a.destroyed).count();
                let hurt: i32 = anchors.iter().map(|a| a.damage).sum();
                // What it has LEFT is the whole point of BD-3: an anchor is permanence you
                // keep paying for, so the cost has to be legible while it is still standing.
                // The server has always sent this; the decoder used to drop it.
                let left: i32 = anchors.iter().filter(|a| !a.destroyed).map(|a| a.hp).sum();
                let cap: i32 = anchors.iter().filter(|a| !a.destroyed).map(|a| a.max_hp).sum();
                notice.say(
                    if lost > 0 {
                        "The anchor held - and fell. The ground is loose again.".to_string()
                    } else {
                        format!("Your anchor held the Shift  (-{hurt} to it, {left}/{cap} left)")
                    },
                    clock.elapsed_secs_f64(),
                );
            }
            ServerMsg::ShiftWarning {
                inner_radius,
                outer_radius,
                biome,
                lands_in_ms,
                caught,
                arc_center,
                arc_half,
            } => {
                let now = clock.elapsed_secs_f64();
                let secs = (lands_in_ms as f64 / 1000.0).round().max(1.0) as u64;
                tell.inner = inner_radius as f32;
                tell.outer = outer_radius as f32;
                tell.arc_center = arc_center;
                tell.arc_half = arc_half;
                tell.lands_at = now + lands_in_ms as f64 / 1000.0;
                tell.biome = crate::world_render::title_case(&biome);
                tell.caught = caught;
                tell.armed = true;
                notice.say(
                    if caught {
                        format!("THE LAND IS SHIFTING - {} in {secs}s. MOVE.", tell.biome)
                    } else {
                        format!("The land is shifting to {} in {secs}s", tell.biome)
                    },
                    now,
                );
            }
            ServerMsg::PositionCorrection { x, y } => {
                world.snap = Some((x as f32, y as f32));
            }
            ServerMsg::Shifted { biome, from_biome, damage, repaints } => {
                tell.armed = false;
                // ⚠️ **THE GROUND FOLLOWS HERE, AND ONLY HERE.** A cell's biome is derived
                // from the seed on both sides of the wire (`WG-7`), so the retiled
                // `world.terrain_section` messages that arrive with this move MOUNTAINS and
                // nothing else — for two releases the banner announced a biome the floor
                // never became. Folding the delta in repaints it, and the ground shader picks
                // it up from the same decomposition on its next uniform upload.
                crate::world_render::apply_region_repaints(&repaints);
                tell.flash_until = clock.elapsed_secs_f64() + crate::SHIFT_FLASH_SECS;
                // **AND THE LAND THROWS ITSELF UP** (`UX-24`). The ground glow says a
                // region is going; the debris says it WENT. It is seeded from the warning's
                // own geometry, which is still standing in `tell` — `Shifted` carries the
                // repaints and the damage but not the patch, and re-deriving a region from a
                // repaint map would be a second answer to "where did this land".
                world_fx.shifts.push(crate::world_fx::ShiftBurst {
                    inner: tell.inner,
                    outer: tell.outer,
                    arc_center: tell.arc_center,
                    arc_half: tell.arc_half,
                    // What is being sent off goes up and what is arriving settles down.
                    // `from_biome` is empty on a world that has no record of what stood
                    // here, and there the throw simply starts in the arriving colour —
                    // better than inventing a departure nobody can check.
                    rgb_from: Vec3::from(meld_proto::regions::biome_rgb(if from_biome
                        .is_empty()
                    {
                        &biome
                    } else {
                        &from_biome
                    })),
                    rgb_to: Vec3::from(meld_proto::regions::biome_rgb(&biome)),
                });
                let hurt: i32 = damage.iter().sum();
                let what = if from_biome.is_empty() {
                    format!("The land shifted to {}", crate::world_render::title_case(&biome))
                } else {
                    format!("{} became {}", crate::world_render::title_case(&from_biome), crate::world_render::title_case(&biome))
                };
                notice.say(
                    if hurt > 0 { format!("{what} - {hurt} Force damage") } else { what },
                    clock.elapsed_secs_f64(),
                );
            }
            ServerMsg::Loadouts { list } => {
                loadouts.list = list;
                loadouts.loaded = true;
            }
            ServerMsg::HeroNames { names, classes } => {
                hero_names.names = names;
                hero_names.classes = classes;
                hero_names.loaded = true;
            }
            ServerMsg::RunGear { gear } => {
                run_gear.gear = gear;
            }
            ServerMsg::Error { message } => {
                // A login/auth error while still on the Join screen unlocks it for
                // another attempt (e.g. wrong password) rather than dead-ending.
                if session.connecting && !session.entered {
                    session.connecting = false;
                    session.status = if message == "wrong-password" {
                        "Wrong password for that account (or choose a new username).".to_string()
                    } else {
                        // Already a clear reason from the API, e.g. "Password must be
                        // 8–128 chars." or "Username must be 3–20 chars of [a-zA-Z0-9_]."
                        message.clone()
                    };
                } else {
                    session.status = format!("error: {message}");
                    if *state.get() == Screen::Lobby {
                        lobby.refused = message.clone();
                    }
                    // In a run, a refusal has to be VISIBLE: the player pressed a key
                    // and is owed a reason. The server's own wording is the message.
                    notice.say(message.clone(), clock.elapsed_secs_f64());
                    if *state.get() == Screen::Battle {
                        hitfx.refused(&battle, message);
                    }
                }
            }
            ServerMsg::Disconnected => {
                session.status = "disconnected".to_string();
            }
        }
    }
}

/// Offline demo timeline (no networking): walk the overworld, then fight and win.
#[allow(clippy::too_many_arguments)]
pub(crate) fn demo_driver(
    time: Res<Time>,
    mut demo: ResMut<Demo>,
    mut world: ResMut<Overworld>,
    mut battle: ResMut<BattleData>,
    mut end: ResMut<EndInfo>,
    mut session: ResMut<Session>,
    state: Res<State<Screen>>,
    mut next: ResMut<NextState<Screen>>,
) {
    if !demo.on {
        return;
    }
    demo.t += time.delta_secs();
    let t = demo.t;
    session.player_id = "me".to_string();

    // 0–3s: overworld, hero walking east toward Grendel.
    if t < 3.0 {
        if !demo.started {
            demo.started = true;
            next.set(Screen::Overworld);
        }
        let x = t / 3.0 * 9.0;
        world.entities.clear();
        world.entities.insert("me".to_string(), OwEntity::player(x, 0.0));
        world.entities.insert("grendel".to_string(), OwEntity::monster(10.0, 0.0, "forest_bloom_stalker", "beast"));
        world.entities.insert("portal".to_string(), OwEntity::portal(14.0, 0.0));
        return;
    }

    // 3s+: battle. Grendel's HP falls to 0 over ~5s; gauges animate.
    if *state.get() == Screen::Overworld {
        battle.your_ids = vec!["me".to_string()];
        battle.active = Some("me".to_string());
        battle.monster_combatant = Some("g".to_string());
        battle.combatants = vec![
            CombatantView { id: "me".into(), name: "Hero".into(), hp: 40, max_hp: 40, gauge: 0.0, is_player: true, player_id: Some("me".into()), level: 1, statuses: vec![] },
            CombatantView { id: "g".into(), name: "forest bloom stalker".into(), hp: 60, max_hp: 60, gauge: 0.0, is_player: false, player_id: None, level: 1, statuses: vec![] },
        ];
        next.set(Screen::Battle);
    }
    let phase = t - 3.0;
    let hp = (60.0 * (1.0 - phase / 5.0)).max(0.0) as i32;
    for c in battle.combatants.iter_mut() {
        let p = phase as f64;
        c.gauge = if c.is_player { (p * 0.9) % 1.0 } else { (p * 0.6) % 1.0 };
        if c.id == "g" {
            c.hp = hp;
        }
    }
    if hp <= 0 && *state.get() == Screen::Battle {
        end.outcome = "victory".to_string();
        next.set(Screen::Ended);
    }
}

#[cfg(test)]
mod landform_delivery {
    /// ⚠️ **A LANDFORM THAT ARRIVES AND IS NEVER CONSUMED DOES NOT EXIST TO THE PLAYER.**
    ///
    /// `world.terrain_section` carries every landform a streamed section adds, and each one
    /// needs a `set_section_*` call here to reach the ground shader and `terrain_height`.
    /// `bridges` was plumbed the whole way — proto, wire, `TerrainSectionView`, stored into
    /// `terrain.sections` — and then dropped on the floor in this handler. `run.started`
    /// only carries the INITIAL CHAIN (`area_count` 8) while `strait_min_section` is 6, so
    /// every bridge past section 7 was a span the client never heard about: the shader drew
    /// open water, nothing stood on the deck, and the server's `is_land` walked the party
    /// across it anyway.
    ///
    /// Nothing failed. The server-side suite is green because a bridge is *generated*
    /// correctly; the client half was never asserted. So assert the WIRING, by reading this
    /// file — the same trick `the_region_decomposition_matches_the_shader` uses on the WGSL.
        /// **THE ACK HAS TO REACH THE PREDICTION, or the avatar renders at the server's
    /// position again and every input costs a round trip.** `Snapshot::last_input_seq`
    /// is the whole basis of local prediction: the client drops the intents the server
    /// confirms and replays the rest. If this arm stops storing it, `world.last_input_seq`
    /// sits at 0 forever, every sent intent looks unacknowledged, and the replay pins
    /// itself at `PREDICT_MAX_REPLAY` — an avatar permanently running ahead of itself.
    ///
    /// Source-read for the same reason as the landform test below: this repo has shipped
    /// a whole water feature, a `pack:` token and a `boss_kind` that were generated
    /// correctly and consumed nowhere, and none of their suites noticed.
    #[test]
    fn the_movement_ack_reaches_the_client() {
        let src = include_str!("netglue.rs");
        let start = src.find("ServerMsg::Snapshot {").expect("the snapshot arm moved");
        // Just this arm: from its head to the next one, so a mention in a comment or in
        // another handler cannot satisfy it.
        let rest = &src[start + 1..];
        let end = rest.find("ServerMsg::").expect("no following arm");
        let body = &src[start..start + 1 + end];
        assert!(
            body.contains("world.last_input_seq = last_input_seq"),
            "the snapshot arm no longer stores `last_input_seq` — local movement \
             prediction has no ack to reconcile against and the overworld goes back to \
             costing a full round trip per input"
        );
    }

    #[test]
    fn every_streamed_landform_is_consumed() {
        let src = include_str!("netglue.rs");
        // Read the handler body, not the whole file, or a mention in a comment counts.
        let start = src.find("ServerMsg::TerrainSection").expect("the handler moved");
        let end = src[start..].find("ServerMsg::DungeonScene").expect("the next arm moved");
        let body = &src[start..start + end];
        for field in ["peaks", "ridges", "bridges", "straits", "lobes", "basins", "rivers"] {
            assert!(
                body.contains(&format!("&section.{field}")),
                "`TerrainSection.{field}` reaches the client and this handler never passes it \
                 to a `set_section_*` — it is a landform the server collides against and the \
                 client cannot draw"
            );
        }
    }

    /// ⚠️ **AND THE SAME TRAP ONE LAYER UP: A SHIFT'S REPAINT.** `WG-7` made a cell's biome
    /// ANALYTIC — derived from the grid, the seed and the gate — so the ground's theme is a
    /// pure function of the seed and nothing the server *writes* can move it. A Shift
    /// swapped `Area.biome`, re-scattered the props, dealt Force damage and printed "Mire
    /// became Desert", and the floor stayed mire for the life of the world. The whole
    /// server-side suite was green throughout, because the Shift is *applied* correctly.
    ///
    /// So assert that the delta is CONSUMED, not merely decoded — the `bridges` lesson.
    #[test]
    fn a_landed_shift_repaints_the_ground() {
        let src = include_str!("netglue.rs");
        let start = src.find("ServerMsg::Shifted {").expect("the handler moved");
        let end = src[start..].find("ServerMsg::Loadouts").expect("the next arm moved");
        let body = &src[start..start + end];
        assert!(
            body.contains("apply_region_repaints"),
            "`world.shift` carries the repainted cells and this handler never folds them in \
             — the banner names a biome the ground never becomes"
        );
    }
}
