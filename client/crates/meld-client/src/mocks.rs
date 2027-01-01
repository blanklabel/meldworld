//! Offline mock/demo setups (the `MELD_*` screenshot seeds) + class-flag apply.
//! Extracted from `main.rs` during the module reorg.


use meld_client::net::{CombatantView, GearLine, SkillLine};

use super::*;

/// The classes the party builder cycles through — the client's own roster
/// ([`crate::screens::CLASS_INFO`]) rather than a second list beside it. It was two
/// lists, and they had already drifted: the picker described the Iron Hull and the Rift
/// Knight while this one held eight keys, so neither could be mustered and neither one's
/// art was ever reachable in play.
pub(crate) fn party_classes() -> impl Iterator<Item = &'static str> {
    crate::screens::CLASS_INFO.iter().map(|c| c.key)
}

/// Two saved parties for `MELD_YARD`, so the Drill Yard's nav column — and the load,
/// rename and delete controls that only exist on a saved row — can be captured at all.
///
/// Client-side, like the roster stand-up that calls it: a save genuinely cannot succeed
/// under this flag, because the account it fakes is the client's fiction and the server
/// holds a brand-new one that refuses the composition.
pub(crate) fn saved_parties() -> Vec<meld_client::net::LoadoutLine> {
    vec![
        meld_client::net::LoadoutLine {
            name: "Reapers".into(),
            classes: vec![
                "explorer".into(),
                "hunter".into(),
                "resonant".into(),
                "psyker".into(),
            ],
        },
        meld_client::net::LoadoutLine {
            name: "The Long Shift".into(),
            classes: vec!["smithwright".into(), "keeper".into(), "explorer".into()],
        },
    ]
}

/// Pre-fill the party builder from flags: `?party=` (whole party) wins, else
/// `?class=` sets the lead (slot 0). Both default to the diverse starting party.
pub(crate) fn apply_class_flag(mut session: ResMut<Session>) {
    if let Some(p) = party_flag() {
        let party: Vec<String> = p
            .split(',')
            .map(|s| s.trim().to_lowercase())
            .filter(|s| party_classes().any(|c| c == s.as_str()))
            .collect();
        if !party.is_empty() {
            session.party = party;
            session.party_chosen = true;
            session.party_from_flags = true;
        }
    } else if let Some(c) = class_flag() {
        if let Some(slot0) = session.party.first_mut() {
            *slot0 = c;
        }
        session.party_chosen = true;
        session.party_from_flags = true;
    }
}

/// If the battle-mockup flag is set, seed canned combatants and jump straight to
/// the Battle screen (no networking) so the battle subscreen is viewable on its
/// own. Runs once at startup; a no-op otherwise.
pub(crate) fn mock_battle_setup(
    mut battle: ResMut<BattleData>,
    mut hitfx: ResMut<HitFx>,
    mut target: ResMut<BattleTarget>,
    mut flash: ResMut<AtbFlash>,
    (mut roster, mut backpack): (ResMut<PartyRoster>, ResMut<crate::RunBackpack>),
    mut perks: ResMut<PerksRes>,
    mut scene: ResMut<crate::world_render::DungeonSceneRes>,
    mut next: ResMut<NextState<Screen>>,
) {
    if !battle_mockup_flag() {
        return;
    }
    if let Some(theme) = crate::flags::arena_flag() {
        *scene = crate::world_render::DungeonSceneRes { active: true, delve: true, theme, goal: crate::flags::goal_flag(), ..default() };
        crate::world_render::set_ground_flat(true);
    }
    if let Some((room, _)) = crate::flags::room_flag() {
        battle.room = Some(room);
        battle.room_every = 60.0;
        battle.room_struck = vec!["h2".into()];
    }
    // Ability magnitudes normally arrive on `run.party`, resolved from balance, and
    // there is no server here. Canned so the tooltip's second line is screenshottable;
    // `MELD_BATTLE=skills` opens the page it lives on.
    for (key, effect) in [
        ("trailblaze", "1.15× damage · marked: every ally deals 120% to it for 6s"),
        ("field_dressing", "heals 14% of the target's max HP"),
        ("misdirection", "1.1× damage · 50% of its turn · distracted for 6s"),
        ("stable_ground", "1 metal plate on every ally"),
    ] {
        roster.ability_effects.insert(key.to_string(), effect.to_string());
    }
    // The same for items, and something in every pouch: `MELD_BATTLE=items` opens that page.
    for (key, effect, hp_share) in [
        ("bloom_salve", "Heals 40% of max HP. Does not revive.", Some(0.4)),
        ("waking_salt", "Revives a fallen hero with 35% of max HP.", Some(0.35)),
        ("mending_draught", "Heals 50% of max HP over 30s. Only in a fight.", None),
    ] {
        roster.supplies.push(meld_proto::realtime::supplies::Supply { key: key.into(), effect: effect.into(), hp_share });
    }
    backpack.pouches = vec![roster.supplies.iter().map(|s| (s.key.clone(), 2)).collect(); 4];
    // Seed a fresh ATB-ready flash on h1 so the "turn's up" pop shows statically.
    flash.age.insert("h1".to_string(), 0.06);
    // Freeze mid-impact so the hit flash + recoil (grendel) and the attacker lunge
    // (h1 stepping in) show statically. The fx systems no-op in the mock, so these
    // seeded ages don't advance.
    hitfx.acts.insert("h1".to_string(), 0.11);
    // Canned hit feedback so the floating numbers + flash are visible statically. This
    // is also the fixture for the two anchoring bugs: `wight` is not `enemies.first()`,
    // so its number used to print over hero slot 0, and grendel takes TWO at once —
    // an all-enemy sweep's numbers used to land on the identical pixel.
    let hit = |hitfx: &mut HitFx, target: &str, text: &str, color: Color, age: f32| {
        let stack = hitfx.items.iter().filter(|h| h.target == target).count() as u8;
        hitfx.items.push(Hit {
            target: target.into(),
            text: text.into(),
            color,
            age,
            scale: 1.0,
            stack,
        });
    };
    let red = Color::srgb(1.0, 0.5, 0.4);
    hit(&mut hitfx, "grendel", "-17", red, 0.06);
    hit(&mut hitfx, "grendel", "-9", red, 0.06);
    hit(&mut hitfx, "wight", "-23", red, 0.06);
    hit(&mut hitfx, "h3", "+12", Color::srgb(0.5, 1.0, 0.6), 0.0);
    // A KO, because EVERY fight ends with one and nothing could screenshot it: the killing
    // blow's own text is the last thing on screen before the tally, so what it looks like is
    // what "the end of a fight" looks like.
    hit(&mut hitfx, "wight", "KO!", Color::srgb(1.0, 0.35, 0.35), 0.05);
    // CR-9: a ganging pack shouts its mark. Seeded so the bubble is screenshottable
    // without standing up a server and waiting for a pack to converge on someone.
    hitfx.callouts.push(Callout {
        combatant_id: "grendel".into(),
        text: "The pack marks Hero 3!".into(),
        age: 0.0,
        ttl: 1.4,
        flashing: false,
    });
    let hero = |id: &str, hp, gauge, class: &str, back: bool| {
        let mut statuses = vec![format!("class:{class}")];
        if back {
            statuses.push("row:back".into());
        }
        CombatantView {
            id: id.into(),
            name: "Hero".into(),
            hp,
            max_hp: 40,
            gauge,
            is_player: true,
            player_id: Some("me".into()),
            level: 1,
            statuses,
        }
    };
    battle.battle_id = "mock".to_string();
    battle.your_ids = vec!["h1".into(), "h2".into(), "h3".into(), "h4".into()];
    battle.monster_combatant = Some("grendel".to_string());
    battle.active = Some("h1".to_string());
    battle.ready.insert("h1".to_string());
    battle.ready.insert("h3".to_string());
    battle.queued.insert(
        "h2".to_string(),
        Order { kind: QueuedKind::Attack, target: Some("grendel".into()) },
    );
    battle.queued.insert(
        "h4".to_string(),
        // ⚠️ A Phoenix Guard's own opener. It queued `power_strike` — which belongs to the
        // Hunter — so the fixture was drawing an order this hero cannot give.
        Order { kind: QueuedKind::Skill("silvered_strike"), target: Some("grendel".into()) },
    );
    battle.combatants = vec![
        // A Hunter + Phoenix Guard hold the front; a Psyker + Resonant sit the back row.
        // (Four classes, so the fixture exercises four different command menus.)
        //
        // ⚠️ **THE ACTIVE HERO IS THE HUNTER, AND THAT IS THE WHOLE POINT OF PUTTING IT
        // FIRST.** The resource hoop lies INSIDE the health ring, and the one moment it has to
        // survive is the moment the command wheel is open around the same body — which only
        // ever happens to `battle.active`. With an Explorer here (what this was) the crowded
        // case was unreachable in a capture and the hoop could only ever be photographed on
        // its own, out at the edge of the party, which is the easy half.
        hero("h1", 32, 1.0, "hunter", false),
        hero("h2", 40, 0.4, "psyker", true),
        hero("h3", 21, 1.0, "resonant", true),
        hero("h4", 36, 0.75, "phoenix_guard", false),
        CombatantView {
            id: "grendel".into(),
            // ⚠️ REAL CREATURE NAMES, because the sprite is resolved BY NAME. A battle
            // enemy's art comes from `creature_kind(&c.name)` -> `creature_frames`, so an
            // invented name like "Grendel" matches no folder, silently falls through to the
            // generic single-png billboard, and the fixture screenshots the one rendering
            // path the game no longer uses. Every foe here is a species with installed art.
            name: "Thornback Boar".into(),
            hp: 24,
            max_hp: 60,
            gauge: 0.65,
            is_player: false,
            player_id: None,
            level: 1,
            statuses: vec!["injured".into()],
        },
        // A second LIVE foe: the pack case, and the one whose numbers were mis-anchored.
        CombatantView {
            id: "wight".into(),
            name: "Bog Stinger".into(),
            hp: 4,
            max_hp: 48,
            gauge: 0.4,
            is_player: false,
            player_id: None,
            level: 1,
            statuses: vec!["injured".into(), "extremis".into()],
        },
        // A third foe, downed — shows the KO gray-out (death indicator).
        CombatantView {
            id: "stalker".into(),
            name: "Bog Ooze".into(),
            hp: 0,
            max_hp: 30,
            gauge: 0.0,
            is_player: false,
            player_id: None,
            level: 1,
            statuses: vec![],
        },
    ];
    let asked = party_flag().unwrap_or_default();
    for (c, class) in battle.combatants.iter_mut().filter(|c| c.is_player).zip(asked.split(',').filter(|k| !k.is_empty())) {
        c.statuses.retain(|s| !s.starts_with("class:"));
        c.statuses.push(format!("class:{class}"));
    }
    if let Some((kind, left)) = crate::flags::windup_flag() {
        roster.cut_off = (0.75, 0.5);
        roster.ability_knocks.insert("power_strike".into(), 0.35);
        let (broken, tell) = match kind.as_str() {
            "plates" => ("winding:50", "tell:plates:2:4"),
            "eye" => ("winding:0", "tell:eye"),
            "swell" => ("winding:0", "tell:swell"),
            "open" => ("level:4", meld_proto::trials::OPEN_TOKEN),
            _ => ("winding:0", "tell:jaws"),
        };
        for (id, gauge, tokens) in [("grendel", 0.0, vec![broken, tell]), ("wight", 0.86, vec!["level:4"])] {
            if let Some(c) = battle.combatants.iter_mut().find(|c| c.id == id) {
                (c.gauge, c.hp) = (gauge, c.max_hp / 2);
                c.statuses = tokens.into_iter().map(String::from).collect();
            }
        }
        battle.windups = vec![crate::turn_preview::WindupView {
            who: "grendel".into(),
            target: (!matches!(kind.as_str(), "all" | "swell")).then(|| "h2".into()),
            left,
            total: 3.0,
        }];
        if kind == "open" {
            battle.windups.clear();
        }
        if let Some(c) = battle.combatants.iter_mut().find(|c| c.id == "h2" && kind == "guarded") {
            c.statuses.push("braced".into());
        }
    }
    // Seed status effects so the floating status-icon layer (buffs + DoT debuffs,
    // cycling when multiple) can be screenshotted: h1 shielded+regenerating, h3
    // evading, Grendel both poisoned and burning (so its icon alternates).
    let add = |battle: &mut BattleData, id: &str, toks: &[&str]| {
        if let Some(c) = battle.combatants.iter_mut().find(|c| c.id == id) {
            c.statuses.extend(toks.iter().map(|s| s.to_string()));
        }
    };
    // Predator's Eye at its top tier, so the enemy ATB gauge under each foe's HP bar
    // (the one thing that tells you whose turn is coming) is in the frame.
    perks.0.hunter_intel = 3;
    add(&mut battle, "h1", &["barrier:2", "regen:3"]);
    // …and a deep one on a creature, so the lining is wide enough to READ in a capture.
    add(&mut battle, "h3", &["barrier:3"]);

    add(&mut battle, "h3", &["evasion:20", "hunted"]);
    if std::env::var("MELD_BATTLE").is_ok_and(|v| v == "ailing") {
        add(&mut battle, "h2", &["poison", "wasting", "web"]);
        add(&mut battle, "h3", &["row:back", "surrounded", "burn"]);
        add(&mut battle, "h4", &["hasted", "braced", "steadied"]);
        add(&mut battle, "wight", &["marked", "distracted", "blinded"]);
        add(&mut battle, "h1", &["paralyzed", "confused", "dread"]);
    }
    // THE RESOURCE HOOP, one of each kind it can draw: the Hunter's smooth Adrenaline (walked
    // up and spent by `mock_resource` below, since a still frame cannot show it filling) and
    // the Psyker's Focus, which is counted in whole slots and so wears division notches. A
    // class that banks nothing gets no hoop at all, which is most of this party — that is the
    // common case and it is in the same frame.
    add(&mut battle, "h1", &["adrenaline:50", "adrenaline_max:100"]);
    add(&mut battle, "h2", &["focus_slots:4", "focus:gravity_well:2", "focus:kinetic_aegis:1"]);
    // The turn-order bar's THIRD rail needs somebody on it, from both sides: a hero that
    // guarded (braced) and a creature fresh off a five-blow catch-up (surged). Without
    // these the fast lane is an empty rail in every screenshot, which reads as a stray
    // line rather than as a lane.
    add(&mut battle, "h4", &["braced"]);
    // The three things that happen to a fighter's place in the turn order, one of each so
    // all three are in the same frame: a creature HELD by a hit on its weakness, one knocked
    // backwards by a crit, and one pushed all the way back and left wide open.
    // ⚠️ Each on a body where it can actually be SEEN. The first cut put the recoil on
    // `wight`, which is on the fast rail with a white-hot flame sitting exactly where the
    // grey impact draws — the effect fired on 198 frames and was invisible in every capture.
    // And `stalker` is the fixture's KO'd creature, which the bar does not draw at all.
    add(&mut battle, "h2", &["pinned"]);
    add(&mut battle, "h4", &["staggered"]);
    add(&mut battle, "h2", &["wasting"]);
    add(&mut battle, "wight", &["surged", "streak:3"]);
    add(&mut battle, "h1", &["streak:4"]);
    // A FRENZIED creature, so the rage tint + swell have a subject in the fixture. It is
    // the condition a player most needs to spot across the arena and the one that had no
    // visual at all: `wight` reads red and stands larger than the boar beside it.
    add(&mut battle, "wight", &["frenzied"]);
    // A creature mid-TELEGRAPH, so the wind-up has a subject in the fixture. This is the
    // one mechanic in the game built to be reacted to, and until it had a visual it was a
    // line of text over a sprite that looked exactly as it had a moment earlier.
    hitfx.callouts.push(Callout {
        // On a LIVE body: `stalker` is the fixture's KO'd creature, and `react_to_conditions`
        // holds a downed sprite at rest, so a corpse telegraphing would show nothing and
        // read as the wind-up being broken.
        combatant_id: "grendel".into(),
        text: "THE DEPTHS RECLAIM!".into(),
        age: 0.9,
        ttl: 3.0,
        flashing: true,
    });
    // Grendel carries the Explorer's work too, so the new badges are screenshottable:
    // blazed by Trailblaze and distracted by Misdirection (the icon cycles through them).
    add(&mut battle, "grendel", &["poison", "burn", "marked", "distracted"]);
    // A pack reads as a pack: the leader draws its own art at 1.7x and the minion its
    // runt set — the two-character rule the overworld already follows. And one named
    // BOSS, so the fixture covers `boss_frames` (its own sprite set, drawn larger) and
    // now the boss lamp, none of which an invented name could ever reach.
    let boss = format!("boss:{}", crate::flags::boss_preview().unwrap_or("ironmaw".into()));
    add(&mut battle, "grendel", &["pack:leader", &boss]);
    add(&mut battle, "wight", &["pack:minion"]);
    // `MELD_BATTLE=coop` seeds a few joined allied parties so the surround layout
    // (each player's lineup on its own edge, enemies shrunk in the middle) can be
    // `coop2` and `coop3` seed one and two allies; `MELD_BATTLE=1` stays solo.
    let joined = match std::env::var("MELD_BATTLE").as_deref() {
        Ok("coop") => 7,
        Ok("coop3") => 5,
        Ok("coop2") => 3,
        _ => 0,
    };
    if joined > 0 {
        let ally = |id: &str, owner: &str, name: &str, class: &str, hp, gauge| CombatantView {
            id: id.into(),
            name: name.into(),
            hp,
            max_hp: 40,
            gauge,
            is_player: true,
            player_id: Some(owner.into()),
            level: 1,
            statuses: vec![format!("class:{class}")],
        };
        battle.combatants.extend([
            ally("a1", "ally_a", "Bram", "explorer", 34, 0.5),
            ally("a2", "ally_a", "Ivo", "psyker", 28, 0.2),
            ally("a3", "ally_a", "Sten", "resonant", 40, 0.9),
            ally("b1", "ally_b", "Wren", "psyker", 22, 0.7),
            ally("b2", "ally_b", "Cael", "explorer", 37, 0.35),
            ally("c1", "ally_c", "Doon", "resonant", 31, 0.6),
            ally("c2", "ally_c", "Fisk", "explorer", 40, 0.15),
        ].into_iter().take(joined));
    }
    let packs = match std::env::var("MELD_BATTLE").as_deref() {
        Ok("surrounded") => 1,
        Ok("surrounded3") => 2,
        Ok("surrounded4") => 3,
        _ => 0,
    };
    for front in 1..=packs {
        for (i, (kind, rank)) in [("Dune Wyrm", "pack:leader"), ("Bog Stinger", "pack:minion"), ("Bog Stinger", "row:back")]
            .into_iter()
            .enumerate()
        {
            battle.combatants.push(CombatantView {
                id: format!("late{front}{i}"),
                name: kind.into(),
                hp: 40 - 9 * i as i32,
                max_hp: 40,
                gauge: 0.1 + 0.2 * i as f64,
                is_player: false,
                player_id: None,
                level: 1,
                statuses: vec![format!("front:{front}"), rank.into()],
            });
        }
    }
    for c in &mut battle.combatants {
        if (c.is_player && packs > 0) || (!c.is_player && joined > 0) {
            c.statuses.push(meld_proto::statuses::SURROUNDED.into());
        }
    }
    // Pre-pick a target so the shimmering reticle is visible in a static screenshot
    // (in play it's set by tapping an enemy — see `battle_click_target`).
    target.selected = Some("grendel".to_string());
    next.set(Screen::Battle);
    if let Some(who) = crate::flags::elites_flag() {
        *hitfx = HitFx::default();
        for (c, name) in battle.combatants.iter_mut().filter(|c| !c.is_player).zip(who) {
            c.statuses = vec!["enc:elite".into()];
            if name.starts_with("Regenerating") {
                c.statuses.push("regen:1".into());
            }
            (c.name, c.hp) = (name, c.max_hp);
        }
    }
}

/// If an overlay-mockup flag is set, seed canned inventory/progress data and jump
/// to the overworld with that screen open — so the overlays are viewable on their
/// own without a server.
#[allow(clippy::too_many_arguments)]
/// Seed the extraction tally for a screenshot: a few stacks with real material keys so
/// the icons resolve, plus a piece of gear. Runs every frame under the flag and re-arms
/// itself, because the real tally rolls off on a timer — which is exactly long enough to
/// be gone by the time a capture lands.
/// `MELD_FX=<element>` — fire an ability's VFX on a loop in the battle mockup.
///
/// The mockup resolves nothing (no server, no engine), so the elemental bursts and the
/// screen wash are unreachable in a screenshot without this. That matters more than a
/// convenience: `make check` never boots the real Bevy app, so a WGSL error in
/// `ability_fx.wesl` compiles, tests green, and shows up as an invisible effect in front of
/// a player. This is the fixture that makes the shader observable.
///
/// `MELD_FX=all` walks every element in turn on a cadence, which is the one run that proves
/// each branch of the shader draws something — and something *different*.
/// `MELD_OPENING=ambush|surprise`: re-raise the opening card just under its own life, so
/// a capture at any moment catches it. See [`crate::flags::battle_opening_flag`].
pub(crate) fn mock_battle_opening(
    time: Res<Time>,
    feel: Res<crate::feel::BattleFeel>,
    mut open: ResMut<crate::battle::BattleOpening>,
    mut next_at: Local<f32>,
) {
    let Some(spec) = crate::flags::battle_opening_flag() else {
        return;
    };
    if !battle_mockup_flag() {
        return;
    }
    let now = time.elapsed_secs();
    if now < *next_at {
        return;
    }
    // Just under the card's own TTL, for the same reason the FX tour re-fires under the
    // burst's: a gap in the cadence reads as a broken card.
    *next_at = now + (feel.opening_ttl * 0.85).max(0.1);
    // Every word raises a card now — anything that is not an ambush or a surprise is the
    // ordinary bell, which has its own FIGHT! card since the grace beat otherwise reads as
    // the screen having frozen.
    open.raise(&spec);
}

/// Runs the clock of the mockup's trapped room, or holds it (`MELD_ROOM`).
pub(crate) fn mock_room(time: Res<Time>, mut battle: ResMut<BattleData>, mut struck: Local<f32>) {
    let Some((room, held)) = crate::flags::room_flag().filter(|_| battle_mockup_flag()) else { return };
    let now = time.elapsed_secs();
    let left = held.unwrap_or_else(|| (*struck + 3.0 - now).max(0.0));
    battle.bypass_change_detection().room_left = left;
    let once = room.act == meld_proto::rooms::Act::Crush && battle.room_beats > 0;
    if left <= 0.0 && now >= *struck + 3.0 && !once {
        *struck = now;
        battle.room_beats += 1;
    }
}

/// **DRAIN AND REFILL A RING, SO A CAPTURE CAN CATCH THE LIQUID MOVING.** The static fixture
/// holds every combatant at one HP forever, which means the two things the ring exists to show
/// — the red bed a hit opens and the green flowing back over it — are unreachable in a
/// screenshot, and the one reading nobody can infer from a still frame was the one never in
/// one. Walks a hero down in bites and then heals it back in one.
///
/// Same argument as `MELD_FX`'s cast tour and `MELD_TALLY`'s held haul.
pub(crate) fn mock_ring_liquid(
    time: Res<Time>,
    mut battle: ResMut<BattleData>,
    mut hitfx: ResMut<HitFx>,
    mut next_at: Local<f32>,
) {
    if !battle_mockup_flag() {
        return;
    }
    if crate::flags::downed_hero_flag() {
        for c in battle.combatants.iter_mut().filter(|c| c.id == "h2") {
            c.hp = 0;
        }
    }
    let now = time.elapsed_secs();
    if now < *next_at {
        return;
    }
    *next_at = now + 1.1;
    let Some(c) = battle.combatants.iter_mut().find(|c| c.id == "h1") else {
        return;
    };
    // Down in bites so the bed is open for most of the cycle, then back up in one so the heal
    // sweep is a distinct event rather than the mirror of the drain. It is walked all the way
    // into the DANGER band on purpose: the boil is the one ring state a healthy fixture can
    // never show, and it is the state a player most needs to catch out of the corner of an eye.
    if c.hp <= c.max_hp / 8 {
        c.hp = c.max_hp;
    } else {
        c.hp = (c.hp - c.max_hp / 6).max(1);
    }
    // …and step the body, because the other half of this is whether the ring TRAVELS with it.
    // A lunge is written onto the sprite and the ring is that sprite's sibling, so a capture
    // of a hero mid-step is the only thing that can show the two staying together.
    hitfx.acts.insert("h1".to_string(), 0.0);
    hitfx.act_target.insert("h1".to_string(), vec!["grendel".to_string()]);
}

pub(crate) fn mock_ghosts(mut roster: ResMut<PartyRoster>) {
    let alive = roster.heroes.len().saturating_sub(crate::flags::ghost_flag());
    if roster.heroes.iter().skip(alive).any(|h| h.hp > 0) {
        roster.heroes.iter_mut().skip(alive).for_each(|h| h.hp = 0);
    }
}

/// `MELD_SPLIT`: a slime of 90 is brought to 40, strains, is hit again for 16 and becomes two of 24,
/// or a fungus or a wolf winds up and there is one more of them.
pub(crate) fn mock_split(
    time: Res<Time>,
    mut battle: ResMut<BattleData>,
    mut hitfx: ResMut<HitFx>,
    mut before: Local<Option<CombatantView>>,
    mut was: Local<f32>,
) {
    use meld_proto::abilities::Grows;
    use meld_proto::statuses::{CALLED_TOKEN, HALVED_TOKEN, OFF_TOKEN};
    const BEGINS: f32 = 1.5;
    const AGAIN: f32 = 3.2;
    const LANDS: f32 = 4.5;
    let Some(by) = crate::flags::split_flag().filter(|_| battle_mockup_flag()) else { return };
    let now = time.elapsed_secs() % 8.0;
    let whole = before.get_or_insert_with(|| {
        let mut c = battle.combatants.iter().find(|c| c.id == "grendel").expect("the mockup's foe").clone();
        let kind = match by {
            Grows::Split => "Verdant Ooze",
            Grows::Spores => "Sporeling",
            Grows::Howl => "Tinder Wolf",
        };
        (c.name, c.hp, c.max_hp) = (kind.into(), 90, 90);
        c.statuses.clear();
        *was = 99.0;
        c
    });
    let crossed = |at: f32| *was < at && now >= at;
    let mut hurt = |battle: &mut BattleData, by: i32| {
        let c = battle.combatants.iter_mut().find(|c| c.id == whole.id).expect("it stands");
        c.hp -= by;
        let blow = crate::net::HitEffect {
            target: whole.id.clone(),
            kind: "damage".into(),
            amount: Some(by),
            hp_after: c.hp,
            crit: false,
            modifier: None,
            status: None,
        };
        crate::battle::push_hit_fx(&mut hitfx, &blow, false, 0.0);
    };
    if now < *was {
        battle.combatants.retain(|c| c.is_player);
        battle.combatants.push(whole.clone());
        battle.windups.clear();
    }
    if crossed(BEGINS) && by == Grows::Split {
        hurt(&mut battle, 50);
    }
    if crossed(AGAIN) && by == Grows::Split {
        hurt(&mut battle, 16);
    }
    if (BEGINS..LANDS).contains(&now) {
        let c = battle.combatants.iter_mut().find(|c| c.id == whole.id).expect("it stands");
        c.statuses = vec!["winding:0".into(), by.token()];
        let (left, total) = (LANDS - now, LANDS - BEGINS);
        battle.windups = vec![crate::turn_preview::WindupView { who: whole.id.clone(), target: None, left, total }];
    } else if crossed(LANDS) {
        battle.windups.clear();
        let one = battle.combatants.iter_mut().find(|c| c.id == whole.id).expect("it stands");
        one.statuses.clear();
        let mut other = one.clone();
        if by == Grows::Split {
            one.max_hp = one.hp;
            one.statuses.push(format!("{HALVED_TOKEN}1"));
            other = one.clone();
        } else {
            (other.hp, other.max_hp) = (50, 50);
        }
        other.id = "grendel-off-1".into();
        other.statuses.push(format!("{}{}", if by == Grows::Howl { CALLED_TOKEN } else { OFF_TOKEN }, whole.id));
        battle.combatants.push(other);
    }
    *was = now;
}

/// `MELD_FADING`: the fatal blow, the fall and what ends it, at the pace the server sets.
pub(crate) fn mock_fading(
    time: Res<Time>,
    mut battle: ResMut<BattleData>,
    mut hitfx: ResMut<HitFx>,
    mut graves: ResMut<crate::graves::Graves>,
    mut was: Local<f32>,
) {
    const FADE: f32 = 6.7;
    const SAVED_AT: f32 = 3.0;
    const OVERKILL: f32 = 0.1;
    const HP_LEFT: f32 = 0.4;
    let Some(which) = crate::flags::fading_flag().filter(|_| battle_mockup_flag()) else { return };
    let (id, saved) = match which.as_str() {
        "creature" => ("grendel", false),
        "saved" => ("h4", true),
        _ => ("h4", false),
    };
    let clock = time.elapsed_secs() % (FADE + 4.0);
    let now = crate::flags::fading_held().unwrap_or(clock);
    let crossed = |at: f32| *was < at && now >= at;
    if let Some(age) = crate::flags::fading_held().and_then(|_| graves.fell.get_mut(id)) {
        *age = now - FADE;
    }
    let Some(c) = battle.combatants.iter_mut().find(|c| c.id == id) else { return };
    c.statuses.retain(|s| !s.starts_with("fading:"));
    c.statuses.retain(|s| !["staggered", "pinned", "braced"].contains(&s.as_str()));
    let up = saved && now >= SAVED_AT;
    let left = if up { FADE - SAVED_AT } else { (FADE - now).max(0.0) };
    let life = (c.max_hp as f32 * HP_LEFT * left / FADE).ceil() as i32;
    c.hp = life + if up { c.max_hp / 4 } else { 0 };
    if !up && left > 0.0 {
        let below = c.max_hp as f32 * (1.0 - (1.0 - OVERKILL) * left / FADE);
        c.statuses.push(format!("fading:{}:{}", (left * 1000.0) as i32, below as i32));
    }
    hitfx.items.iter_mut().filter(|h| h.target == id).for_each(|h| h.age += time.delta_secs());
    hitfx.items.retain(|h| h.target != id || h.age < 1.2);
    let mut say = |kind: &str, amount: i32, status: Option<&str>| {
        let e = crate::net::HitEffect {
            target: id.into(),
            kind: kind.into(),
            amount: Some(amount),
            hp_after: 0,
            crit: false,
            modifier: None,
            status: status.map(str::to_string),
        };
        crate::battle::push_hit_fx(&mut hitfx, &e, false, 0.0);
    };
    if now < *was {
        say("damage", (c.max_hp as f32 * (HP_LEFT + OVERKILL)) as i32, None);
        say("status_applied", 0, Some(meld_proto::statuses::FADING));
    } else if saved && crossed(SAVED_AT) {
        say("heal", c.max_hp / 4, None);
        say("status_applied", 0, Some(meld_proto::statuses::SAVED));
    } else if !saved && crossed(FADE) {
        say("ko", 0, None);
    }
    *was = now;
}

/// **BANK IT AND SPEND IT, ON A LOOP.** The resource hoop exists to be WATCHED FILLING, and
/// the static mockup sets its statuses once — so the three states worth a screenshot (climbing,
/// at capacity with its light running round, and the flash of a skill spending it) were all
/// unreachable, and the only thing a capture could ever show was one arc holding still. Walks
/// the Hunter's Adrenaline up in swings and then spends it in one.
///
/// Same argument as `mock_ring_liquid`'s drain, `MELD_FX`'s cast tour and `MELD_TALLY`'s held
/// haul: a capture is one frame at an arbitrary moment.
pub(crate) fn mock_resource(
    time: Res<Time>,
    mut battle: ResMut<BattleData>,
    mut next_at: Local<f32>,
) {
    if !battle_mockup_flag() {
        return;
    }
    let now = time.elapsed_secs();
    if now < *next_at {
        return;
    }
    // Slower than the health ring's cycle so the two readouts are never in step: a hoop that
    // moved on the same beat as the pool beside it would look like one effect, not two.
    *next_at = now + 1.4;
    let Some(c) = battle.combatants.iter_mut().find(|c| c.id == "h1") else {
        return;
    };
    let banked = crate::status_num(&c.statuses, "adrenaline:");
    // Up in swings (25 a basic attack, as the Hunter really banks it) and down in one, because
    // a spend is a single event and the flash that marks it has to read as one.
    let next = if banked >= 100 { 20 } else { (banked + 25).min(100) };
    c.statuses.retain(|s| !s.starts_with("adrenaline:"));
    c.statuses.push(format!("adrenaline:{next}"));
}

/// **RE-FIRE THE RECOIL SO A CAPTURE CAN CATCH IT.** A knock backwards is a punch that lasts
/// under half a second by design, and the static fixture sets its status once — so every
/// screenshot of the turn bar was taken after it had already faded, and the one effect that
/// cannot be inferred from a still frame was the one effect never in one. Toggled off and on
/// under its own TTL, because the client starts the punch on the status's RISING edge.
///
/// Same argument as `MELD_FX`'s cast tour and `MELD_TALLY`'s held haul: a capture is one
/// frame at an arbitrary moment.
pub(crate) fn mock_turn_recoil(
    time: Res<Time>,
    mut battle: ResMut<BattleData>,
    mut next_at: Local<f32>,
) {
    if !battle_mockup_flag() {
        return;
    }
    let now = time.elapsed_secs();
    if now < *next_at {
        return;
    }
    *next_at = now + 0.7;
    let Some(c) = battle.combatants.iter_mut().find(|c| c.id == "grendel") else {
        return;
    };
    // Off and straight back on: the rising edge is what the bar watches for.
    if c.statuses.iter().any(|s| s == "recoil") {
        c.statuses.retain(|s| s != "recoil");
    } else {
        c.statuses.push("recoil".to_string());
    }
}

pub(crate) fn mock_battle_fx(
    time: Res<Time>,
    mut fx: ResMut<crate::battle_fx::BattleFx>,
    mut next_at: Local<f32>,
    mut step: Local<usize>,
) {
    let Some(spec) = crate::flags::battle_fx_flag() else {
        return;
    };
    if !battle_mockup_flag() {
        return;
    }
    let now = time.elapsed_secs();
    if now < *next_at {
        return;
    }
    // Just UNDER the burst's own TTL, so there is always something on screen: a capture
    // is a single frame at an arbitrary moment, and a cadence longer than the effect means
    // most screenshots catch the gap between two of them and report the shader as broken.
    *next_at = now + 0.45;

    use meld_proto::enums::DamageType as D;
    // Every element the shader has a branch for, in the order the WGSL declares them, so
    // `=all` reads as a tour of the file rather than an arbitrary shuffle.
    const TOUR: [(&str, D); 13] = [
        ("slash", D::Slash),
        ("blunt", D::Blunt),
        ("pierce", D::Pierce),
        ("fire", D::Fire),
        ("ice", D::Ice),
        ("lightning", D::Lightning),
        ("water", D::Water),
        ("wind", D::Wind),
        ("earth", D::Earth),
        ("mind", D::Mind),
        ("poison", D::Poison),
        ("celestial", D::Celestial),
        ("shadow", D::Shadow),
    ];
    let ty = if spec.eq_ignore_ascii_case("all") {
        let (name, ty) = TOUR[*step % TOUR.len()];
        *step += 1;
        info!("MELD_FX: {name}");
        ty
    } else {
        match TOUR.iter().find(|(n, _)| spec.eq_ignore_ascii_case(n)) {
            Some((_, ty)) => *ty,
            None => {
                warn!("MELD_FX: no such element `{spec}` — try one of {:?} or `all`",
                    TOUR.map(|(n, _)| n));
                return;
            }
        }
    };
    // The mockup's two live foes and one hero, so a single frame shows the burst over a
    // creature AND over a hero — and three targets is the bar for the screen wash, which
    // is the half that cannot be seen any other way.
    crate::battle_fx::queue_cast(
        &mut fx,
        Some(ty),
        &[
            ("grendel".to_string(), 34, 60),
            ("wight".to_string(), 21, 48),
            ("h3".to_string(), 14, 40),
        ],
        false, 0.0,
    );
}

pub(crate) fn mock_tally_setup(mut report: ResMut<LootReport>) {
    if !crate::flags::tally_preview_flag() {
        return;
    }
    if report.active && report.elapsed < 1.0 {
        return;
    }
    *report = LootReport {
        active: true,
        title: "Extracted".to_string(),
        xp: Some(248),
        // Seeded so `MELD_TALLY` shows a gain line and the penalty line side by side —
        // the point of the flag is catching a breakdown that reads wrong.
        xp_base: 165,
        xp_bonuses: vec![
            ("OUTMATCHED".to_string(), 35),
            ("FLAWLESS".to_string(), 25),
            ("OUTGROWN".to_string(), -10),
        ],
        chits: 137,
        items: vec![
            ("bloom_herb".to_string(), 7),
            ("heartoak_bark".to_string(), 4),
            ("myconid_cap".to_string(), 2),
            ("town_portal".to_string(), 1),
        ],
        // One of each tier, so `?tally` shows what the two words look like side by side —
        // the whole point of the screenshot flag is catching a warning that reads wrong.
        gear: vec![
            ("Rare Dune Ingot Blade".to_string(), meld_proto::enums::Insurance::Ephemeral),
            ("Epic Warden's Cuirass".to_string(), meld_proto::enums::Insurance::Insured),
            ("Legendary Frostforged Greatblade".to_string(), meld_proto::enums::Insurance::Standard),
        ],
        worn: vec![(
            "Kestrel".to_string(),
            30,
            vec!["Legendary Ashfall Warblade of Fury".to_string()],
        )],
        elapsed: 0.0,
        gate_return: false,
        boss: false,
        floor: None,
    };
}

pub(crate) fn mock_screen_setup(
    mut end: ResMut<EndInfo>,
    mut roster: ResMut<PartyRoster>,
    mut next: ResMut<NextState<Screen>>,
) {
    let Some(card) = crate::flags::screen_flag() else { return };
    if card == crate::ending::ENDING {
        let party = [("Kestrel", "explorer"), ("Mara", "hunter"), ("Osric", "phoenix_guard"), ("Wren", "resonant")];
        roster.heroes = party
            .map(|(name, class)| meld_client::net::HeroLine {
                name: name.into(),
                class_key: class.into(),
                level: 120,
                str_: 0,
                mnd: 0,
                dex: 0,
                wll: 0,
                max_hp: 1,
                hp: 1,
                xp: 0,
                xp_to_next: 1,
                back_row: false,
                afflictions: Vec::new(),
            })
            .into();
    }
    next.set(match card.as_str() {
        "lobby" => Screen::Lobby,
        "descend" => Screen::Descending,
        "field" => Screen::Overworld,
        _ => Screen::Ended,
    });
    let died = card == "died";
    *end = EndInfo {
        outcome: card,
        banked: 14,
        chits: 137,
        gear: 2,
        haul: Vec::new(),
        guided: false,
        waiting: false,
        worn: if died {
            vec![("Kestrel".into(), 30, vec!["Ashfall Warblade of Fury".into()]), ("Mara".into(), 30, Vec::new())]
        } else {
            Vec::new()
        },
    };
}

pub(crate) fn mock_overlay_setup(
    mut overlay: ResMut<Overlay>,
    mut tab: ResMut<OverlayTab>,
    mut inv: ResMut<InventoryData>,
    mut prog: ResMut<ProgressData>,
    mut world: ResMut<Overworld>,
    mut levelup: ResMut<LevelUpQueue>,
    mut roster: ResMut<PartyRoster>,
    mut stats: ResMut<RunStats>,
    mut backpack: ResMut<RunBackpack>,
    mut picker: ResMut<EquipPicker>,
    mut unlocks: ResMut<UnlocksRes>,
    mut bounties: ResMut<BountyData>,
    mut main_menu: ResMut<MainMenu>,
    mut next: ResMut<NextState<Screen>>,
) {
    // AD-4: `MELD_MENU=quests` needs an account that owns the Den and a board with
    // something on it. There is no server here, so both are staged: the Hunter is what
    // makes the nav row exist at all, and a board with no contracts on it says nothing
    // about how a contract reads.
    if menu_flag().as_deref() == Some("quests") {
        unlocks.owned = vec!["class_explorer".into(), "party_slot_2".into(), "class_hunter".into()];
        let mark = |name: &str, boss: &str, dist: i32, venue: &str, state: &str, secs: i64| {
            crate::net::BountyLine {
                bounty_id: format!("mock-{name}"),
                state: state.to_string(),
                mark_name: name.to_string(),
                boss_kind: boss.to_string(),
                distance: dist,
                venue: venue.to_string(),
                where_to_look: if venue == "dungeon" {
                    format!("Waiting at the bottom of a descent past d{dist}, in the ashfall.")
                } else {
                    format!("Sighted at d{dist} in the desert, in the open.")
                },
                power: 3.75,
                expires_in_secs: secs,
                reward_chits: 465,
                reward_material: "sun_scarab_husk".into(),
                reward_material_qty: 3,
                reward_gear: true,
                reward_rank_xp: 112,
            }
        };
        *bounties = BountyData {
            rank: 1,
            rank_title: meld_proto::bounties::rank_title(1).to_string(),
            rank_xp_to_next: 38,
            notice: String::new(),
            active: vec![
                mark("Ironmaw the Unburied", "ironmaw", 231, "overworld", "active", 47_000),
                mark("Pyrewarden of Nine Wounds", "pyrewarden", 268, "dungeon", "active", 12_400),
                mark("Choirmother Who Waits", "choirmother", 204, "overworld", "completed", 0),
            ],
            history: vec![
                mark("Rustfang the Sundered", "rustfang", 140, "overworld", "claimed", 0),
                mark("Gloamhound That Came Back", "gloamhound", 155, "dungeon", "expired", 0),
            ],
            loaded: true,
        };
    }
    if let Some(u) = crate::flags::style_flag().and_then(|s| meld_proto::styles::style(&s)).and_then(|s| s.unlock) {
        unlocks.owned.push(u.into());
    }
    // Open the cascade at a given depth for screenshots.
    if let Some(spec) = menu_flag() {
        let (section, pane) = match spec.as_str() {
            "items" => (Some(MenuSection::Items), None),
            "equipment" => (Some(MenuSection::Equipment), None),
            "materials" => (Some(MenuSection::Materials), None),
            "map" => (Some(MenuSection::Map), None),
            "guide" => (Some(MenuSection::Guide), None),
            "sound" => (Some(MenuSection::Sound), None),
            "look" => (Some(MenuSection::Look), None),
            "tactics" => (Some(MenuSection::Tactics), None),
            "quests" => (Some(MenuSection::Quests), None),
            "party.abilities" => (Some(MenuSection::Party), Some(MenuPane::Abilities)),
            "party.equipment" => (Some(MenuSection::Party), Some(MenuPane::Equipment)),
            _ => (Some(MenuSection::Party), None),
        };
        main_menu.section = section;
        main_menu.in_nav = false;
        main_menu.pane = pane;
    }
    // CL-1: queue an unlock banner with no server behind it, and show the roster
    // with only what a fresh account owns, so both surfaces are screenshottable.
    if let Some(key) = unlock_mockup_flag() {
        if let Some(def) = meld_proto::unlocks::unlock(&key) {
            let owned: Vec<String> = meld_proto::unlocks::starting_unlocks()
                .iter()
                .map(|s| s.to_string())
                .collect();
            unlocks.pending.push_back(crate::net::UnlockLine {
                key: def.key.to_string(),
                name: def.name.to_string(),
                kind: match def.kind {
                    meld_proto::unlocks::UnlockKind::PartySlot(_) => "party_slot".into(),
                    meld_proto::unlocks::UnlockKind::Class(_) => "class".into(),
                    meld_proto::unlocks::UnlockKind::Title => "title".into(),
                    meld_proto::unlocks::UnlockKind::Style => "style".into(),
                    meld_proto::unlocks::UnlockKind::Companion => "companion".into(),
                    meld_proto::unlocks::UnlockKind::Delve => "delve".into(),
                    meld_proto::unlocks::UnlockKind::DelveCondition(_) => "condition".into(),
                },
                class_key: match def.kind {
                    meld_proto::unlocks::UnlockKind::Class(c) => {
                        Some(meld_proto::equipment::class_key(c).to_string())
                    }
                    _ => None,
                },
                slot: match def.kind {
                    meld_proto::unlocks::UnlockKind::PartySlot(n) => Some(n),
                    _ => None,
                },
                trigger_text: def.trigger_text.to_string(),
                banner: def.banner.to_string(),
            });
            roster.locked = crate::overlays::locked_roster_lines(&owned);
            roster.party_slots = meld_proto::unlocks::party_slots(&owned);
            unlocks.owned = owned;
            unlocks.loaded = true;
            unlocks.hold = true;
        }
    }
    if inventory_mockup_flag() {
        inv.loaded = true;
        // AD-2 depth lines, so the party screen's synergy/combo block is visible in
        // mock frames the way the server would describe it.
        roster.synergies = vec![meld_client::net::DepthLine {
            name: "Blood and Balm".into(),
            detail: "every hero gains 3 Regen".into(),
            description: "A kit that pays in blood pairs with one that gives it back.".into(),
            bonus_pct: 0,
        }];
        roster.combos = vec![meld_client::net::DepthLine {
            name: "Cut the Snare".into(),
            detail: "Snare (Hunter) then Backstab (Shifter)".into(),
            description: "Snare a foe, then Backstab it.".into(),
            bonus_pct: 60,
        }];
        // Seed a party roster so the party screen (+ formation toggle) is visible.
        let level = crate::flags::hero_level_flag();
        let hero = |name: &str, class: &str, back_row| meld_client::net::HeroLine {
            afflictions: Vec::new(),
            name: name.into(),
            class_key: class.into(),
            level,
            str_: 24,
            mnd: 4,
            dex: 12,
            wll: 20,
            max_hp: 40,
            hp: 40,
            xp: 0,
            xp_to_next: 80,
            back_row,
        };
        roster.heroes = vec![
            hero("Rurik", "explorer", false),
            hero("Ivo", "psyker", true),
            hero("Sten", "resonant", true),
            hero("Bram", "explorer", false),
        ];
        inv.chits = 1240;
        // Real material keys (match `resource_<key>.png`) so the Items tab shows
        // their harvest-node sprites; `bloom_salve` has no node art and exercises
        // the glyph fallback.
        inv.materials = vec![
            ("bloom_herb".into(), 7),
            ("heartoak_bark".into(), 3),
            ("dune_iron".into(), 5),
            ("bloom_salve".into(), 2),
        ];
        inv.pending = vec![("bloom_herb".into(), 2)];
        inv.gear = vec![
            // A heavy chest piece the demo's non-Iron-Hull lead cannot wear, so the
            // Equip tab shows a class-blocked row (GR-5) in demo frames.
            GearLine {
                gear_id: "mock-unique".into(),
                name: "Reaver's Edge".into(),
                slot: "chest".into(),
                class_key: String::new(),
                insurance: "insured".into(),
                family: String::new(),
                armor_weight: "medium".into(),
                affixes: vec![meld_proto::affixes::Affix {
                    key: "atk".into(),
                    magnitude: 22,
                    element: None,
                    ally_class: None,
                }],
                unique_key: "reaver_edge".into(),
                set_key: String::new(),
                tier: 11,
                equipped_hero_slot: None,
                max_durability: 100,
                base_max_durability: 100,
                atk_bonus: 0,
                def_bonus: 0,
                spd_bonus: 0,
                reroll_cost: 3,
                ..Default::default()
            },
            GearLine {
                gear_id: "mock-legendary".into(),
                name: "Legendary Warblade of the Bulwark".into(),
                slot: "chest".into(),
                class_key: String::new(),
                insurance: "insured".into(),
                family: String::new(),
                armor_weight: "medium".into(),
                affixes: vec![
                    meld_proto::affixes::Affix {
                        key: "barrier".into(),
                        magnitude: 14,
                        element: None,
                        ally_class: None,
                    },
                    meld_proto::affixes::Affix {
                        key: "resist".into(),
                        magnitude: 24,
                        element: Some("FIRE".into()),
                        ally_class: None,
                    },
                    meld_proto::affixes::Affix {
                        key: "ally_atk".into(),
                        magnitude: 5,
                        element: None,
                        ally_class: Some("resonant".into()),
                    },
                ],
                unique_key: String::new(),
                set_key: "kiln_chorus".into(),
                tier: 9,
                equipped_hero_slot: None,
                max_durability: 90,
                base_max_durability: 90,
                atk_bonus: 0,
                def_bonus: 11,
                spd_bonus: 0,
                reroll_cost: 3,
                ..Default::default()
            },
            GearLine {
                gear_id: "mock-plate".into(),
                name: "Bulwark Plate".into(),
                slot: "chest".into(),
                class_key: String::new(),
                insurance: "insured".into(),
                family: String::new(),
                armor_weight: "heavy".into(),
                affixes: Vec::new(),
                unique_key: String::new(),
                set_key: String::new(),
                tier: 3,
                equipped_hero_slot: None,
                max_durability: 70,
                base_max_durability: 70,
                atk_bonus: 0,
                def_bonus: 6,
                spd_bonus: 0,
                reroll_cost: 3,
                ..Default::default()
            },
            GearLine {
                gear_id: "mock-weapon".into(),
                name: "Chipped Blade".into(),
                slot: "main_hand".into(),
                class_key: String::new(),
                insurance: "insured".into(),
                family: "sword".into(),
                armor_weight: String::new(),
                affixes: Vec::new(),
                unique_key: String::new(),
                set_key: String::new(),
                tier: 0,
                equipped_hero_slot: Some(0),
                max_durability: 90,
                base_max_durability: 100,
                atk_bonus: 3,
                def_bonus: 0,
                spd_bonus: 0,
                reroll_cost: 3,
                ..Default::default()
            },
            GearLine {
                gear_id: "mock-accessory".into(),
                name: "Duneglass Charm".into(),
                slot: "accessory".into(),
                class_key: "explorer".into(),
                insurance: "ephemeral".into(),
                family: String::new(),
                armor_weight: String::new(),
                affixes: Vec::new(),
                unique_key: String::new(),
                set_key: String::new(),
                tier: 3,
                equipped_hero_slot: None,
                max_durability: 60,
                base_max_durability: 60,
                atk_bonus: 0,
                def_bonus: 0,
                spd_bonus: 1,
                reroll_cost: 9,
                ..Default::default()
            },
        ];
        // Seed the run readouts that moved off the HUD into the Status tab, and open
        // there so `MELD_INVENTORY` screenshots the distance/biome/backpack-in-menu.
        stats.distance = 342;
        stats.tier = 3;
        stats.biome = "Ashfall".into();
        backpack.items = vec![
            ("town_portal".into(), 2),
            ("bloom_herb".into(), 7),
            ("cinder_ore".into(), 4),
            ("bulwark_tonic".into(), 3),
            ("elixir".into(), 1),
        ];
        backpack.chits = 1240;
        backpack.gear = vec![("Duneglass Charm".into(), 0)];
        // Pouches deliberately UNEVEN — one hero loaded, one with a single potion, two
        // empty. The Party Inventory column is meant to answer "who is carrying the
        // heals" at a glance, and a screenshot where every pouch matches cannot show
        // whether it does.
        backpack.pouch_capacity = 10;
        backpack.pouches = vec![
            vec![("bloom_salve".into(), 4), ("ghostdust".into(), 1)],
            vec![("bloom_salve".into(), 1)],
            vec![],
            vec![],
        ];
        overlay.kind = Some(OverlayKind::Inventory);
        *tab = OverlayTab::Status;
        // `MELD_INVENTORY_TAB=equip` lands on the Equip tab with a category picker
        // already open, which is the only place gear rows (and their class-block
        // labels) render.
        match inventory_tab_flag().as_deref() {
            Some("equip") => {
                *tab = OverlayTab::Equip;
                picker.category = Some("chest");
            }
            Some("items") => *tab = OverlayTab::Items,
            _ => {}
        }
    } else if levelup_mockup_flag() {
        prog.loaded = true;
        prog.skills = vec![
            SkillLine { kind: "alchemy".into(), level: 3, xp: 245 },
            SkillLine { kind: "forging".into(), level: 2, xp: 130 },
            SkillLine { kind: "gatekeeping".into(), level: 1, xp: 20 },
        ];
        prog.classes = vec!["explorer".into(), "dragoon".into()];
        overlay.kind = Some(OverlayKind::LevelUp);
    } else if levelup_anim_mockup_flag() {
        use meld_client::net::HeroLevelUpLine;
        levelup.run_level = 5;
        levelup.hold = true; // demo: hold each hero on screen for screenshots
        for (key, effect) in [
            ("field_dressing", "heals 14% of the target's max HP"),
            ("gravity", "every Psyker turn while held: the crushed target's gauge fills at 50% speed while both are held"),
            ("kinetic_aegis", "every Psyker turn while held: puts back a broken plate, up to 1 a stack"),
            ("shield", "every Psyker turn while held: 1 metal plate on whichever hero has the fewest"),
            ("mind_spike", "every Psyker turn while held: 0.9× damage, ignoring armour"),
            ("resonant_wake", "0.95× damage to EVERY enemy · 20% of its turn each · sound, so a back rank is no protection"),
            ("mug", "1.35× damage · 60% of its turn · 6 chits per tier"),
        ] {
            roster.ability_effects.insert(key.into(), effect.into());
        }
        levelup.pending.extend([
            HeroLevelUpLine {
                name: "Rurik".into(),
                class_key: "explorer".into(),
                level_before: 4,
                level: 5,
                max_hp: (52, 62),
                str_: (24, 27),
                mnd: (4, 4),
                dex: (12, 13),
                wll: (20, 22),
            },
            HeroLevelUpLine {
                name: "Yselle".into(),
                class_key: "psyker".into(),
                level_before: 4,
                level: 10,
                max_hp: (42, 46),
                str_: (6, 6),
                mnd: (32, 36),
                dex: (14, 15),
                wll: (12, 13),
            },
            HeroLevelUpLine {
                name: "Bram".into(),
                class_key: "iron_hull".into(),
                level_before: 74,
                level: 75,
                max_hp: (610, 618),
                str_: (92, 93),
                mnd: (30, 30),
                dex: (120, 122),
                wll: (96, 97),
            },
            HeroLevelUpLine {
                name: "Sable".into(),
                class_key: "shifter".into(),
                level_before: 34,
                level: 35,
                max_hp: (210, 214),
                str_: (60, 62),
                mnd: (20, 20),
                dex: (88, 91),
                wll: (31, 32),
            },
            HeroLevelUpLine {
                name: "Odo".into(),
                class_key: "hunter".into(),
                level_before: 11,
                level: 12,
                max_hp: (110, 116),
                str_: (40, 43),
                mnd: (8, 8),
                dex: (22, 23),
                wll: (30, 32),
            },
        ]);
    } else {
        return;
    }
    // A minimal overworld behind the overlay.
    world.entities.insert("me".into(), OwEntity::player(0.0, 0.0));
    world.entities.insert("grendel".into(), OwEntity::monster(10.0, 0.0, "forest_bloom_stalker", "beast"));
    world.entities.insert("portal".into(), OwEntity::portal(14.0, 0.0));
    next.set(Screen::Overworld);
}

/// Land a Shift on a loop so its debris can be captured (`MELD_SHIFT=<biome>`).
///
/// It seeds the burst on a band THROUGH the camera rather than on authored coordinates:
/// the mockup has no server and therefore no region, and a fixture that lands the effect
/// somewhere the capture is not pointing is a fixture that reports a working shader as
/// broken — the same trap the turn bar's impact fixture records one system over.
pub(crate) fn mock_shift(
    time: Res<Time>,
    mut fx: ResMut<crate::world_fx::WorldFx>,
    cam: Query<&Transform, With<Camera3d>>,
    mut next_at: Local<f32>,
) {
    let Some(spec) = crate::flags::shift_mock_flag() else {
        return;
    };
    let now = time.elapsed_secs();
    if now < *next_at {
        return;
    }
    // Under the emitters' own TTL, for the reason `mock_battle_fx` re-fires under the
    // burst's: most single frames would otherwise catch the gap between two landings.
    *next_at = now + 2.2;

    let Some(t) = cam.iter().next() else {
        return;
    };
    let at = Vec2::new(t.translation.x, t.translation.z);
    let r = at.length().max(60.0);
    // `MELD_SHIFT=<to>` or `<from>:<to>`. The pair matters for this effect: the throw wears
    // the departing biome and the fall wears the arriving one, so a fixture with only one
    // of them can only ever show half the change.
    let (from, biome) = match spec.split_once(':') {
        Some((f, t)) => (f, t),
        None if spec == "1" => ("forest", "ashfall"),
        None => ("forest", spec.as_str()),
    };
    // ⚠️ **THE FIXTURE'S REGION MUST NOT CLIP THE VIEW.** A synthetic band of ±90 units
    // around the party's own radius is far smaller than a real Shift's, and `dust_points`
    // correctly drops every candidate outside it — so the far half of the ground was refused
    // and the effect drew across the bottom of the screen only. That reads exactly like a
    // broken effect and is a broken FIXTURE; the region clipping has its own unit tests.
    fx.shifts.push(crate::world_fx::ShiftBurst {
        inner: (r - 600.0).max(0.0),
        outer: r + 600.0,
        arc_center: at.y.atan2(at.x),
        arc_half: std::f32::consts::PI,
        rgb_from: Vec3::from(meld_proto::regions::biome_rgb(from)),
        rgb_to: Vec3::from(meld_proto::regions::biome_rgb(biome)),
    });
}

/// Cycle a hero's Barrier and catch-up so `UX-29`'s bursts can be captured (`MELD_STATES=1`).
///
/// They fire on an EDGE — a Barrier raised, a Barrier broken, a surge landing — and the
/// static battle mockup sets its statuses once and never moves them, so every one of these
/// is unreachable in a still frame without something to move them. Same argument as
/// `mock_ring_liquid`, which drains and refills a hero for exactly this reason.
pub(crate) fn mock_states(
    time: Res<Time>,
    mut battle: ResMut<crate::BattleData>,
    mut next_at: Local<f32>,
    mut step: Local<usize>,
) {
    if std::env::var("MELD_STATES").is_err() || !battle_mockup_flag() {
        return;
    }
    let now = time.elapsed_secs();
    if now < *next_at {
        return;
    }
    // Just UNDER the bursts' own lives, for the reason `mock_battle_fx` re-fires under the
    // impact's: a capture is one frame at an arbitrary moment, and a cadence longer than the
    // effect means most screenshots catch the gap and report the burst as missing.
    *next_at = now + 0.8;
    let Some(c) = battle.combatants.iter_mut().find(|c| c.is_player) else {
        return;
    };
    c.statuses.retain(|s| !s.starts_with("barrier:") && s != "surged");
    match *step % 3 {
        // Raised, then broken, then a catch-up — the three edges in the order a fight
        // actually produces them.
        0 => c.statuses.push("barrier:3".into()),
        1 => {}
        _ => c.statuses.push("surged".into()),
    }
    *step += 1;
}

/// `MELD_AIM=attack|skill|heal` opens the mockup with an order already being AIMED, so the
/// targeting orbs — their intent colour, the light they throw, the dim ones marking the other
/// legal choices — can be looked at in a still frame. In play this state lives between two key
/// presses, and the mockup resolves nothing and would never enter it.
///
/// ⚠️ **IT CANNOT BE DONE AT STARTUP, which is where the rest of the mockup is built.**
/// `mock_battle_setup` only ASKS for `Screen::Battle`; the transition lands a frame later and
/// `enter_battle` resets the menu to its root on the way in, so an order begun before that is
/// wiped before anything draws — a fixture that silently does nothing, which is exactly the
/// failure mode `MELD_GEAR_TIER` and `MELD_WIN` are recorded here for. It runs in Update and
/// spends itself once the picker is actually open.
pub(crate) fn mock_aim(
    mut battle: ResMut<BattleData>,
    mut menu: ResMut<BattleMenu>,
    mut tutorial_run: ResMut<TutorialRun>,
    mut done: Local<bool>,
) {
    if *done || !battle_mockup_flag() {
        return;
    }
    let Some(aim) = crate::flags::aim_flag() else {
        *done = true;
        return;
    };
    if battle.combatants.is_empty() {
        return;
    }
    let kind = match aim.as_str() {
        // A mend is aimed at the PARTY, so this is also the fixture for a hero wearing an orb
        // — the half of the picker that had no body to land on until heroes got one.
        "heal" => QueuedKind::Skill("transfuse"),
        "skill" => QueuedKind::Skill("power_strike"),
        _ => QueuedKind::Attack,
    };
    battle.active = Some("h1".to_string());
    crate::battle::begin_order(&mut battle, &mut menu, "h1", kind, &mut tutorial_run);
    // Only a picker that actually OPENED counts as spent: `begin_order` queues outright when
    // exactly one target is legal, and retrying then would re-queue every frame forever.
    if menu.level == MenuLevel::Target {
        menu.cursor = usize::from(crate::flags::windup_flag().is_some_and(|(kind, _)| kind != "swell") && aim == "attack");
        *done = true;
    }
}

/// Seconds.
const WORDS_WINDOW: f32 = 12.0;
const WORDS_LOOP: f32 = 17.0;

/// As coarse as the server: whole seconds left, progress in tenths.
fn words_script(row: &crate::boss_words::Row, at: f32, answered: bool) -> (f32, f32, crate::boss_words::Phase) {
    use crate::boss_words::{Kind, Phase};
    if row.kind == Kind::Burrow {
        let (_, driven, rose, left) = crate::burial::dig_script(at, answered);
        let over = driven + rose >= 3;
        let phase = if !over { Phase::Open } else if answered { Phase::Answered } else { Phase::Missed };
        return ((driven + rose) as f32 / 3.0, left, phase);
    }
    let left = if row.kind == Kind::Shade { 1.0 } else { (WORDS_WINDOW - at).max(0.0).ceil() / WORDS_WINDOW };
    // Answered by leaving them alone.
    let restraint = matches!(row.kind, Kind::Fire | Kind::Hush | Kind::Echo);
    let steps: &[f32] = match (row.kind, answered) {
        (Kind::Thorn | Kind::Fold | Kind::Seat | Kind::Chase, _) => &[],
        (Kind::Chain | Kind::Haunt, true) => &[5.5, 9.0],
        (Kind::Haunt, false) => &[7.5],
        (Kind::Chain | Kind::Wings, false) => &[5.5],
        (Kind::Wings, true) => &[3.5, 5.5, 8.5, 9.6],
        (Kind::Eyes, true) => &[4.2, 7.0, 9.6],
        (Kind::Eyes, false) => &[5.0],
        (Kind::Prey, true) => &[3.4, 6.4, 9.4],
        (Kind::Prey, false) => &[3.4, 6.4],
        (Kind::Reach, _) => &[4.2, 7.2, 9.7],
        (Kind::Verse, true) => &[5.0, 7.5, 10.0],
        (Kind::Passed, true) => &[3.4, 5.6, 7.8, 9.6],
        (Kind::Passed, false) => &[3.4, 5.6],
        (Kind::Both, true) => &[4.0, 7.0, 9.6],
        (Kind::Both, false) => &[4.0],
        (Kind::Verse, false) => &[6.0],
        (Kind::Signal | Kind::Feast, true) => &[3.0, 4.5, 6.0, 7.5],
        (Kind::Cold | Kind::Undying, true) => &[3.6, 6.4, 9.2],
        (Kind::Cold | Kind::Undying, false) => &[3.6],
        (Kind::Seed, false) => &[4.0, 7.0],
        (Kind::Dishes, true) => &[4.0, 6.5, 9.0],
        (Kind::Dishes, false) => &[4.5],
        (Kind::Mimic, _) => &[3.4, 6.6, 9.8],
        (Kind::Bill, _) => &[3.6, 5.6, 7.6, 9.6],
        (Kind::Late, _) => &LATE,
        (Kind::Round, _) => &[6.6, 8.1, 9.6],
        (Kind::Pod | Kind::Crawl, true) => &[4.0, 6.0, 8.0],
        (Kind::Crawl, false) => &[6.5],
        (Kind::Gather, true) => &[3.0, 4.2, 5.4, 6.6, 7.8, 9.0],
        (Kind::Gather, false) => &[3.5, 5.5],
        (Kind::Shade, true) => &[5.0, 9.0],
        (Kind::Shade, false) => &[6.0],
        (Kind::Grave | Kind::Kneel | Kind::Bowl, true) => &[4.0, 6.5, 9.0],
        (Kind::Kneel, false) => &[5.5],
        (Kind::Pole, _) => &[],
        (Kind::Drowned, true) => &[4.0],
        (Kind::Drowned, false) => &[6.0],
        (Kind::Sunk, true) => &[5.5, 7.0, 8.5],
        (Kind::Sunk, false) => &[7.5],
        (Kind::Spike, _) => &[4.0, 6.5, 9.0],
        (Kind::Bowl, false) => &[4.0, 8.0],
        (Kind::Under, _) => &[],
        (Kind::Breath, true) => &[2.0, 4.4, 6.8],
        (Kind::Breath, false) => &[2.0],
        (Kind::Plate, false) => &[3.0, 4.5, 6.0],
        _ if restraint != answered => &[3.5, 5.0, 6.5, 8.0, 9.5],
        _ => &[4.5, 8.0],
    };
    let mut done = steps.iter().filter(|s| at >= **s).count() as f32;
    if row.kind == Kind::Plate && !answered {
        done -= [7.0, 8.5, 10.0].iter().filter(|s| at >= **s).count() as f32;
    }
    let left = match row.kind {
        Kind::Breath => if at < MOUTH_AT { 1.0 - climbed(at) as f32 / 10.0 } else { 1.0 - (at - MOUTH_AT) / (WORDS_WINDOW - MOUTH_AT) },
        Kind::Under => if at < STOPS_AT { 1.0 - (at % 2.4) / 2.4 } else { (1.0 - (at - STOPS_AT) / 2.6).max(0.0) },
        Kind::Reach => if reaching(at) { 1.0 - ((at - 2.7) % 3.0) / 1.5 } else { 1.0 - ((at + 1.8) % 3.0) / 1.5 },
        Kind::Cold => 1.0 - (at % 1.4) / 1.4,
        Kind::Seed | Kind::Undying => 1.0 - (at % 3.0) / 3.0,
        Kind::Mimic => if leads(at).1 { 1.0 - (at - leads(at).2 - 1.0) / 2.2 } else { 1.0 - (at - leads(at).2) / 1.0 }.clamp(0.0, 1.0),
        Kind::Bill => if at < 3.6 { 1.0 - at / 3.6 } else { 1.0 - ((at - 3.6) % 2.0) / 2.0 },
        Kind::Round => if at < 4.6 { 1.0 - at / 4.6 } else if at < 6.6 { 1.0 - (at - 4.6) / 2.0 } else { 1.0 - ((at - 6.6) % 1.5) / 1.5 },
        Kind::Passed => if at < 3.4 { 1.0 - at / 3.4 } else { 1.0 - ((at - 3.4) % 2.2) / 2.2 },
        Kind::Prey => if at < 3.4 { 1.0 - at / 3.4 } else { 1.0 - ((at - 3.4) % 3.0) / 3.0 },
        _ => left,
    };
    let progress = match (row.kind, answered, restraint) {
        (Kind::Shade | Kind::Chain | Kind::Haunt, ..) => done / 2.0,
        (Kind::Wings, ..) => if done >= 2.0 { (done - 2.0) / 2.0 } else { done / 2.0 },
        (Kind::Grave | Kind::Pod, true, _) | (Kind::Crawl | Kind::Kneel | Kind::Bowl | Kind::Eyes | Kind::Prey | Kind::Spike | Kind::Drowned | Kind::Sunk | Kind::Reach | Kind::Verse | Kind::Both | Kind::Cold, ..) => done / 3.0,
        (Kind::Passed, ..) => done / 4.0,
        (Kind::Undying | Kind::Dishes | Kind::Mimic, ..) => done / 3.0,
        (Kind::Bill | Kind::Late, ..) => done / 4.0,
        (Kind::Round, ..) => done / 3.0,
        (Kind::Seed, false, _) => done / 2.2,
        (Kind::Gather, ..) => done / 6.0,
        (Kind::Pod, false, _) => if (4.5..7.5).contains(&at) { 1.0 / 3.0 } else { 0.0 },
        (Kind::Signal | Kind::Feast, ..) => done / 4.0,
        (_, true, true) => 0.0,
        // Damage share rather than a blow count.
        (Kind::Song | Kind::Duet | Kind::Jaw | Kind::Cog | Kind::Vat | Kind::Spore, true, _) => ((at - 3.0) / 6.5).clamp(0.0, 1.0),
        (Kind::Song | Kind::Duet | Kind::Jaw | Kind::Cog | Kind::Vat | Kind::Spore, false, _) => ((at - 3.0) / 12.5).clamp(0.0, 0.4),
        (Kind::Breath, ..) => done / 3.0,
        _ => done / 5.0,
    };
    let counted = matches!(row.kind, Kind::Pod | Kind::Signal | Kind::Feast | Kind::Crawl | Kind::Gather | Kind::Chain | Kind::Wings | Kind::Kneel | Kind::Bowl | Kind::Eyes | Kind::Prey | Kind::Spike | Kind::Drowned | Kind::Sunk | Kind::Reach | Kind::Verse | Kind::Passed | Kind::Both | Kind::Breath | Kind::Cold | Kind::Undying | Kind::Dishes | Kind::Mimic | Kind::Bill | Kind::Late | Kind::Round);
    let progress = if counted { progress } else { (progress * 10.0 + 1e-3).floor() / 10.0 };
    let verdict = if row.kind == Kind::Under { STOPS_AT + 2.6 } else if progress >= 1.0 && answered { 9.8 } else { WORDS_WINDOW };
    let phase = match (at >= verdict, answered) {
        (false, _) => Phase::Open,
        (true, true) => Phase::Answered,
        (true, false) => Phase::Missed,
    };
    (progress, left, phase)
}

/// When a worm stops under somebody, and when its fire gets to its mouth.
const STOPS_AT: f32 = 7.2;
const MOUTH_AT: f32 = 9.0;

fn climbed(at: f32) -> usize {
    ((at / MOUTH_AT * 10.0) as usize).min(10)
}

/// It has its teeth in a guard for the first half of each turn of its clock.
fn prey_hangs(at: f32) -> bool {
    at >= 3.4 && (at - 3.4) % 3.0 < 1.5
}

const DRAWN_UNDER: &[(&str, &str)] =
    &[("drowned_l", crate::boss_words::DROWNED), ("drowned_m", crate::boss_words::DROWNED), ("drowned_r", crate::boss_words::DROWNED)];

/// When each of the blows he has already struck lands, and on whom.
const LATE: [f32; 4] = [3.8, 5.6, 7.4, 9.4];
const LATE_ON: [&str; 4] = ["h3", "h1", "h4", "h3"];

/// What he shows, whether it counts yet, and when he began it.
fn leads(at: f32) -> (&'static str, bool, f32) {
    use meld_proto::trials::{CUP, KNIFE, PLATE};
    let (what, from) = if at < 3.4 { (KNIFE, 0.2) } else if at < 6.6 { (PLATE, 3.4) } else { (CUP, 6.6) };
    (what, at > from + 1.0, from)
}

/// Its arm is out for the first half of each turn of its clock.
fn reaching(at: f32) -> bool {
    at >= 2.7 && (at - 2.7) % 3.0 < 1.5
}

/// Which of her parts the current is in, as they are broken off from the left.
fn running(at: f32, progress: f32) -> Option<usize> {
    let gone = (progress * 3.0).round() as usize;
    (at > 1.4 && at % 1.4 < 1.0 && gone < 3).then(|| gone + (at / 1.4) as usize % (3 - gone))
}

/// Who stands in a guard the move reads; 0 is the named hero.
fn guarding(kind: crate::boss_words::Kind, at: f32, answered: bool) -> &'static [u8] {
    use crate::boss_words::Kind;
    match kind {
        Kind::Plate if at > 2.5 => &[1, 4],
        Kind::Chain if (3.0..5.5).contains(&at) || answered && (7.0..9.0).contains(&at) => &[0],
        Kind::Jaw if (3.0..6.0).contains(&at) || answered && at > 7.0 => &[0],
        Kind::Pole if answered && at > 6.0 => &[0],
        Kind::Drowned if answered && at > 7.0 => &[1, 4],
        Kind::Drowned if at > 7.0 => &[4],
        Kind::Sunk if at > 2.0 => if answered { &[1, 2, 4] } else { &[4] },
        Kind::Water if answered && at > 4.0 => &[1, 2, 3, 4],
        Kind::Prey if answered && at > 2.0 && !prey_hangs(at) => &[0],
        Kind::Echo if at > 3.0 => if (at as i32 / 3) % 2 == 0 { &[0, 2] } else { &[1, 4] },
        Kind::Breath if at > MOUTH_AT => if answered { &[1, 2, 3, 4] } else { &[1] },
        Kind::Under if at > STOPS_AT + 1.0 && answered => &[0],
        _ => &[],
    }
}

/// `MELD_ABILITY`: hero abilities one after another, or one held still.
pub(crate) fn mock_ability(
    time: Res<Time>,
    feel: Res<BattleFeel>,
    battle: Res<BattleData>,
    mut hitfx: ResMut<HitFx>,
    mut fx: ResMut<crate::battle_fx::BattleFx>,
    mut looks: ResMut<crate::ability_scene::Looks>,
    mut asked: Local<String>,
    mut wait: Local<(f32, usize)>,
) {
    use meld_proto::skills::SKILLS;
    if !battle_mockup_flag() {
        return;
    }
    wait.0 -= time.delta_secs();
    let spec = crate::flags::ability_flag().unwrap_or_default();
    for age in hitfx.acts.values_mut().filter(|_| spec == *asked && looks.held.is_none()) {
        *age += time.delta_secs();
    }
    if spec != *asked {
        *looks = default();
        *asked = spec.clone();
        *wait = (0.0, 0);
        hitfx.callouts.clear();
        hitfx.items.clear();
        info!("MELD_ABILITY: {spec}");
    }
    if spec.is_empty() || spec == "none" || wait.0 > 0.0 {
        return;
    }
    let (key, still) = match spec.split_once('@') {
        Some((a, b)) => (a, b.parse::<f32>().ok()),
        None => (spec.as_str(), None),
    };
    looks.held = still;
    let key = if key == "all" { SKILLS[wait.1 % SKILLS.len()].key } else { key };
    let foe = battle.combatants.iter().find(|c| !c.is_player).map(|c| c.id.clone());
    let owner = meld_proto::skills::skill(key).map(|d| format!("class:{}", d.class));
    let actor = battle
        .combatants
        .iter()
        .find(|c| c.is_player && c.statuses.iter().any(|s| Some(s) == owner.as_ref()))
        .map_or("h2".to_string(), |c| c.id.clone());
    let friend = if actor == "h3" { "h2" } else { "h3" };
    let (actor, touched) = match foe {
        // An ability that is no hero's is the boss's, and lands on the whole party.
        Some(foe) if owner.is_none() => (foe, (1..=4).map(|h| format!("h{h}")).collect::<Vec<_>>()),
        foe => (actor, foe.into_iter().chain([friend.to_string()]).collect()),
    };
    hitfx.act_clip.insert(actor.clone(), key.into());
    let step = footwork::of(key);
    hitfx.moving.clear();
    let mut arrives = 0.0;
    if step != footwork::Move::Stand {
        use meld_proto::skills::{target_of, Target};
        let on: Vec<String> = match owner.as_ref().map(|_| target_of(key)) {
            Some(Target::Ally) => vec![friend.to_string()],
            Some(Target::AllEnemies) => battle.combatants.iter().filter(|c| !c.is_player).map(|c| c.id.clone()).collect(),
            _ => touched[..1].to_vec(),
        };
        hitfx.acts.insert(actor.clone(), still.unwrap_or(0.0));
        hitfx.act_target.insert(actor.clone(), on);
        hitfx.moving.insert(actor.clone(), step);
        arrives = footwork::secs(step, feel.blink) * footwork::LANDS;
    }
    fx.called.push(crate::ability_scene::Called { ability: key.into(), actor, touched, wait: arrives });
    *wait = (if still.is_some() { f32::MAX } else { 3.0 }, wait.1 + 1);
}

const LITTLE: &[(&str, &str)] = &[
    ("little-0", crate::allfather::SLIMELING),
    ("little-1", crate::allfather::SLIMELING),
    ("little-2", crate::allfather::SLIMELING),
    ("little-3", crate::allfather::SLIMELING),
    ("little-4", crate::allfather::SLIMELING),
    ("little-5", crate::allfather::SLIMELING),
];

/// What a boss in a staged fight wears while this move is up. `+showing` has its next look
/// coming through, and `+change` puts it on partway.
fn staged(boss: &str, opens: meld_proto::trials::Opens, extra: &str, clock: f32) -> Vec<String> {
    use meld_proto::trials as t;
    let t::Opens::Stage(at) = opens else { return vec![] };
    let looks: Vec<_> = t::stages_of(boss).map(|s| s.look).collect();
    let before = extra == "change" && clock < 1.5;
    let at = usize::from(at).min(looks.len()) - 1;
    let shown = if before { at.saturating_sub(1) } else { at };
    let mut out = vec![format!("{}{}", t::STAGE_TOKEN, shown + 1)];
    out.extend(looks[shown].map(|l| format!("{}{l}", t::LOOK_TOKEN)));
    if t::grieves(boss) {
        out.push(format!("{}{}", t::GRIEF_TOKEN, shown + 1));
    }
    if looks[shown] == Some(t::RAIN_LOOK) && extra != "dry" {
        out.push(format!("{}{}", t::RAIN_TOKEN, shown + 2));
    }
    if before || extra == "showing" {
        out.push(t::SHOWING_TOKEN.to_string());
    }
    out
}

/// How much its boss has built up.
fn shaded(row: &crate::boss_words::Row, up: usize) -> Vec<String> {
    if meld_proto::trials::builds(row.boss).is_none() {
        return vec![];
    }
    vec![format!("trial:{}", row.trial().watch.token()), format!("{}{up}", meld_proto::trials::BUILT_TOKEN)]
}

/// How far a worm's fire has climbed, and which of its rings are broken.
fn heated(row: &crate::boss_words::Row, index: usize, at: f32) -> Vec<String> {
    use meld_proto::trials as t;
    if t::builds(row.boss) != Some(t::Built::Heat) {
        return vec![];
    }
    let mut out = vec![format!("{}{}", t::CRACKS_TOKEN, index * 2)];
    if row.kind == crate::boss_words::Kind::Breath {
        out.push(format!("{}{}", t::RING_TOKEN, climbed(at)));
        out.extend(t::CRACKED_RINGS.contains(&climbed(at)).then(|| t::HOLD_TOKEN.to_string()));
    }
    out
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn mock_boss_words(
    time: Res<Time>,
    mut battle: ResMut<BattleData>,
    mut hitfx: ResMut<HitFx>,
    mut target: ResMut<BattleTarget>,
    mut words: ResMut<crate::boss_words::BossWords>,
    mut asked: Local<(String, f32)>,
    mut poll: Local<f32>,
) {
    use crate::boss_words as bw;
    use meld_proto::trials as t;
    if !battle_mockup_flag() {
        return;
    }
    *poll -= time.delta_secs();
    let mut fresh = false;
    if *poll <= 0.0 {
        *poll = 0.2;
        let spec = crate::flags::words_flag().unwrap_or_default();
        if spec != asked.0 {
            *asked = (spec, 0.0);
            fresh = true;
        }
    }
    if asked.0.is_empty() || asked.0 == "none" {
        if fresh {
            words.input = None;
            words.held = false;
        }
        return;
    }
    let (rest, still) = match asked.0.split_once('@') {
        Some((a, b)) => (a.to_string(), b.parse::<f32>().ok()),
        None => (asked.0.clone(), None),
    };
    let (rest, extra) = match rest.split_once('+') {
        Some((a, b)) => (a.to_string(), b.to_string()),
        None => (rest, String::new()),
    };
    let form = meld_proto::abilities::Form::from_token(&extra);
    let (rest, hero) = match rest.split_once('>') {
        Some((a, b)) => (a.to_string(), b.to_string()),
        None => (rest, "h3".to_string()),
    };
    let (name, ending) = match rest.split_once(':') {
        Some((a, b)) => (a, Some(b == "answered")),
        None => (rest.as_str(), None),
    };
    let at = |d: char| d.to_digit(10).filter(|n| (2..=9).contains(n)).map(|n| n as usize - 1);
    let (boss, index) = match name.chars().last().and_then(at) {
        Some(row) => (&name[..name.len() - 1], row),
        None => (name, 0),
    };
    // His last stage asks his first again.
    let undone = boss == "ometus" && index == 6;
    let index = if undone { 0 } else { index };
    let Some(row) = bw::row_of(boss, index) else {
        if fresh {
            warn!("MELD_WORDS: no such move `{name}`; try one of {:?}", bw::ROWS.iter().map(|r| r.boss).collect::<Vec<_>>());
        }
        return;
    };
    let id = format!("boss_{boss}");
    let summoned: &[(&str, &str)] = match row.kind {
        bw::Kind::Shade | bw::Kind::Prey => &[("shade_l", bw::SHADE), ("shade_r", bw::SHADE)],
        bw::Kind::Eyes => &[("shade_l", bw::SHADE), ("shade_r", bw::SHADE), ("shade_m", bw::SHADE)],
        bw::Kind::Passed | bw::Kind::Both | bw::Kind::Fire => &[("scale_l", bw::CINDER), ("scale_r", bw::CINDER)],
        bw::Kind::Song => &[("scale_r", bw::CHORISTER)],
        bw::Kind::Duet | bw::Kind::Verse => &[("scale_l", bw::CHORISTER), ("scale_m", bw::CHORISTER), ("scale_r", bw::CHORISTER)],
        bw::Kind::Grave => &[("stone", bw::HEADSTONE)],
        bw::Kind::Cog => &[("stone", bw::COGWRIGHT), ("scale_l", t::LAMP), ("scale_r", t::BOILER)],
        bw::Kind::Cold => &[("scale_l", t::LAMP), ("scale_m", t::PISTON), ("scale_r", t::BOILER)],
        bw::Kind::Signal if boss == "termina" => &[("scale_l", t::LAMP), ("scale_r", t::BOILER)],
        bw::Kind::Haunt => &[("stone_l", bw::HEADSTONE), ("stone_r", bw::HEADSTONE), ("ghost_l", "sand shade"), ("ghost_r", "thornback boar")],
        bw::Kind::Burrow => &[("stone_l", bw::HEADSTONE), ("stone_m", bw::HEADSTONE), ("stone_r", bw::HEADSTONE)],
        bw::Kind::Vat => &[("stone", t::VATMOTHER), ("scale_l", t::GROWTH), ("scale_r", t::GRUB)],
        bw::Kind::Seed => &[("scale_l", t::GRUB), ("scale_r", t::GROWTH)],
        bw::Kind::Undying => &[("scale_l", t::GROWTH), ("scale_m", t::GROWTH), ("scale_r", t::GROWTH)],
        bw::Kind::Dishes => &[("scale_l", t::ROAST), ("scale_m", t::GOBLET), ("scale_r", t::SWEET), ("stone", t::VELVETMAW)],
        bw::Kind::Mimic | bw::Kind::Bill => &[("stone", t::VELVETMAW)],
        bw::Kind::Pod => &[("scale_l", bw::POD), ("scale_m", bw::POD), ("scale_r", bw::POD)],
        bw::Kind::Crawl => &LITTLE[..3],
        bw::Kind::Gather => LITTLE,
        bw::Kind::Kneel | bw::Kind::Bowl => &[("penitent_l", bw::PENITENT), ("penitent_m", bw::PENITENT), ("penitent_r", bw::PENITENT)],
        bw::Kind::Drowned => DRAWN_UNDER,
        bw::Kind::Scale => &[("scale_l", bw::SCALE), ("scale_m", bw::SCALE), ("scale_r", bw::SCALE)],
        _ => &[],
    };
    if fresh {
        info!("MELD_WORDS: {}", asked.0);
        // Mockup clutter stands where the words do.
        hitfx.callouts.clear();
        hitfx.items.clear();
        target.selected = None;
        battle.combatants.retain(|c| c.is_player || c.id == "grendel" || c.id.starts_with("boss_"));
        for (id, name) in summoned {
            let body = CombatantView {
                id: (*id).into(),
                name: (*name).into(),
                hp: 60,
                max_hp: 60,
                gauge: 0.3,
                is_player: false,
                player_id: None,
                level: 1,
                statuses: id.strip_prefix("ghost").map(|of| format!("{}stone{of}", meld_proto::trials::GHOST_TOKEN)).into_iter().collect(),
            };
            if *id == "stone_l" || *id == "shade_l" || *id == "scale_l" || *id == "penitent_l" || *id == "drowned_l" { battle.combatants.insert(0, body) } else { battle.combatants.push(body) }
        }
        if let Some(c) = battle.combatants.iter_mut().find(|c| !c.is_player && !["stone", "ghost", "shade_", "penitent", "drowned"].iter().any(|p| c.id.starts_with(p)) && !c.id.starts_with("scale_") && !c.id.starts_with("little-")) {
            // A new id, because the arena only redraws new ones.
            c.id = id.clone();
            c.name = meld_proto::bosses::display_name(boss).unwrap_or(boss).to_string();
            c.statuses = vec![format!("boss:{boss}")];
        }
        words.restart();
    }
    let clock = still.unwrap_or(asked.1 % WORDS_LOOP);
    let mut staged = staged(boss, row.trial().opens, &extra, clock);
    let (stirs, driven, rose, _) = crate::burial::dig_script(clock, ending.unwrap_or((asked.1 / WORDS_LOOP) as i32 % 2 == 0));
    if meld_proto::trials::buries(boss) {
        let standing = battle.combatants.iter().filter(|c| c.id.starts_with("stone") && c.hp > 0).count();
        staged.extend((standing > 0).then(|| format!("{}{standing}", meld_proto::trials::DEAD_TOKEN)));
        if row.kind == bw::Kind::Burrow && driven + rose < 3 {
            staged.push(meld_proto::trials::UNDER_TOKEN.to_string());
        }
    }
    if meld_proto::trials::preaches(boss) {
        let wearing = |token: &str| battle.combatants.iter().filter(|c| c.hp > 0 && c.statuses.iter().any(|s| s == token)).count();
        let drunk = battle.combatants.iter().filter(|c| c.id.starts_with("penitent") && c.hp <= 0).count();
        for (token, n) in [(meld_proto::trials::PRAYER_TOKEN, wearing(meld_proto::trials::KNEELS_TOKEN)), (meld_proto::trials::BOWL_TOKEN, drunk)] {
            staged.extend((n > 0).then(|| format!("{token}{n}")));
        }
    }
    if meld_proto::trials::pulls_metal(boss) {
        let (progress, _, phase) = words_script(row, clock, ending.unwrap_or((asked.1 / WORDS_LOOP) as i32 % 2 == 0));
        let lost = if phase == bw::Phase::Answered { 3 } else if row.kind == bw::Kind::Spike { (progress * 3.0).round() as usize } else { 0 };
        let bare = ["h1", "h4"];
        for (k, id) in bare.iter().enumerate() {
            let took = meld_proto::trials::DISARMED_TOKEN;
            if let Some(c) = battle.combatants.iter().position(|c| c.id == *id && c.statuses.iter().any(|s| s == took) == (k < lost)) {
                battle.combatants[c].statuses.retain(|s| s != took);
                battle.combatants[c].statuses.extend((k >= lost).then(|| took.to_string()));
            }
        }
        staged.extend((lost < 2).then(|| format!("{}{}", meld_proto::trials::BLADES_TOKEN, 2 - lost)));
        staged.extend((lost < 3).then(|| format!("{}1", meld_proto::trials::MAIL_TOKEN)));
    }
    if meld_proto::trials::floods(boss) {
        let answers = ending.unwrap_or((asked.1 / WORDS_LOOP) as i32 % 2 == 0);
        let (progress, left, phase) = words_script(row, clock, answers);
        let risen = (4.0 * (1.0 - left)).round() as usize + usize::from(row.kind == bw::Kind::Drowned && progress > 0.0);
        let deep = if phase == bw::Phase::Answered { 0 } else { risen };
        staged.extend((deep > 0).then(|| format!("{}{deep}", meld_proto::trials::WATER_TOKEN)));
        if row.kind == bw::Kind::Sunk {
            let sinking = guarding(row.kind, clock, answers);
            for c in battle.combatants.iter().enumerate().filter(|(_, c)| c.is_player && c.id.starts_with('h')).map(|(k, _)| k).collect::<Vec<_>>() {
                let sinks = sinking.iter().any(|k| battle.combatants[c].id == format!("h{k}"));
                let down = if sinks { ((clock - 2.0) / 1.0).clamp(0.0, 3.0) as u32 } else { 0 };
                let token = meld_proto::trials::DEPTH_TOKEN;
                let want = (phase == bw::Phase::Open).then(|| format!("{token}{down}/3"));
                let has = battle.combatants[c].statuses.iter().find(|s| s.starts_with(token)).cloned();
                if has != want {
                    battle.combatants[c].statuses.retain(|s| !s.starts_with(token));
                    battle.combatants[c].statuses.extend(want);
                }
            }
            staged.extend((phase == bw::Phase::Open).then(|| format!("trial:{}", row.trial().watch.token())));
        }
        for (k, hero) in [(0, "h1"), (1, "h3"), (2, "h4")] {
            let held = row.kind == bw::Kind::Drowned && phase == bw::Phase::Open && (progress * 3.0).round() as usize <= k;
            let worn = meld_proto::trials::HELD_TOKEN;
            if let Some(c) = battle.combatants.iter().position(|c| c.id == hero && c.statuses.iter().any(|s| s == worn) != held) {
                battle.combatants[c].statuses.retain(|s| s != worn);
                battle.combatants[c].statuses.extend(held.then(|| worn.to_string()));
            }
        }
    }
    if boss == "slake" {
        let paid = if row.kind == bw::Kind::Bill { (words_script(row, clock, true).0 * 4.0).round() as u32 } else { 0 };
        let first = |n: u32| paid >= n;
        for (hero, n) in [("h1", 2 - u32::from(first(1)) - u32::from(first(4))), ("h3", 1 - u32::from(first(2))), ("h4", 1 - u32::from(first(3)))] {
            let want = (index > 0 && n > 0).then(|| format!("{}{n}", meld_proto::trials::BILL_TOKEN));
            let Some(c) = battle.combatants.iter().position(|c| c.id == hero) else { continue };
            let token = meld_proto::trials::BILL_TOKEN;
            if battle.combatants[c].statuses.iter().find(|s| s.starts_with(token)) != want.as_ref() {
                battle.combatants[c].statuses.retain(|s| !s.starts_with(token));
                battle.combatants[c].statuses.extend(want);
            }
        }
    }
    if undone {
        staged = vec![format!("{}7", t::STAGE_TOKEN), format!("{}undone", t::LOOK_TOKEN)];
    }
    if boss == "ometus" {
        let shades = if undone { 3 } else { index.saturating_sub(1).min(3) };
        staged.extend(["termina", "nestiph", "slake"][..shades].iter().map(|s| format!("{}{s}", t::SHADE_TOKEN)));
        let (progress, _, phase) = words_script(row, clock, true);
        for (k, hero) in ["h1", "h3", "h4"].into_iter().enumerate() {
            let want = match row.kind {
                _ if phase != bw::Phase::Open => None,
                bw::Kind::Late => {
                    let next = (0..4).find(|n| LATE_ON[*n] == hero && LATE[*n] > clock);
                    next.map(|n| format!("{}{}/12", meld_proto::statuses::LATE_TOKEN, ((LATE[n] - clock) / LATE[n] * 12.0).ceil() as u32))
                }
                bw::Kind::Round => (clock > 1.2 + k as f32 && (progress * 3.0).round() as usize <= k).then(|| format!("{}1", t::OWES_TOKEN)),
                _ => None,
            };
            let ours = |s: &String| s.starts_with(t::OWES_TOKEN) || s.starts_with(meld_proto::statuses::LATE_TOKEN);
            let Some(c) = battle.combatants.iter().position(|c| c.id == hero) else { continue };
            if battle.combatants[c].statuses.iter().find(|s| ours(s)) != want.as_ref() {
                battle.combatants[c].statuses.retain(|s| !ours(s));
                battle.combatants[c].statuses.extend(want);
            }
        }
    }
    let hand = matches!(row.trial().watch, meld_proto::trials::Watch::Hands | meld_proto::trials::Watch::Poles);
    let pointed = match row.trial().watch {
        meld_proto::trials::Watch::Wavers if clock > WORDS_WINDOW * 0.4 => "h1".to_string(),
        meld_proto::trials::Watch::Volley => format!("h{}", (clock / 1.3) as usize % 4),
        meld_proto::trials::Watch::Spikes => ["h3", "h1", "h4", "h4"][(words_script(row, clock, true).0 * 3.0).round() as usize].to_string(),
        meld_proto::trials::Watch::Under => format!("h{}", 1 + (clock.min(STOPS_AT) / 2.4) as usize % 3),
        meld_proto::trials::Watch::Bill => ["h1", "h3", "h4", "h1", "h1"][(words_script(row, clock, true).0 * 4.0).round() as usize].to_string(),
        meld_proto::trials::Watch::Replays => ["h1", "h3", "h4", "h4"][(words_script(row, clock, true).0 * 3.0).round() as usize].to_string(),
        meld_proto::trials::Watch::Passed if clock > 3.4 => format!("h{}", ((clock - 3.4) / 2.2) as usize % 4),
        meld_proto::trials::Watch::Prey if clock > 4.9 => format!("h{}", ((clock - 4.9) / 3.0) as usize % 2 * 3 + 1),
        _ => hero.clone(),
    };
    let built = match (row.kind, ending) {
        (bw::Kind::Plate, _) => 3,
        (bw::Kind::Scale, _) => 4,
        (bw::Kind::Under, _) => 2,
        (bw::Kind::Breath, _) => 1,
        (bw::Kind::Reach, Some(false)) => (words_script(row, clock, false).0 * 3.0).round() as usize,
        _ => summoned.iter().filter(|s| battle.alive(s.0)).count(),
    };
    if !staged.is_empty() {
        let want: Vec<String> = [format!("boss:{boss}")].into_iter().chain(staged).chain(shaded(row, built)).chain(heated(row, index, clock)).collect();
        if let Some(c) = battle.combatants.iter().position(|c| c.id == id && c.statuses != want) {
            battle.combatants[c].statuses = want;
        }
        let grieves = meld_proto::trials::grieves(boss);
        let worn = if grieves { meld_proto::trials::WEPT_TOKEN } else { meld_proto::trials::ROSE_TOKEN }.to_string();
        if let Some(c) = battle.combatants.iter().position(|c| (index >= 2 || grieves) && c.id == "h1" && !c.statuses.contains(&worn)) {
            battle.combatants[c].statuses.push(worn);
        }
    }
    let worn = form.map(|f| format!("{}{}", meld_proto::abilities::FORM_TOKEN, f.token()));
    if let Some(c) = battle.combatants.iter().position(|c| c.id == id && worn.as_ref().is_some_and(|f| !c.statuses.contains(f))) {
        battle.combatants[c].statuses = [format!("boss:{boss}")].into_iter().chain(worn).collect();
    }
    let input = |at: f32, answered: bool| {
        let (progress, left, phase) = words_script(row, at, answered);
        bw::WordsInput {
            boss: boss.into(),
            row: index,
            boss_id: id.clone(),
            marked: match row.kind {
                bw::Kind::Burrow => stirs.map(|k| ["h3", "h1", "h4"][k].to_string()),
                bw::Kind::Bowl => (!answered && progress > 0.5).then(|| pointed.clone()),
                bw::Kind::Drowned | bw::Kind::Sunk | bw::Kind::Dishes | bw::Kind::Mimic | bw::Kind::Late => None,
                bw::Kind::Round if at < 4.6 => None,
                _ => Some(pointed.clone()),
            },
            driven,
            rose,
            shows: (row.kind == bw::Kind::Mimic && phase == bw::Phase::Open).then(|| leads(at).0),
            drunk: if row.kind == bw::Kind::Bowl && !answered { (progress * 3.0).round() as u32 } else { 0 },
            moves: 0,
            called: hand.then(|| "h1".to_string()),
            tied: match row.kind {
                bw::Kind::Chain => {
                    let first = progress > 0.0 || at >= 3.0;
                    vec![(hero.clone(), answered && at >= 7.0, progress >= 1.0), ("h1".to_string(), first, progress > 0.0)]
                }
                _ => vec![],
            },
            bodies: summoned.iter().filter(|(id, _)| !id.starts_with("ghost")).map(|(id, _)| id.to_string()).collect(),
            bare: if row.kind == bw::Kind::Undying { summoned.get((progress * 3.0).round() as usize).map(|(id, _)| id.to_string()) } else if row.kind == bw::Kind::Cold { running(at, progress).map(|k| summoned[k].0.to_string()) } else if row.kind == bw::Kind::Burrow { stirs.map(|k| summoned[(k * 2) % 3].0.to_string()) } else if row.kind == bw::Kind::Eyes { Some(summoned[(at / 3.0) as usize * 2 % 3].0.to_string()) } else { None }.or_else(|| summoned.get((progress * 5.0) as usize * 2 % summoned.len().max(1)).filter(|_| row.kind == bw::Kind::Scale).or(summoned.get((progress * 3.0).round() as usize).filter(|_| row.kind == bw::Kind::Bowl)).map(|(id, _)| id.to_string())),
            loud: match row.kind {
                bw::Kind::Verse => summoned.iter().skip((progress * 3.0).round() as usize).map(|(id, _)| id.to_string()).collect(),
                _ => vec![],
            },
            guarded: guarding(row.kind, at, answered).iter().map(|k| if *k == 0 { hero.clone() } else { format!("h{k}") }).collect(),
            holding: match row.kind {
                bw::Kind::Breath => at >= MOUTH_AT,
                bw::Kind::Under => at >= STOPS_AT,
                bw::Kind::Mimic => leads(at).1,
                bw::Kind::Round => at < 4.6,
                bw::Kind::Feast => progress >= 1.0,
                bw::Kind::Wings => answered && at >= 5.5,
                bw::Kind::Burrow => stirs.is_some(),
                bw::Kind::Prey => answered && prey_hangs(at),
                bw::Kind::Reach => reaching(at) && phase == bw::Phase::Open,
                _ => false,
            },
            spills: row.kind == bw::Kind::Breath && meld_proto::trials::CRACKED_RINGS.contains(&climbed(at)),
            goal: match row.kind {
                bw::Kind::Pod | bw::Kind::Kneel | bw::Kind::Bowl | bw::Kind::Sunk | bw::Kind::Reach | bw::Kind::Cold | bw::Kind::Undying | bw::Kind::Dishes | bw::Kind::Mimic | bw::Kind::Round => 3,
                bw::Kind::Signal if index == 3 => 8,
                bw::Kind::Signal | bw::Kind::Feast | bw::Kind::Bill | bw::Kind::Late => 4,
                _ => 5,
            },
            progress,
            home: match row.kind {
                bw::Kind::Reach if !answered => (progress * 3.0).round() as usize,
                bw::Kind::Crawl | bw::Kind::Gather if !answered => 1.min((progress * summoned.len() as f32).round() as usize),
                _ => 0,
            },
            left,
            phase,
        }
    };
    asked.1 += time.delta_secs();
    let (at, answered) = match still {
        Some(at) => (at, ending.unwrap_or(true)),
        None => (asked.1 % WORDS_LOOP, ending.unwrap_or((asked.1 / WORDS_LOOP) as i32 % 2 == 0)),
    };
    let now = input(at, answered);
    let progress = now.progress;
    let bare = now.bare.clone();
    let now_left = now.left;
    if still.is_some() {
        if fresh {
            words.hold_at(at, &battle, |t| input(t, answered));
        }
    } else {
        words.held = false;
        words.input = Some(now);
    }
    for (k, (id, _)) in summoned.iter().enumerate() {
        let Some(c) = battle.combatants.iter().position(|c| c.id == *id) else { continue };
        if matches!(row.kind, bw::Kind::Prey | bw::Kind::Mimic | bw::Kind::Bill) || row.kind == bw::Kind::Dishes && *id == "stone" {
            continue;
        }
        if row.kind == bw::Kind::Dishes {
            let want = vec![format!("{}{}", meld_proto::trials::FOR_TOKEN, ["h1", "h3", "h4"][k])];
            if battle.combatants[c].statuses != want {
                battle.combatants[c].statuses = want;
            }
            let hp = if (progress * 3.0).round() as usize > k { 0 } else { 60 };
            if battle.combatants[c].hp != hp {
                battle.combatants[c].hp = hp;
            }
            continue;
        }
        if matches!(row.kind, bw::Kind::Scale | bw::Kind::Eyes | bw::Kind::Cold | bw::Kind::Undying) {
            let want = if bare.as_deref() == Some(*id) { vec![meld_proto::trials::BARE_TOKEN.to_string()] } else { vec![] };
            if battle.combatants[c].statuses != want {
                battle.combatants[c].statuses = want;
            }
            let hp = if matches!(row.kind, bw::Kind::Cold | bw::Kind::Undying) && (progress * 3.0).round() as usize > k { 0 } else { 60 };
            if battle.combatants[c].hp != hp {
                battle.combatants[c].hp = hp;
            }
            continue;
        }
        if matches!(row.kind, bw::Kind::Pod | bw::Kind::Verse | bw::Kind::Duet | bw::Kind::Song) {
            let cut = !matches!(row.kind, bw::Kind::Song | bw::Kind::Duet) && (progress * 3.0).round() as usize > k;
            let want = if cut { vec![] } else { vec![meld_proto::trials::BARE_TOKEN.to_string()] };
            if battle.combatants[c].statuses != want {
                battle.combatants[c].statuses = want;
            }
            continue;
        }
        if matches!(row.kind, bw::Kind::Crawl | bw::Kind::Gather) {
            let gone = (progress * summoned.len() as f32).round() as usize > k;
            let want = vec![meld_proto::trials::SUMMONED_TOKEN.to_string(), format!("{}{}/100", meld_proto::trials::ROAD_TOKEN, (now_left * 100.0) as i32)];
            if battle.combatants[c].statuses != want {
                battle.combatants[c].statuses = want;
            }
            let hp = if gone { 0 } else { 60 };
            if battle.combatants[c].hp != hp {
                battle.combatants[c].hp = hp;
            }
            continue;
        }
        if matches!(row.kind, bw::Kind::Kneel | bw::Kind::Bowl) {
            let done = (progress * 3.0).round() as usize > k;
            let drunk = done && row.kind == bw::Kind::Bowl && !answered;
            let mut want = vec![meld_proto::trials::SUMMONED_TOKEN.to_string()];
            want.extend((!done).then(|| meld_proto::trials::KNEELS_TOKEN.to_string()));
            if battle.combatants[c].statuses != want {
                battle.combatants[c].statuses = want;
            }
            let hp = if drunk { 0 } else { 60 };
            if battle.combatants[c].hp != hp {
                battle.combatants[c].hp = hp;
            }
            continue;
        }
        if row.kind == bw::Kind::Burrow {
            continue;
        }
        if row.kind == bw::Kind::Drowned {
            let gone = (progress * 3.0).round() as usize > k || words.input.as_ref().is_some_and(|i| i.phase != bw::Phase::Open);
            let mut want = vec![meld_proto::trials::SUMMONED_TOKEN.to_string()];
            want.extend((!gone).then(|| format!("{}{}", meld_proto::trials::HOLDS_TOKEN, ["h1", "h3", "h4"][k])));
            if battle.combatants[c].statuses != want {
                battle.combatants[c].statuses = want;
            }
            let hp = if gone { 0 } else { 60 };
            if battle.combatants[c].hp != hp {
                battle.combatants[c].hp = hp;
            }
            continue;
        }
        let k = k % 2;
        let share = if matches!(row.kind, bw::Kind::Cog | bw::Kind::Vat | bw::Kind::Seed | bw::Kind::Signal) && *id != "stone" { 1.0 } else if matches!(row.kind, bw::Kind::Grave | bw::Kind::Cog | bw::Kind::Vat) { 1.0 - progress } else if progress > k as f32 * 0.5 + 0.3 { 0.0 } else { 1.0 };
        let hp = (60.0 * share) as i32;
        if battle.combatants[c].hp != hp {
            battle.combatants[c].hp = hp;
        }
    }
}
