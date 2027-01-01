//! Launch-time flags: the `MELD_*` dev/QA toggles. `MELD_SERVER` is read in `server.rs`.
//!
//! Every flag used to be written TWICE — an env reader for the native build and a
//! `?query=` reader for the browser — which is what made this file 336 lines for ~25
//! booleans. The wasm client is gone, so there is one reader per flag and env is the
//! only channel. A new flag is one function; if it ever needs a second channel again,
//! give it one deliberately rather than by cfg-duplicating the whole file.

/// Autopilot self-drives the loop (connect → walk → attack) for demos and
/// headless screenshots (`MELD_AUTOPLAY`). Real players use the keyboard as normal.
pub(crate) fn autoplay_flag() -> bool {
    std::env::var("MELD_AUTOPLAY").is_ok()
}
/// With autoplay, enter the maze but **idle** at the hub instead of walking east —
/// a stable overworld frame for screenshotting the world art. `MELD_IDLE`,
/// or `MELD_IDLE=<seconds>s` to walk on after that long.
pub(crate) fn world_idle_flag() -> bool {
    static SINCE: std::sync::OnceLock<std::time::Instant> = std::sync::OnceLock::new();
    let idle = std::env::var("MELD_IDLE").is_ok_and(|v| {
        let secs = v.strip_suffix('s').and_then(|n| n.parse::<f32>().ok());
        secs.is_none_or(|n| SINCE.get_or_init(std::time::Instant::now).elapsed().as_secs_f32() < n)
    });
    idle || std::env::var("MELD_DELVE_BOSS").is_ok()
}

/// With autoplay in a delve, look for the way down and take it instead of walking east —
/// a floor change without a player. `MELD_TAKE_STAIRS`.
pub(crate) fn take_stairs_flag() -> bool {
    std::env::var("MELD_TAKE_STAIRS").is_ok() || follow_flag()
}

/// With autoplay in a delve, follow the slime that is going home (DG-87). `MELD_FOLLOW`.
pub(crate) fn follow_flag() -> bool {
    std::env::var("MELD_FOLLOW").is_ok()
}

/// With autoplay, coach the first delve and ask at its stairs as for a new player, so both
/// can be captured. `MELD_COACH`.
pub(crate) fn coach_flag() -> bool {
    std::env::var("MELD_COACH").is_ok()
}

/// Connect, then **park in The Last City** (the hub city) instead of diving — a stable
/// City frame for screenshotting / iterating on the hub. Reuses the autoplay
/// connect path but gates the auto-dive. `MELD_CITY`.
pub(crate) fn city_idle_flag() -> bool {
    std::env::var("MELD_CITY").is_ok()
}

/// **Hold the descent screen** — the transition that covers world generation. It is normally
/// on screen for as long as the server takes to build a world, which on a warm machine is a
/// flash, so there is no way to look at it otherwise. `MELD_DESCEND`.
pub(crate) fn descend_preview_flag() -> bool {
    std::env::var("MELD_DESCEND").is_ok()
}

/// **Pin the descent screen to one generation PASS** — `MELD_DESCEND=section` (or `maze` /
/// `bend` / `route` / `restart`).
///
/// ⚠️ Holding the screen is not enough to look at it. The passes are real
/// (`run.generating`), so what survives on a held screen is whichever arrived LAST — the
/// route walk, with no biome and a full bar. The one frame worth judging, a section mid-chain
/// naming its own country, is unreachable without this. Same argument as `MELD_OPENING`
/// staging an ambush and `MELD_TALLY` holding a haul: a state you cannot put on screen on
/// demand cannot be developed, only guessed at.
///
/// While it is set the live messages are IGNORED rather than merged, or the pinned frame would
/// be overwritten a tick later by the real thing.
pub(crate) fn descend_stage_flag() -> Option<String> {
    let v = std::env::var("MELD_DESCEND").ok()?;
    let v = v.trim();
    meld_proto::realtime::run::Generating::STEPS
        .iter()
        .find(|s| **s == v)
        .map(|s| s.to_string())
}

/// Open the Apothecary's shelf on arrival (with `MELD_CITY`) — a stable frame for
/// screenshotting the shop without walking to the district. Native: `MELD_SHOP`. In a
/// delve it opens a shop floor's counter as soon as its vendor is in reach (DG-33).
///
pub(crate) fn shop_preview_flag() -> bool {
    std::env::var("MELD_SHOP").is_ok()
}

/// Open the Forge & Alembic's recipe book on arrival (with `MELD_CITY`) — a stable
/// frame for screenshotting the crafting panel without walking to the district.
/// `MELD_FORGE`.
pub(crate) fn forge_preview_flag() -> bool {
    std::env::var("MELD_FORGE").is_ok()
}

/// Seed a fake open HEAT on arrival (with `MELD_CITY`) so the smithing bar can be
/// screenshotted without diving, gathering and building a station first. Native:
/// `MELD_HEAT`.
pub(crate) fn heat_preview_flag() -> bool {
    std::env::var("MELD_HEAT").is_ok()
}

/// Seed a fake extraction TALLY on arrival so the haul screen (icons + counts) can be
/// screenshotted without completing a dive. `MELD_TALLY`.
pub(crate) fn tally_preview_flag() -> bool {
    std::env::var("MELD_TALLY").is_ok()
}

/// Open on a full-screen card that otherwise takes a whole run to reach:
/// `MELD_SCREEN=lobby|descend|died|extracted|ending|field`.
pub(crate) fn screen_flag() -> Option<String> {
    std::env::var("MELD_SCREEN").ok()
}

/// Light the Vanguard Wall on arrival (with `MELD_CITY`) — a stable frame for
/// screenshotting the board without having to walk over and press [E].
/// `MELD_WALL`; `2`-`4` open on that delve board rather than the first,
/// and `guilds` on the season's guilds.
pub(crate) fn wall_preview_flag() -> bool {
    std::env::var("MELD_WALL").is_ok()
}

pub(crate) fn wall_preview_guilds() -> bool {
    std::env::var("MELD_WALL").is_ok_and(|v| v.trim() == "guilds")
}

pub(crate) fn wall_preview_tab() -> usize {
    std::env::var("MELD_WALL").ok().and_then(|v| v.trim().parse::<usize>().ok()).map_or(0, |n| n.saturating_sub(1))
}

/// PICK a counter row on arrival, so the detail column's description + amount + commit
/// buttons are on screen for a screenshot. The buy flow is two steps by design (a row picks,
/// the third column commits), and the second step is exactly the half a capture cannot reach
/// without a click. `MELD_PICK=<row>` / `?pick=<row>`, 0-based.
pub(crate) fn pick_preview_flag() -> Option<usize> {
    std::env::var("MELD_PICK").ok().and_then(|v| v.parse().ok())
}

/// Open the Bounty Board's hunts on arrival in Last City (AD-4) — a stable frame for
/// screenshots. Native: `MELD_HUNTS=1`, or `MELD_HUNTS=bounties` for the Den's side.
pub(crate) fn hunts_preview_flag() -> bool {
    std::env::var("MELD_HUNTS").is_ok()
}

pub(crate) fn hunts_preview_bounties() -> bool {
    std::env::var("MELD_HUNTS").is_ok_and(|v| v == "bounties")
}

/// Open the **Drill Yard** on arrival (with `MELD_CITY`) — a stable frame for the party
/// screen without walking to the district and pressing [E]. `MELD_YARD=1`.
///
/// It also stands the town tour down, for the reason `autoplay_flag` does: the tour is a
/// modal card, nothing presses its button for you, and it lands squarely over the panel you
/// asked to look at.
pub(crate) fn yard_preview_flag() -> bool {
    std::env::var("MELD_YARD").is_ok()
}

/// Stand at district `n` (1-based, the travel key's number) on arrival (`MELD_CITY_AT`, with
/// `MELD_CITY`): the camera follows the avatar, and a district at the far end of town is
/// otherwise out of frame.
pub(crate) fn city_at_flag() -> Option<usize> {
    std::env::var("MELD_CITY_AT").ok()?.parse::<usize>().ok()?.checked_sub(1)
}

/// PIN the Drill Yard's detail column on one class (`MELD_YARD_FOCUS=<class key>`, with
/// `MELD_YARD`) instead of whatever the cursor last touched. Two captures at two classes are
/// how you prove the panel does NOT move when the description under the cursor changes —
/// which is the whole point of the fixed row height, and is unobservable in a single frame.
pub(crate) fn yard_focus_preview_flag() -> Option<String> {
    std::env::var("MELD_YARD_FOCUS").ok().filter(|s| !s.is_empty())
}

/// Preview a boss/elite sprite in The Last City plaza (with `MELD_CITY`) — a stable
/// frame for eyeballing the encounter art, or in the battle mockup (`MELD_BOSS=ironmaw`). See `meld_proto::bosses` for valid ids.
pub(crate) fn boss_preview() -> Option<String> {
    std::env::var("MELD_BOSS").ok().filter(|s| !s.is_empty())
}

/// Offline render demo: no networking; scripted canned data drives the real
/// rendering so the Overworld/Battle screens can be shown without a server.
/// `MELD_DEMO`.
pub(crate) fn demo_flag() -> bool {
    std::env::var("MELD_DEMO").is_ok()
}

/// Pre-select a class without the Join screen (handy for demos/headless runs and
/// with `?autoplay`). `MELD_CLASS`.
pub(crate) fn class_flag() -> Option<String> {
    std::env::var("MELD_CLASS").ok().filter(|s| !s.is_empty())
}

/// Pre-build the whole party (comma-separated class keys) without the builder.
/// Native: `MELD_PARTY=explorer,psyker,resonant,explorer`. Also who fights in `MELD_BATTLE`.
pub(crate) fn party_flag() -> Option<String> {
    std::env::var("MELD_PARTY").ok().filter(|s| !s.is_empty())
}

/// Offline battle-screen mockup: jump straight into the Battle screen with canned
/// combatants and the command window open, so the subscreen can be inspected
/// without a server or walking there. `MELD_BATTLE`.
///
/// `MELD_BATTLE=coop` adds joined ally parties (the surround layout), `=coop2` and
/// `=coop3` fewer of them; `=surrounded`, `=surrounded3` and `=surrounded4` that many packs, from two; `=skills` opens
/// the Skill page, which is the only one that draws a tooltip — an ability's prose and
/// its magnitudes are otherwise unreachable in a screenshot without driving a fight.
/// `=ailing` puts every condition on somebody; `=elite` makes the boar an elite,
/// and `=elite:Swift+dune_wyrm,+sporeling` makes up to three foes these ones.
/// **A CAPTURE RUN HAS NOBODY LISTENING.** `MELD_MUTE=1` silences the music, and a run driving
/// the screenshot file channel (`MELD_SHOT_CHANNEL`) is muted whether it asks or not.
///
/// ⚠️ **THIS IS NOT A NICETY.** A harness client is launched in the background, often several
/// at once across agents, and it plays the battle theme at half volume into whatever the person
/// at the keyboard is doing — reported from play as having to close the window mid-call, which
/// also kills the capture that was the point of the run. A run whose whole output is a PNG has
/// no use for audio.
pub(crate) fn muted_flag() -> bool {
    std::env::var("MELD_SHOT_CHANNEL").is_ok()
        || matches!(std::env::var("MELD_MUTE").as_deref(), Ok("1") | Ok("true"))
}

pub(crate) fn offscreen_flag() -> bool {
    std::env::var("MELD_OFFSCREEN").is_ok_and(|v| v != "0")
}

pub(crate) fn battle_mockup_flag() -> bool {
    std::env::var("MELD_BATTLE").is_ok()
}

/// The names of the elites `MELD_BATTLE=elite[:<twist>+<kind>,…]` asks for.
pub(crate) fn elites_flag() -> Option<Vec<String>> {
    let asked = std::env::var("MELD_BATTLE").ok()?;
    let who = asked.strip_prefix("elite")?.strip_prefix(':').unwrap_or("+thornback_boar");
    Some(who.split(',').map(|w| w.replace('+', " ").trim().to_string()).collect())
}

/// `MELD_ARENA=<biome or look>`: the battle mockup is fought in a delve of that kind.
pub(crate) fn arena_flag() -> Option<String> {
    std::env::var("MELD_ARENA").ok().filter(|t| !t.is_empty())
}

/// `MELD_LOOK=<key of meld_proto::looks>`: every delve floor is drawn as that.
pub(crate) fn look_flag() -> Option<String> {
    std::env::var("MELD_LOOK").ok().filter(|l| meld_proto::looks::look(l).is_some())
}

/// `MELD_ROOM=<key of meld_proto::rooms>[:<seconds>]`: the battle mockup is fought in that room,
/// with its clock held at that many seconds left. It strikes every three seconds if none is given.
pub(crate) fn room_flag() -> Option<(&'static meld_proto::rooms::RoomDef, Option<f32>)> {
    let flag = std::env::var("MELD_ROOM").ok()?;
    let (key, held) = flag.split_once(':').map_or((flag.as_str(), None), |(k, s)| (k, s.parse().ok()));
    Some((meld_proto::rooms::room(key)?, held))
}

/// `MELD_DOWN=1`: a hero of the battle mockup lies knocked out.
pub(crate) fn downed_hero_flag() -> bool {
    std::env::var("MELD_DOWN").is_ok()
}

/// `MELD_FADING=creature|hero|saved`: one body of the battle mockup fades, over and over.
pub(crate) fn fading_flag() -> Option<String> {
    let flag = std::env::var("MELD_FADING").ok()?;
    Some(flag.split(':').next()?.to_string())
}

/// `MELD_GHOST=<n>`: the last `n` heroes of the party are drawn dead on the walk.
pub(crate) fn ghost_flag() -> usize {
    std::env::var("MELD_GHOST").ok().and_then(|n| n.parse().ok()).unwrap_or(0)
}

/// `MELD_GOAL=<clock|gate|claws|blades|light>[:<seconds>]`: every delve floor asks this, with
/// that much of its clock left.
pub(crate) fn goal_flag() -> Option<meld_proto::realtime::world::FloorGoal> {
    let flag = std::env::var("MELD_GOAL").ok()?;
    let (kind, secs) = flag.split_once(':').unwrap_or((&flag, "150"));
    let mut g = meld_proto::realtime::world::FloorGoal { number: 1, level: 1, levels: 1, ..Default::default() };
    let left = secs.parse::<u64>().ok()? * 1000;
    match kind {
        "clock" => {
            (g.time_limit_ms, g.remaining_ms) = (Some(240_000), Some(left));
            (g.shaking_ms, g.falling_ms) = (Some(90_000), Some(30_000));
        }
        "gate" => (g.survive_ms, g.remaining_ms) = (Some(240_000), Some(left)),
        "claws" => g.boss_beaten = Some(false),
        "blades" => (g.elites_left, g.elite_way) = (Some(2), Some("north-east".into())),
        _ => (g.reach_level, g.short) = (Some(6), vec![("Ada".to_string(), 2)]),
    }
    Some(g)
}

/// `MELD_GOAL_AGE=<seconds>`: a goal is held that far into coming down.
pub(crate) fn goal_age_flag() -> Option<f32> {
    std::env::var("MELD_GOAL_AGE").ok()?.parse().ok()
}

/// `MELD_FADING=<who>:<seconds>`: held that far into the fall.
pub(crate) fn fading_held() -> Option<f32> {
    std::env::var("MELD_FADING").ok()?.split_once(':')?.1.parse().ok()
}

/// `MELD_WINDUP=<seconds>` or `<kind>:<seconds>` (`jaws`, `guarded`, `all`, `plates`, `eye`,
/// `swell`, or `open` for a boss lying open): in the battle mockup, one creature is winding up and the other is about to act, so
/// `MELD_AIM=attack|skill` shows what a blow would do to each. The wind-up is held this many
/// seconds from landing.
pub(crate) fn windup_flag() -> Option<(String, f32)> {
    let asked = std::env::var("MELD_WINDUP").ok()?;
    let (kind, left) = asked.split_once(':').unwrap_or(("jaws", &asked));
    Some((kind.into(), left.parse().ok().filter(|s| (0.1..=3.0).contains(s)).unwrap_or(1.9)))
}

/// Open the battle mockup with an order already being AIMED, so the targeting orbs can be
/// looked at: `MELD_AIM=attack|skill|heal`.
///
/// Same argument as `MELD_FX` one flag down. Aiming is a state that exists between two key
/// presses in a real fight — the mockup resolves nothing and never enters it — so without
/// this the orbs, their intent colour and the light they throw are unreachable in a capture,
/// and `make check` never boots the app to find out whether any of it draws.
pub(crate) fn aim_flag() -> Option<String> {
    std::env::var("MELD_AIM").ok().filter(|v| !v.is_empty())
}

/// Fire an ability's VFX on a loop in the battle mockup, so the elemental bursts and the
/// screen wash can be looked at. `MELD_FX=fire|ice|lightning|water|wind|earth|mind|poison|
/// celestial|shadow|slash|blunt|pierce|all`.
///
/// The mockup is deliberately STATIC — no server, no engine, nothing resolves — so without
/// this there is no way to see a battle effect at all except by walking a real party into a
/// real fight and hoping the creature happens to cast. `make check` never boots the app, so
/// a WGSL error in `ability_fx.wesl` would otherwise reach `main` with every test green;
/// this is the fixture that makes the shader observable. Same argument as `MELD_TALLY`
/// holding a haul on screen.
///
/// `MELD_FX=all` cycles every element in turn, which is the one frame that proves each
/// branch of the shader compiles and draws something distinct.
pub(crate) fn battle_fx_flag() -> Option<String> {
    std::env::var("MELD_FX").ok().filter(|s| !s.is_empty())
}

/// Hold the opening card up in the battle mockup.
/// `MELD_OPENING=ambush|surprise|rolled`.
///
/// Same argument as [`battle_fx_flag`], one beat earlier in the fight: the card lives for
/// `feel.opening_ttl` (2 s, matching `[battle] open_grace_ms`) and is raised by a
/// `battle.started` the static mockup never receives, so without this it is unreachable in
/// a screenshot — and a capture is one frame at an arbitrary moment, so the mock re-raises
/// it on a cadence just under its own life rather than once at startup.
pub(crate) fn battle_opening_flag() -> Option<String> {
    std::env::var("MELD_OPENING").ok().filter(|s| !s.is_empty())
}

/// `MELD_SHATTER=ambush|surprise|rolled[@<seconds>]`: the battle mockup breaks like glass over and
/// over, or is held at one moment of it.
pub(crate) fn shatter_flag() -> Option<(String, Option<f32>)> {
    static ASKED: std::sync::OnceLock<Option<(String, Option<f32>)>> = std::sync::OnceLock::new();
    let read = || {
        let v = std::env::var("MELD_SHATTER").ok().filter(|v| !v.is_empty() && battle_mockup_flag())?;
        Some(v.split_once('@').map_or((v.clone(), None), |(opening, at)| (opening.to_string(), at.parse().ok())))
    };
    ASKED.get_or_init(read).clone()
}

/// DEV/QA `MELD_WORDS=<boss>[2][:answered|:missed][><hero id>][+<form>|showing|change|dry][@<seconds>]`: loop a boss's
/// words in the battle mockup. `2` is its second move, `+giant` its shape; `@` holds one moment. A `meld-words` file in
/// `MELD_SHOT_CHANNEL` overrides it live.
pub(crate) fn words_flag() -> Option<String> {
    let asked = std::env::var("MELD_SHOT_CHANNEL")
        .ok()
        .and_then(|dir| std::fs::read_to_string(format!("{dir}/meld-words")).ok());
    asked
        .or_else(|| std::env::var("MELD_WORDS").ok())
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
}

/// DEV/QA `MELD_ABILITY=<key>[@<seconds>]`, or `all`: play hero abilities in the battle mockup,
/// or one of `MELD_BOSS`'s, whom the mockup then fights. `@` holds one moment. A `meld-ability` file in `MELD_SHOT_CHANNEL` overrides it live.
pub(crate) fn ability_flag() -> Option<String> {
    let asked = std::env::var("MELD_SHOT_CHANNEL")
        .ok()
        .and_then(|dir| std::fs::read_to_string(format!("{dir}/meld-ability")).ok());
    asked
        .or_else(|| std::env::var("MELD_ABILITY").ok())
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
}

/// DEV/QA `MELD_SPLIT=split|spores|howl`: the battle mockup's foe is a slime that comes apart over
/// and over, a fungus that throws spores and grows another, or a wolf that howls one in.
/// `split` is also hurt again while it strains.
pub(crate) fn split_flag() -> Option<meld_proto::abilities::Grows> {
    use meld_proto::abilities::Grows;
    std::env::var("MELD_SPLIT").ok().map(|s| Grows::read(&[format!("grows:{s}")]).unwrap_or(Grows::Split))
}

/// DEV/QA `MELD_DEATH=<kind or boss>[,<another>][!][@<seconds>]`, or `all`: the battle mockup's foes
/// are these, and die over and over. `@` holds one moment, `!` ends the fight with them, results and all.
/// A `meld-death` file in `MELD_SHOT_CHANNEL` overrides it live.
pub(crate) fn death_flag() -> Option<String> {
    let asked = std::env::var("MELD_SHOT_CHANNEL")
        .ok()
        .and_then(|dir| std::fs::read_to_string(format!("{dir}/meld-death")).ok());
    asked
        .or_else(|| std::env::var("MELD_DEATH").ok())
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
}

/// `MELD_LOBBY=<code>`: `MELD_AUTOPLAY` joins that co-op group, ready, instead of diving alone.
pub(crate) fn lobby_flag() -> Option<String> {
    std::env::var("MELD_LOBBY").ok().filter(|s| !s.is_empty())
}

/// `MELD_JOIN_AFTER=<seconds>`: how long `MELD_AUTOPLAY` stands by a teammate's fight first.
pub(crate) fn join_after_flag() -> f32 {
    std::env::var("MELD_JOIN_AFTER").ok().and_then(|s| s.parse().ok()).unwrap_or(0.0)
}

/// `MELD_AUTO_BATTLE=1`: start with the player's own auto-battle on. With `MELD_AUTOPLAY`, that
/// walks to the fight and then leaves the fighting to auto-battle.
pub(crate) fn auto_battle_flag() -> bool {
    std::env::var("MELD_AUTO_BATTLE").is_ok_and(|v| v != "0")
}

/// `MELD_TRIALS=answer|miss`: how `MELD_AUTOPLAY` meets a trial. Unset, it ignores it.
pub(crate) fn trials_flag() -> Option<bool> {
    match std::env::var("MELD_TRIALS").ok()?.as_str() {
        "answer" => Some(true),
        "miss" => Some(false),
        _ => None,
    }
}

/// Hold the extraction plume up, for a capture. `MELD_EXTRACT=1`.
///
/// Extracting for real needs a Town Portal in the bag or an hour's walk to the deep portal,
/// and the channel is over in seconds — so the one effect that marks the act a whole dive is
/// pointed at is otherwise unreachable in a still frame.
pub(crate) fn extract_mock_flag() -> bool {
    std::env::var("MELD_EXTRACT").is_ok()
}

/// Force a kind of weather on, for a capture. `MELD_WEATHER=rain|storm|snow|ash`.
///
/// Whether it is raining is a pure function of `(world_seed, world tick)` (`FS-5`), so a
/// session either walks into a storm or does not — measured, a fresh mire world sat at
/// `weather = 0` for as long as anyone watched. The weather is the one effect in the game
/// that cannot be reached by standing somewhere, and `storm` also forces the SUPER storm,
/// which is what the lightning is gated on.
pub(crate) fn weather_mock_flag() -> Option<String> {
    std::env::var("MELD_WEATHER").ok().filter(|s| !s.is_empty())
}

/// Land a Shift on a loop, for a capture. `MELD_SHIFT=<biome>` (or `1` for a default).
///
/// The same argument as [`battle_fx_flag`], at world scale and worse: a Shift is scheduled
/// from `(seed, generation)` and lands somewhere in a world on the world's own clock, so
/// standing in one on purpose is minutes of walking and a coin toss. Its debris is the
/// loudest effect in the game and would otherwise be verified by nobody.
pub(crate) fn shift_mock_flag() -> Option<String> {
    std::env::var("MELD_SHIFT").ok().filter(|s| !s.is_empty())
}

/// Offline mockups for the overworld overlays (`?inventory` / `?levelup`, or
/// `MELD_INVENTORY` / `MELD_LEVELUP`).
pub(crate) fn inventory_mockup_flag() -> bool {
    std::env::var("MELD_INVENTORY").is_ok()
}
/// Which tab (and, for Equip, which category picker) the `MELD_INVENTORY` mockup
/// opens on — so a gear-UI change can be screenshot-verified without a server or
/// a mouse. `MELD_INVENTORY_TAB=equip|items|status` / `?inventory_tab=`.
pub(crate) fn inventory_tab_flag() -> Option<String> {
    std::env::var("MELD_INVENTORY_TAB").ok().filter(|s| !s.is_empty())
}

/// `MELD_UNLOCK=<key>` / `?unlock=<key>` — queue that unlock's banner (and the
/// locked-roster rows) with no server, so the CL-1 presentation can be
/// screenshot-verified. Any key from `meld_proto::unlocks::UNLOCKS`.
/// `MELD_MENU=party|party.abilities|party.equipment|items|equipment|materials|map` /
/// `?menu=` — open the three-column cascade at that column with no server, so each
/// depth can be screenshot-verified. With `MELD_CITY_AT` it opens the real gear page in town.
pub(crate) fn menu_flag() -> Option<String> {
    std::env::var("MELD_MENU").ok().filter(|s| !s.is_empty())
}

/// `MELD_STYLE=<style>`: the interface wears that (`meld_proto::styles`) until a server says
/// what the account really has on.
pub(crate) fn style_flag() -> Option<String> {
    std::env::var("MELD_STYLE").ok().filter(|s| !s.is_empty())
}

/// `MELD_HERO_LEVEL=<n>` / `?hero_level=` — the level the mock roster's heroes are at.
/// Defaults to 1. The deep ability rungs land at 49 and 100, so without this the
/// mocked Abilities pane can only ever show a level-1 kit and the rows added out
/// there cannot be screenshot-verified at all.
pub(crate) fn hero_level_flag() -> i32 {
    std::env::var("MELD_HERO_LEVEL").ok().and_then(|v| v.parse().ok()).unwrap_or(1)
}

pub(crate) fn unlock_mockup_flag() -> Option<String> {
    std::env::var("MELD_UNLOCK").ok().filter(|s| !s.is_empty())
}

/// `MELD_FEEL="lunge_ttl=0.5,number_rise=70"` / `?feel=` — override any
/// [`crate::BattleFeel`] knob at launch, so the combat feel can be dialed in against a
/// running fight instead of a recompile per guess.
pub(crate) fn feel_flag() -> Option<String> {
    std::env::var("MELD_FEEL").ok().filter(|s| !s.is_empty())
}

pub(crate) fn world_feel_flag() -> Option<String> {
    std::env::var("MELD_WORLD_FEEL").ok().filter(|s| !s.is_empty())
}

pub(crate) fn levelup_mockup_flag() -> bool {
    std::env::var("MELD_LEVELUP").is_ok()
}
/// Offline mockup for the animated "LEVEL UP!" stat screen (`?levelup_anim` /
/// `MELD_LEVELUP_ANIM`) — seeds a canned level-up so the sequence can be
/// screenshotted without a battle.
pub(crate) fn levelup_anim_mockup_flag() -> bool {
    std::env::var("MELD_LEVELUP_ANIM").is_ok()
}
