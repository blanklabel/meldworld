//! The Crystal Tower (DG-105): the Archivists' library, where each thing is looked up, and the
//! bestiary of what this account has killed (DG-106).
//!
//! What a thing does is read from the registry that owns it. Only how a fight works and what a
//! condition does are written here, because no registry says it.

use bevy::prelude::*;
use meld_proto::enums::DamageType;
use meld_proto::http::BeastView;
use meld_proto::statuses::{self, Family};

use crate::city::{CounterRow, CounterTab, CounterView};
use crate::icons::{display_name, Art};

/// What the account has killed, as the server last said.
#[derive(Resource, Default)]
pub(crate) struct BestiaryData {
    pub(crate) beasts: Vec<BeastView>,
    pub(crate) loaded: bool,
}

/// Each page's name, and what pressing it is called.
pub(crate) const PAGES: [(&str, &str); 6] = [
    ("Fighting", "learn_fighting"),
    ("Conditions", "learn_conditions"),
    ("Supplies", "learn_supplies"),
    ("Materials", "learn_materials"),
    ("Classes", "learn_classes"),
    ("Bestiary", "learn_bestiary"),
];

/// How a fight goes: a picture, a name and what to know.
const FIGHTING: &[(&str, &str, &str)] = &[
    ("ui_clock", "The turn bar", "Everyone's face slides along the bar at the top. Whoever reaches the end acts, and nobody waits for anybody else."),
    ("elite_eye", "Elites", "The biggest of a floor, with a glow of its own. A burning one burns whoever strikes it by hand, so shoot it or cast at it. A poisonous one poisons whoever it hits, unless they defend. A regenerating one heals until a critical hit or its weakness stops it for a while."),
    ("ui_skull", "Heavy blows", "A creature takes its time over a big blow, and the mark on the floor says what stops it. A crack runs to whoever it is for. Any skill that knocks a creature back stops all of them."),
    ("order_defend", "Teeth", "They close round a hero's feet, and hitting the creature won't help. That hero should Defend: the bite barely hurts, and the creature is left wide open."),
    ("order_attack", "Stone plates", "Each one stops a whole hit, big or small, and breaks. Its blow gets weaker with each. Break them all and there is no blow. Creatures further down have more."),
    ("order_skill", "An open eye", "One critical hit shuts it. The wider it opens, the likelier your hits are to be critical."),
    ("ail_poison", "Swollen, with thorns", "Leave it alone. It bursts on whoever hits it. If nobody does, it goes flat by itself and is left wide open."),
    ("ui_skull", "A boss's heavy blow", "Nothing but a knock stops it. The right answer only weakens it: guard the teeth, break the plates, shut the eye, leave the swelling alone. It hits hard if you don't."),
    ("ui_crown", "A boss lying open", "Beat its special move and it lies still for a while, glowing gold, and takes much more damage."),
    ("ui_crown", "Hurt bosses", "A creature's health ring turns yellow at half and orange near the end. A boss has a new move for each, and the orange one falls on the whole party."),
    ("order_attack", "Attack", "Strike with what you are holding. A bow, a sling or a thrown spear reaches the back row at full strength."),
    ("order_skill", "Skill", "What only your class can do. Red skills strike, blue ones do something cleverer and green ones mend."),
    ("order_item", "Item", "Drink or throw something from that hero's own pouch. You can pour a potion into somebody else."),
    ("order_defend", "Defend", "The next blow on you lands for half, and your next turn comes sooner."),
    ("order_flee", "Flee", "Get everyone out. It can fail, and you drop some of what you carry."),
    ("ui_party", "Front and back", "In the back row, blades and fists do half as much to you and you do half as much with yours. Spells ignore rows."),
    ("ail_held", "Surrounded", "Creatures that are chasing you join the fight you are in, each pack from a side of its own, up to four at once. While two or more are round you the back row has no cover, and those behind you hit half as hard again. Finish one pack at a time."),
    ("ail_steadied", "Weak and strong", "Hit something with what it is weak to and it stops in its tracks for a moment. Hit it with what it shrugs off and it speeds up."),
    ("order_skill", "Good blows", "A crit throws its target back along the turn bar. Five turns in a row that crit or find a weakness, and that hero goes again at once."),
    ("waking_salt", "Dying", "A hero at zero is not dead yet. They go on falling, and healing that lifts them back above zero saves them. After that, only something that raises the dead will."),
];

/// What opens the way on from a delve's floor.
const GOALS: &[(&str, &str, &str)] = &[
    ("ui_crown", "Beat the boss", "Find the floor's boss and beat it. Nothing else opens the way on."),
    ("ui_party", "Reach a level", "One hero has to reach the level it names. Beaten creatures come back after a while, but pay less each time."),
    ("ui_skull", "Hunt the elites", "Beat every elite on the floor: the big ones in bright colors. How many are left, and which way the nearest is, are shown with the goal."),
    ("ui_clock", "Hold out", "Stay alive until the clock runs out, and the way on opens."),
    ("ui_stairs", "Get out in time", "The way on is open, but the floor is coming down. Reach it before the clock does."),
];

/// A condition: the names it goes by, what it is called, its picture, and what it does.
struct Condition {
    names: &'static [&'static str],
    title: &'static str,
    art: &'static str,
    says: &'static str,
}

const fn condition(
    names: &'static [&'static str],
    title: &'static str,
    art: &'static str,
    says: &'static str,
) -> Condition {
    Condition { names, title, art, says }
}

const CONDITIONS: &[Condition] = &[
    condition(&["poison"], "Poison", "ail_poison", "Takes a bite of your health at the start of each of your turns."),
    condition(&["burn"], "Burn", "ail_burn", "Takes a bite of your health at the start of each of your turns."),
    condition(&["wasting"], "Wasting", "ail_wasting", "Takes a great deal of your health every turn, faster than you can mend yourself."),
    condition(&["slowed", "web", "chill", "bind"], "Slowed", "ail_slowed", "Your turns come round more slowly."),
    condition(&["marked"], "Blazed", "ail_blazed", "Everybody's blows hurt you more."),
    condition(&["hunted"], "Marked", "ail_hunted", "The whole pack goes for you. There is a red ring on the ground round whoever it is."),
    condition(&["distracted"], "Distracted", "ail_distracted", "Your blows often miss. When a creature is distracted, it is easier to flee from."),
    condition(&["blinded"], "Blinded", "ail_blinded", "Your blows often miss."),
    condition(&["dread"], "Dread", "ail_dread", "Too frightened to go at an enemy. You can still defend, drink and help the others."),
    condition(&["confused"], "Confused", "ail_confused", "What you do, and who you do it to, may not be what you chose."),
    condition(&["frenzied"], "Frenzied", "ail_frenzied", "You attack by yourself, without being asked."),
    condition(&["paralyzed"], "Paralyzed", "ail_paralyzed", "You lose your turns until you shake it off. If the whole party is paralyzed, the fight is lost."),
    condition(&["barrier"], "Plates", "ail_barrier", "Each plate stops one blow whole and breaks. Mind and ghostly attacks go through. One falls off every few turns."),
    condition(&["regen"], "Regen", "ail_regen", "Gives back a little health every couple of seconds, less and less as it fades."),
    condition(&["evasion"], "Evasion", "ail_evasion", "You are more likely to dodge. It fades as you take your turns."),
    condition(&["hasted"], "Haste", "ail_haste", "Your turns come round faster."),
    condition(&["braced"], "Braced", "ail_braced", "You defended, so your next turn comes sooner."),
    condition(&["steadied"], "Steadied", "ail_steadied", "A blow you shrug off sped you up for a moment."),
];

/// What ends an affliction. Nothing for a boon, which fades.
fn ended_by(name: &str) -> String {
    let bottle = match statuses::family_of(name) {
        Some(Family::Venom) => "A Keeper's Poultice or a Panacea lifts it.",
        Some(Family::Mind) => "A Clarity Draught, a Resonant's Sanctuary or a Panacea lifts it.",
        Some(_) => "A Panacea lifts it.",
        None => return String::new(),
    };
    let also = if statuses::CLEARED_BY_A_HIT.contains(&name) {
        " So does being hit."
    } else if statuses::CLEARED_BY_HEALING.contains(&name) {
        " So does being healed."
    } else if statuses::CLEARED_BY_ANOTHERS_HEALING.contains(&name) {
        " So does being healed by somebody else."
    } else {
        ""
    };
    format!("{bottle}{also}")
}

pub(crate) fn library_view(page: usize, bestiary: &BestiaryData) -> CounterView {
    let mut v = CounterView {
        title: "The Crystal Tower".into(),
        keeper: "npc_cartographer",
        nav: PAGES.iter().enumerate().map(|(i, (name, act))| CounterTab::tab(*name, i == page, act)).collect(),
        ..default()
    };
    match page {
        0 => v.rows = fighting(),
        1 => v.rows = conditions(),
        2 => v.rows = supplies(),
        3 => v.rows = materials(),
        4 => v.rows = classes(),
        _ => {
            v.rows = beasts(&bestiary.beasts);
            v.detail = vec![if bestiary.loaded {
                "Nothing is written here yet. Whatever you kill, we write down: where it lives, what hurts it and how it fights.".into()
            } else {
                "Finding your page...".into()
            }];
        }
    }
    if let Some(first) = v.rows.first_mut() {
        first.current = true;
    }
    v
}

fn page_row(name: &str, art: Option<Art>, says: Vec<String>) -> CounterRow {
    let mut row = CounterRow::new("", name).saying(says);
    row.art = art;
    row
}

fn item(kind: &str) -> Option<Art> {
    Some(Art::Item(kind.to_string()))
}

/// Give the first of `rows` the heading they stand under.
fn under(name: &str, mut rows: Vec<CounterRow>) -> Vec<CounterRow> {
    if let Some(first) = rows.first_mut() {
        first.section = Some((name.to_string(), None));
    }
    rows
}

fn fighting() -> Vec<CounterRow> {
    let how = FIGHTING.iter().map(|(art, name, says)| page_row(name, item(art), vec![says.to_string()]));
    let goals = GOALS.iter().map(|(art, name, says)| page_row(name, item(art), vec![says.to_string()]));
    let rooms = meld_proto::rooms::ROOMS
        .iter()
        .map(|r| page_row(r.name, item(room_mark(r.key)), vec![r.warning.to_string()]));
    let mut rows = under("In a fight", how.collect());
    rows.extend(under("Floor goals", goals.collect()));
    rows.extend(under("Trapped rooms", rooms.collect()));
    rows
}

fn room_mark(room: &str) -> &'static str {
    match room {
        meld_proto::rooms::FURNACE => "ail_burn",
        meld_proto::rooms::CRUSHING_WALLS => "ail_held",
        meld_proto::rooms::POISON_DARTS => "plumbata",
        _ => "ail_poison",
    }
}

fn conditions() -> Vec<CounterRow> {
    let row = |c: &Condition| page_row(c.title, item(c.art), vec![c.says.to_string(), ended_by(c.names[0])]);
    let (bad, good): (Vec<_>, Vec<_>) = CONDITIONS.iter().partition(|c| statuses::is_affliction(c.names[0]));
    let mut rows = under("Harm, until something lifts it or the fight ends", bad.into_iter().map(row).collect());
    rows.extend(under("Help, while it lasts", good.into_iter().map(row).collect()));
    rows
}

fn supplies() -> Vec<CounterRow> {
    use meld_proto::consumables::{ConsumableEffect as E, CONSUMABLES};
    const SHELVES: [(&str, &str, &[E]); 7] = [
        ("Mending", "heals", &[E::Heal, E::FullHeal, E::Regen]),
        ("Raising the fallen", "raises", &[E::Revive]),
        ("Lifting conditions", "cures", &[E::Cleanse, E::Panacea]),
        ("Protection", "protects", &[E::Barrier, E::Evasion]),
        ("Adrenaline", "fires up", &[E::Adrenaline]),
        ("Throwing", "throw", &[E::ThrownAll]),
        ("Learning", "teaches", &[E::Experience]),
    ];
    let mut rows: Vec<CounterRow> = Vec::new();
    for (name, tag, wanted) in SHELVES {
        let shelf = CONSUMABLES.iter().filter(|c| wanted.contains(&c.effect)).map(|c| {
            page_row(c.name, item(c.key), vec![c.description.to_string(), what_it_does(c)]).tile().tagged(tag)
        });
        rows.extend(under(name, shelf.collect()));
    }
    let portal = page_row("Town Portal", item("town_portal"), vec!["Takes the party home from the Shifting Lands, with everything it is carrying. It does not work in a delve.".into()]);
    rows.extend(under("Going home", vec![portal.tile().tagged("way out")]));
    let trophy = page_row("Eye of an Elite", item("elite_eye"), vec!["Every elite you beat leaves one, named after it. The red trader, who is on some shop floors of a delve, lets you pull a red piece out of the Meld for one of any kind. Pull as often as you have eyes: the longer you go without an epic, the likelier one is. What you bring home can be carried down again from the Vault-Deep.".into()]);
    rows.extend(under("Trophies", vec![trophy.tile().tagged("trade")]));
    rows
}

fn what_it_does(c: &meld_proto::consumables::ConsumableDef) -> String {
    use meld_proto::consumables::ConsumableEffect as E;
    let does = match c.effect {
        E::Heal => "Gives back a share of the drinker's health at once.",
        E::FullHeal => "Gives back all of the drinker's health.",
        E::Regen => "Gives back health a little at a time.",
        E::Revive => "Puts a fallen hero back on their feet.",
        E::Cleanse => "Ends dread, confusion and frenzy.",
        E::Panacea => "Ends every harmful condition.",
        E::Barrier => "Puts up a Barrier that takes blows before you do.",
        E::Evasion => "Makes you harder to hit for a while.",
        E::Adrenaline => "Fills up a Hunter's adrenaline. It does nothing for anyone else.",
        E::ThrownAll => "Hits every enemy at once.",
        E::Experience => "Gives experience to whoever drinks it.",
    };
    let who = c.only_class.map(|class| format!(" Only a {class:?} can use it.")).unwrap_or_default();
    format!("{does}{who}")
}

fn materials() -> Vec<CounterRow> {
    use meld_proto::materials::{MaterialClass as M, MATERIALS};
    let mut rows = Vec::new();
    for (name, class) in [
        ("Reagents", M::Reagent),
        ("Ore", M::Ore),
        ("Refined stock", M::Refined),
        ("Trophies", M::Trophy),
        ("Timber", M::Wood),
        ("Stone", M::Stone),
    ] {
        let shelf = MATERIALS.iter().filter(|m| m.class == class).map(|m| {
            let says = vec![m.description.to_string(), crate::city::material_blurb(m.key)];
            page_row(m.name, item(m.key), says).tile().tagged(class.wire())
        });
        rows.extend(under(name, shelf.collect()));
    }
    rows
}

fn classes() -> Vec<CounterRow> {
    crate::screens::CLASS_INFO
        .iter()
        .map(|c| {
            let says = vec![c.role.to_string(), meld_proto::perks::class_blurb(c.key)];
            page_row(c.name, Some(Art::Class(c.key.to_string())), says)
        })
        .collect()
}

fn beasts(killed: &[BeastView]) -> Vec<CounterRow> {
    let shelf = |boss: bool| {
        let mut rows: Vec<CounterRow> = killed.iter().filter(|b| b.boss == boss).map(beast).collect();
        rows.sort_by(|a, b| a.name.cmp(&b.name));
        rows
    };
    let mut rows = under("Creatures", shelf(false));
    rows.extend(under("Bosses", shelf(true)));
    rows
}

fn beast(b: &BeastView) -> CounterRow {
    let name = meld_proto::bosses::display_name(&b.creature).map_or_else(|| display_name(&b.creature), str::to_string);
    let art = if b.boss { Art::Boss(b.creature.clone()) } else { Art::Creature(b.creature.clone()) };
    let line = |lead: &str, what: &[DamageType]| {
        if what.is_empty() {
            return String::new();
        }
        format!("{lead} {}.", listed(what.iter().map(|t| t.to_wire().to_lowercase())))
    };
    let home = if b.lives_in.is_empty() {
        String::new()
    } else {
        format!("Lives in: {}.", listed(b.lives_in.iter().map(|w| w.replace('_', " "))))
    };
    let blow = if b.winds_up.is_empty() {
        String::new()
    } else {
        format!("Its heavy blow is \"{}\"", b.winds_up)
    };
    let says = vec![
        home,
        line("Hurt more by", &b.hurt_by),
        line("Shrugs off", &b.shrugs_off),
        line("Untouched by", &b.immune_to),
        line("Mended by", &b.healed_by),
        blow,
    ];
    let mut row = page_row(&name, Some(art), says).tile().tagged(format!("{} killed", b.killed));
    row.sub = format!("Killed {}", b.killed);
    row
}

/// `a, b and c`.
fn listed(words: impl Iterator<Item = String>) -> String {
    let words: Vec<String> = words.collect();
    match words.split_last() {
        Some((last, rest)) if !rest.is_empty() => format!("{} and {last}", rest.join(", ")),
        Some((last, _)) => last.clone(),
        None => String::new(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn page(i: usize) -> CounterView {
        library_view(i, &BestiaryData { loaded: true, ..default() })
    }

    #[test]
    fn every_page_says_something_about_everything_on_it() {
        for (i, (name, _)) in PAGES.iter().enumerate().take(5) {
            let v = page(i);
            assert!(!v.rows.is_empty(), "{name} is blank");
            assert!(v.rows[0].current, "{name} opens with nothing to read");
            assert!(v.nav[i].on);
            for r in &v.rows {
                assert!(r.describe.first().is_some_and(|l| !l.is_empty()), "{name}: {} says nothing", r.name);
                assert!(r.verb.is_empty() && r.enabled, "{name}: {} is for reading", r.name);
            }
        }
    }

    #[test]
    fn nothing_a_player_can_hold_is_left_out() {
        let (supplies, materials) = (page(2), page(3));
        for c in meld_proto::consumables::CONSUMABLES {
            assert_eq!(supplies.rows.iter().filter(|r| r.art == item(c.key)).count(), 1, "{}", c.name);
        }
        for m in meld_proto::materials::MATERIALS {
            assert_eq!(materials.rows.iter().filter(|r| r.art == item(m.key)).count(), 1, "{}", m.name);
        }
    }

    #[test]
    fn every_condition_is_explained_and_wears_the_badge_it_wears_in_a_fight() {
        // Only a creature that was just knocked has the first, and the second is gone at once.
        const UNSEEN: [&str; 2] = ["gauge_guard", "insight"];
        for name in statuses::AFFLICTIONS.iter().chain(statuses::BOONS).filter(|n| !UNSEEN.contains(n)) {
            let known: Vec<_> = CONDITIONS.iter().filter(|c| c.names.contains(name)).collect();
            assert_eq!(known.len(), 1, "{name}");
            let token = if ["barrier", "regen", "evasion"].contains(name) { format!("{name}:5") } else { name.to_string() };
            // "slowed" is only ever what a blow reports; what a body wears is one of the others.
            if *name != "slowed" {
                let badge = crate::battle::status_effects(&[token]);
                assert_eq!(badge.first().copied(), Some((known[0].art, known[0].title)), "{name}");
            }
            assert_eq!(statuses::is_affliction(name), !ended_by(name).is_empty(), "{name}");
        }
    }

    #[test]
    fn the_cures_it_names_are_real() {
        use meld_proto::consumables::{consumable, ConsumableEffect};
        assert_eq!(meld_proto::skills::skill("poultice").map(|s| (s.name, s.class)), Some(("Poultice", "keeper")));
        assert_eq!(meld_proto::skills::skill("sanctuary").map(|s| (s.name, s.class)), Some(("Sanctuary", "resonant")));
        let cleanse = consumable("clarity_draught").expect("a Clarity Draught");
        assert_eq!((cleanse.name, cleanse.effect), ("Clarity Draught", ConsumableEffect::Cleanse));
    }

    #[test]
    fn the_bestiary_holds_what_was_killed_and_names_nothing_else() {
        assert!(page(5).rows.is_empty());
        for (i, (name, _)) in PAGES.iter().enumerate() {
            let words = page(i).rows.iter().fold(page(i).flat(), |all, r| all + "\n" + &r.describe.join("\n"));
            for (_, title) in meld_proto::bosses::BOSSES {
                assert!(!words.contains(title), "{name} gives away {title}");
            }
        }
        let killed = |creature: &str, boss| BeastView {
            creature: creature.into(),
            killed: 3,
            boss,
            lives_in: if boss { vec![] } else { vec!["field".into(), "forest".into()] },
            hurt_by: vec![DamageType::Fire, DamageType::Slash],
            winds_up: if boss { String::new() } else { "Briar Pounce!".into() },
            ..default()
        };
        let data = BestiaryData { loaded: true, beasts: vec![killed("briarlord", true), killed("forest_bloom_stalker", false)] };
        let v = library_view(5, &data);
        let names: Vec<&str> = v.rows.iter().map(|r| r.name.as_str()).collect();
        assert_eq!(names, ["Forest Bloom Stalker", "The Briar Lord"]);
        let says = v.rows[0].describe.join("\n");
        for want in ["Lives in: field and forest.", "Hurt more by fire and slash.", "Briar Pounce!"] {
            assert!(says.contains(want), "{want}: {says}");
        }
    }
}
