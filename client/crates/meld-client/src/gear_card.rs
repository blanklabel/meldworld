//! What a piece of gear does, in words a new player knows (UX-44). The equip picker and the
//! list of everything held both draw [`card`].

use bevy::prelude::*;
use bevy::ui_widgets::Button;
use meld_client::net::GearLine;
use meld_proto::affixes::Affix;
use meld_proto::enums::{CharacterClass, DamageType, Insurance};
use meld_proto::equipment::{self as eq, ArmorWeight, GearBonus, ItemFamily};

use crate::city::CurrentRow;
use crate::icons::spawn_icon;
use crate::overlays::{found_in_the_way, insurance_color, insurance_of, wearing};
use crate::world_render::WorldAssets;
use crate::{
    category_gear, class_display, gear_block_reason, glass, off_hand_in_the_way, rarity_color, GearButton, GearSource,
    InventoryData, PickerUnequipButton, RunGearData,
};

/// A row of the picker or of the list, and where the cursor goes when it is pressed.
#[derive(Component)]
pub(crate) struct GearRow {
    pub(crate) gear_id: String,
    pub(crate) at: usize,
}

/// Everything hero `member` could have in `slot`: what is on them, then what could be, then
/// what their class cannot wear.
pub(crate) fn candidates<'a>(
    inv: &'a InventoryData,
    run: &'a RunGearData,
    slot: &str,
    member: usize,
    class: Option<&str>,
) -> Vec<(GearSource, &'a GearLine)> {
    let from = |source: GearSource, pool: &'a [GearLine]| {
        category_gear(pool, slot, member, class).into_iter().map(move |g| (source, g)).collect::<Vec<_>>()
    };
    let mut all = from(GearSource::RunLoot, &run.gear);
    all.extend(from(GearSource::Vault, &inv.gear));
    let on: Vec<&str> = wearing(slot, member, class, &inv.gear, &run.gear).iter().map(|g| g.gear_id.as_str()).collect();
    all.sort_by_key(|(_, g)| (!on.contains(&g.gear_id.as_str()), gear_block_reason(g, class).is_some()));
    all
}

/// Where a piece stands with the hero looking at it.
#[derive(Clone, Copy)]
pub(crate) enum Beside<'a> {
    /// It is what they have on.
    Worn,
    /// The slot has room for it.
    Room,
    /// It would take this one's place.
    Instead(&'a GearLine),
    /// Nobody in particular is looking.
    Nobody,
}

pub(crate) fn beside<'a>(
    g: &GearLine,
    member: usize,
    class: Option<&str>,
    vault: &'a [GearLine],
    run: &'a [GearLine],
) -> Beside<'a> {
    let worn = wearing(&g.slot, member, class, vault, run);
    if worn.iter().any(|w| w.gear_id == g.gear_id) {
        return Beside::Worn;
    }
    if worn.len() < eq::category_capacity(&g.slot) {
        return Beside::Room;
    }
    worn.into_iter().min_by_key(|w| crate::overlays::gear_slot_stat(w)).map_or(Beside::Room, Beside::Instead)
}

/// The piece's numbers with its affixes and its price counted in, as the fight counts them.
fn totals(g: &GearLine, class: Option<CharacterClass>) -> GearBonus {
    let mut b = GearBonus { atk: g.atk_bonus, def: g.def_bonus, spd: g.spd_bonus, ..default() };
    eq::fold_affixes(&mut b, &g.affixes, class);
    eq::fold_chase_tiers(&mut b, &g.unique_key, &g.set_key);
    b
}

/// The five numbers a piece can carry: name, amount and what it is for.
fn stats(g: &GearLine, class: Option<CharacterClass>) -> [(&'static str, i32, &'static str); 5] {
    let b = totals(g, class);
    [
        ("Attack", b.atk - b.penalty_atk, "Hits with the weapon hurt more. Magic does not use it."),
        ("Defense", b.def - b.penalty_def, "Cuts, stabs and blunt blows hurt you less."),
        ("Ward", b.ward, "Magic hurts you less: fire, ice and the like."),
        ("Speed", b.spd - b.penalty_spd, "Your turns come round sooner."),
        ("Health", -b.penalty_max_hp, "How much it takes to bring you down."),
    ]
}

/// The one number a slot is chosen by, against what is worn: `+4 attack`.
pub(crate) fn headline(g: &GearLine, beside: Beside, class: Option<&str>) -> (String, Color) {
    let class = class.and_then(eq::class_from_key);
    let at = match g.slot.as_str() {
        "main_hand" => 0,
        "accessory" => 3,
        _ => 1,
    };
    let (name, mine, _) = stats(g, class)[at];
    let name = name.to_lowercase();
    match beside {
        Beside::Worn => ("Wearing it".into(), glass::DIM),
        Beside::Room => ("There is room for it".into(), glass::GOOD),
        Beside::Nobody => (String::new(), glass::DIM),
        Beside::Instead(w) => match mine - stats(w, class)[at].1 {
            0 => (format!("Same {name}"), glass::DIM),
            n if n > 0 => (format!("{n} more {name}"), glass::GOOD),
            n => (format!("{} less {name}", -n), glass::WARN),
        },
    }
}

/// What a kind of hit is called.
pub(crate) fn hits(kind: DamageType) -> &'static str {
    match kind {
        DamageType::Slash => "cuts",
        DamageType::Pierce => "stabs",
        DamageType::Blunt => "blunt blows",
        DamageType::Water => "water",
        DamageType::Ice => "ice",
        DamageType::Fire => "fire",
        DamageType::Lightning => "lightning",
        DamageType::Wind => "wind",
        DamageType::Earth => "earth",
        DamageType::Poison => "poison",
        DamageType::Infernal => "hellfire",
        DamageType::Celestial => "holy light",
        DamageType::Shadow => "shadow",
        DamageType::Mind => "blows to the mind",
        DamageType::Ethereal => "sound",
        DamageType::None => "hits like that",
    }
}

pub(crate) fn listed(words: Vec<&str>) -> String {
    match words.as_slice() {
        [] => String::new(),
        [one] => one.to_string(),
        [rest @ .., last] => format!("{} and {last}", rest.join(", ")),
    }
}

/// The starting weapon carries no family of its own: it is whatever its wearer's class holds.
fn weapon(g: &GearLine, class: Option<CharacterClass>) -> Option<ItemFamily> {
    let hand = g.slot == "main_hand" || g.slot == "off_hand";
    let starter = || class.filter(|_| g.slot == "main_hand" && g.family.is_empty()).and_then(eq::starter_weapon);
    ItemFamily::from_wire(&g.family).or_else(starter).filter(|_| hand)
}

fn about_the_weapon(f: ItemFamily, brand: Option<DamageType>) -> Vec<String> {
    let mut out = Vec::new();
    match (f, brand.or(f.damage_type())) {
        (ItemFamily::Shield, _) => {}
        (_, Some(kind)) => out.push(format!("Its hits are {}. Creatures weak to that are hurt more, and some resist it.", hits(kind))),
        (_, None) => out.push("Magic is worked through it. A plain hit with it is a blunt blow.".into()),
    }
    if f.reaches_past_the_front() {
        out.push("It reaches creatures standing at the back at full strength.".into());
    }
    if f.sweeps_a_rank() {
        out.push("One swing hits a whole row of creatures.".into());
    }
    if f.reserves_off_hand() {
        out.push("It takes both hands, so the other hand stays empty.".into());
    }
    out
}

fn about_the_armor(w: ArmorWeight) -> String {
    let of = |worse: bool| {
        let kinds = eq::weight_profile(w).iter().filter(|(_, steps)| (*steps > 0) == worse);
        listed(kinds.map(|(kind, _)| hits(*kind)).collect())
    };
    let what = match w {
        ArmorWeight::Heavy => "Heavy armor",
        ArmorWeight::Medium => "Medium armor",
        ArmorWeight::Light => "Light armor",
        ArmorWeight::Robe => "A robe",
    };
    format!("{what}: {} hurt less, {} hurt more.", of(false), of(true))
}

/// What an affix does. `None` for the ones already counted in [`stats`].
fn affix(a: &Affix, class: Option<CharacterClass>) -> Option<String> {
    let m = a.magnitude;
    let kind = || a.element.as_deref().and_then(DamageType::from_wire).map_or("hits like that", hits);
    let ally = || a.ally_class.as_deref().map_or_else(|| "certain ally".to_string(), meld_proto::affixes::pretty_class);
    let says = match a.key.as_str() {
        "atk" | "def" | "spd" | "ward" => return None,
        "resist" => format!("{} hurt you {}% less.", crate::city::capital(kind()), m.clamp(0, 100)),
        "brand" => format!("Your weapon hits with {}.", kind()),
        "element_power" => format!("When you hit with {}, it hurts {m}% more.", kind()),
        "barrier" => format!("You start each fight behind {}. Each stops one blow.", meld_proto::affixes::plates(meld_proto::affixes::bulwark_plates(m))),
        "regen" => format!("You start each fight healing {m} at a time. It fades."),
        "evasion" => format!("You start each fight {m}% harder to hit. It fades."),
        "adrenaline_primed" => format!("You start each fight with {m} Adrenaline to spend."),
        "focus_slot" => format!("You can hold {m} more Focus at once."),
        "pace_setter" | "breach_primed" => format!("You start each fight {m}% of the way to your first turn."),
        "mender_regen" => format!("The healing you always have gives {m}% more of your health."),
        "runner_dodge" => format!("You are {m}% harder to hit, always."),
        "undead_bane" => format!("You hurt the undead {m}% more."),
        "tempered_start" => format!("You start each fight with {m}% more attack."),
        "grafted_bloom" => format!("Your magic is {m}% stronger."),
        "rooted_start" => format!("You start each fight behind {}. Each stops one blow.", meld_proto::affixes::plates(meld_proto::affixes::rooted_plates(m))),
        "masterwork" => format!("Well made: it lasts {m}% longer."),
        "ally_atk" => format!("{m} more attack while a {} is in the party.", ally()),
        "ally_def" => format!("{m} more defense while a {} is in the party.", ally()),
        _ => return Some(a.describe()),
    };
    let only = a.def().and_then(|d| d.only_class).filter(|c| class != Some(*c));
    Some(match only {
        Some(c) => format!("Only for a {}: {says}", meld_proto::affixes::pretty_class(eq::class_key(c))),
        None => says,
    })
}

/// Everything else it does, one thing to a line.
fn also(g: &GearLine, class: Option<CharacterClass>) -> Vec<String> {
    let mut out = Vec::new();
    if let Some(f) = weapon(g, class) {
        let brand = totals(g, class).brand.as_deref().and_then(DamageType::from_wire);
        out.extend(about_the_weapon(f, brand));
        if g.slot == "main_hand" && class.is_some_and(|c| eq::strikes_twice(c, Some(f))) {
            out.push("A Shifter strikes twice with it, once with each blade.".into());
        }
    }
    if eq::is_armor_slot(&g.slot) {
        out.extend(ArmorWeight::from_wire(&g.armor_weight).map(about_the_armor));
    }
    out.extend(g.affixes.iter().filter(|a| a.key != "brand" || weapon(g, class).is_none()).filter_map(|a| affix(a, class)));
    if let Some(set) = meld_proto::uniques::set(&g.set_key) {
        let gives = [(set.party_atk, "attack"), (set.party_def, "defense"), (set.party_spd, "speed")];
        let gives: Vec<String> = gives.iter().filter(|(n, _)| *n > 0).map(|(n, what)| format!("{n} {what}")).collect();
        out.push(format!(
            "Part of the {} set. Wear {} of them and everyone in the party gets {}.",
            set.name,
            set.pieces_required,
            listed(gives.iter().map(String::as_str).collect())
        ));
    }
    if out.is_empty() && stats(g, class).iter().all(|s| s.1 == 0) {
        out.push("It adds nothing. Whatever you find for here is better.".into());
    }
    out
}

/// When it is lost. Whatever its kind, a piece found on this dive is only theirs once it is home.
fn kept(kind: Insurance, found: bool) -> &'static str {
    match kind {
        Insurance::Ephemeral => "It burns up when you get home, or when its wearer falls.",
        _ if found => "Found on this dive. Get it home and it is yours. If the party falls, it is lost.",
        Insurance::Insured => "Yours even if the party falls, but it wears down each time its wearer does.",
        Insurance::Standard => "Yours, until the party falls while it is worn.",
    }
}

fn wear_line(g: &GearLine) -> String {
    if g.max_durability <= 0 {
        return "Broken: it does nothing until the Forge mends it.".into();
    }
    format!("Condition {} of {}", g.max_durability, g.base_max_durability)
}

/// Its numbers on one line, then the rest of what it does, for a counter's slip.
pub(crate) fn in_words(g: &GearLine) -> Vec<String> {
    let of = eq::class_from_key(&g.class_key);
    let numbers: Vec<String> = stats(g, of).iter().filter(|s| s.1 != 0).map(|(stat, n, _)| format!("{stat} {n:+}")).collect();
    std::iter::once(numbers.join(", ")).chain(also(g, of)).collect()
}

/// `g` in the hand: its picture, its numbers and what each is for, and the rest of what it does.
pub(crate) fn card(
    col: &mut ChildSpawnerCommands,
    (g, found): (&GearLine, bool),
    beside: Beside,
    class: Option<&str>,
    wa: Option<&WorldAssets>,
) {
    let (name, kind) = crate::icons::piece(g, class);
    let of = class.or(Some(g.class_key.as_str())).and_then(eq::class_from_key);
    let centre = || (Node { justify_content: JustifyContent::Center, flex_shrink: 0.0, ..default() },);
    col.spawn(centre()).with_children(|p| {
        p.spawn(glass::niche(84.0, true)).with_children(|n| {
            spawn_icon(n, wa, &kind, 64.0);
            crate::shine::glint(n, &g.name);
        });
    });
    col.spawn((glass::text(name, 18.0, rarity_color(&g.name)), TextLayout::justify(Justify::Center)));
    let against = match beside {
        Beside::Instead(w) => format!("Compared with your {}", crate::icons::piece(w, class).0),
        Beside::Worn => "Wearing it".into(),
        Beside::Room => "There is room for it".into(),
        Beside::Nobody if g.class_key.is_empty() => "For anyone".into(),
        Beside::Nobody => for_whom(&g.class_key),
    };
    col.spawn((glass::text(against, 14.0, glass::DIM), TextLayout::justify(Justify::Center)));
    let theirs = match beside {
        Beside::Instead(w) => Some(stats(w, of)),
        Beside::Room => Some(std::array::from_fn(|_| ("", 0, ""))),
        _ => None,
    };
    for (i, (stat, n, what_for)) in stats(g, of).into_iter().enumerate() {
        let was = theirs.as_ref().map_or(n, |t| t[i].1);
        if n == 0 && was == 0 {
            continue;
        }
        col.spawn(Node { flex_direction: FlexDirection::Column, row_gap: Val::Px(1.0), flex_shrink: 0.0, ..default() }).with_children(|b| {
            b.spawn(Node { justify_content: JustifyContent::SpaceBetween, ..default() }).with_children(|line| {
                line.spawn(glass::text(format!("{stat} {n:+}"), 18.0, glass::TEXT));
                let (words, tint) = match n - was {
                    0 => (String::new(), glass::DIM),
                    d if d > 0 => (format!("{d} more"), glass::GOOD),
                    d => (format!("{} less", -d), glass::WARN),
                };
                line.spawn(glass::text(words, 18.0, tint));
            });
            b.spawn(glass::text(what_for, 14.0, glass::DIM));
        });
    }
    crate::counter_panel::slip(col, &also(g, of));
    if let Beside::Instead(w) = beside {
        let lost: Vec<String> = w.affixes.iter().filter_map(|a| affix(a, of)).collect();
        if !lost.is_empty() {
            col.spawn(glass::text("You would give up:", 14.0, glass::WARN));
            for line in lost {
                col.spawn(glass::text(line, 14.0, glass::DIM));
            }
        }
    }
    let kind = insurance_of(&g.insurance);
    col.spawn(glass::text(kept(kind, found), 14.0, insurance_color(kind)));
    col.spawn(glass::text(wear_line(g), 14.0, if g.max_durability <= 0 { glass::WARN } else { glass::DIM }));
    if let Some(u) = meld_proto::uniques::unique(&g.unique_key) {
        col.spawn(glass::text(format!("\"{}\"", u.flavour), 14.0, glass::DIM));
    }
}

/// The picker's shelf: every piece that could go in the slot, and the one in hand lit.
pub(crate) fn shelf(
    col: &mut ChildSpawnerCommands,
    pieces: &[(GearSource, &GearLine)],
    on: usize,
    (member, class): (usize, Option<&str>),
    (vault, run): (&[GearLine], &[GearLine]),
    wa: Option<&WorldAssets>,
) {
    if pieces.is_empty() {
        col.spawn(glass::text("Nothing for here yet. Creatures and chests drop it.", 14.0, glass::DIM));
    }
    for (at, (source, g)) in pieces.iter().enumerate() {
        let blocked = gear_block_reason(g, class);
        let (name, kind) = crate::icons::piece(g, class);
        let mut row = col.spawn((Button, GearRow { gear_id: g.gear_id.clone(), at }, glass::row_chip(on == at)));
        if on == at {
            row.insert(CurrentRow);
        }
        row.with_children(|b| {
            b.spawn(Node { flex_shrink: 0.0, ..default() }).with_children(|n| {
                spawn_icon(n, wa, &kind, 40.0);
                crate::shine::glint(n, &g.name);
            });
            b.spawn(Node { flex_direction: FlexDirection::Column, row_gap: Val::Px(3.0), flex_grow: 1.0, flex_basis: Val::Px(0.0), ..default() }).with_children(|t| {
                t.spawn(glass::text(name, 14.0, if blocked.is_some() { glass::DIM } else { rarity_color(&g.name) }));
                let (words, tint) = match blocked {
                    Some(why) => (why, glass::WARN),
                    None => headline(g, beside(g, member, class, vault, run), class),
                };
                t.spawn(glass::text(words, 14.0, tint));
            });
            if matches!(source, GearSource::RunLoot) {
                b.spawn(glass::text("this dive", 14.0, glass::DIM));
            }
        });
    }
}

/// The piece in hand, with the buttons that act on it.
pub(crate) fn in_hand(
    col: &mut ChildSpawnerCommands,
    piece: Option<&(GearSource, &GearLine)>,
    (member, class): (usize, Option<&str>),
    (vault, run): (&[GearLine], &[GearLine]),
    wa: Option<&WorldAssets>,
) {
    let wide = |on| glass::chip_sized(on, Val::Percent(100.0));
    if let Some(&(source, g)) = piece {
        let near = beside(g, member, class, vault, run);
        let theirs = g.equipped_hero_slot == Some(member);
        let blocked = gear_block_reason(g, class);
        if let Some(why) = &blocked {
            col.spawn(glass::text(crate::city::capital(why), 14.0, glass::WARN));
        } else if !matches!(near, Beside::Worn) {
            let (own_pool, put_down) = match source {
                GearSource::Vault => (vault, found_in_the_way(g, member, class, vault, run)),
                GearSource::RunLoot => (run, Vec::new()),
            };
            let does = GearButton {
                gear_id: g.gear_id.clone(),
                source,
                target_hero_slot: member,
                free_first: off_hand_in_the_way(own_pool, g, member),
                put_down,
                banked_on: theirs,
            };
            col.spawn((Button, does, wide(true))).with_child(glass::text("Put on  [Enter]", 18.0, glass::TITLE));
        }
        if theirs {
            let off = PickerUnequipButton { category: category_of(&g.slot), member };
            col.spawn((Button, off, glass::chip_sized_warn(false, Val::Percent(100.0)))).with_child(glass::text("Take off", 18.0, glass::WARN));
        }
        card(col, (g, source == GearSource::RunLoot), near, class, wa);
    }
}

fn category_of(slot: &str) -> &'static str {
    crate::GEAR_CATEGORIES.into_iter().find(|c| *c == slot).unwrap_or("accessory")
}

pub(crate) fn for_whom(class_key: &str) -> String {
    let class = class_display(class_key);
    let an = if class.starts_with(['A', 'E', 'I', 'O', 'U']) { "an" } else { "a" };
    format!("For {an} {class}")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn piece(slot: &str) -> GearLine {
        GearLine { gear_id: slot.into(), name: "Rare Thing".into(), slot: slot.into(), max_durability: 10, base_max_durability: 10, ..default() }
    }

    fn rolled(key: &str) -> Affix {
        Affix { key: key.into(), magnitude: 4, element: Some("FIRE".into()), ally_class: Some("hunter".into()) }
    }

    #[test]
    fn every_affix_says_what_it_does() {
        for d in meld_proto::affixes::AFFIXES {
            let a = rolled(d.key);
            let counted = stats(&GearLine { affixes: vec![a.clone()], ..piece("chest") }, None).iter().any(|s| s.1 == 4);
            match affix(&a, d.only_class) {
                Some(says) => assert!(says != a.describe() && says.contains(['4', 'f']) && says.ends_with('.'), "{}: {says}", d.key),
                None => assert!(counted, "{} is neither said nor counted", d.key),
            }
            assert!(!a.describe().starts_with(&format!("{} +", d.key)), "a bare key: {}", a.describe());
        }
    }

    #[test]
    fn a_class_only_affix_says_who_it_is_for() {
        let a = rolled("adrenaline_primed");
        assert!(affix(&a, Some(CharacterClass::Psyker)).unwrap().starts_with("Only for a Hunter"));
        assert!(affix(&a, Some(CharacterClass::Hunter)).unwrap().starts_with("You start"));
    }

    #[test]
    fn the_numbers_count_affixes_and_a_unique_s_price() {
        let edge = GearLine { atk_bonus: 10, affixes: vec![rolled("atk")], unique_key: "reaver_edge".into(), ..piece("main_hand") };
        let s = stats(&edge, None);
        assert_eq!((s[0].1, s[1].1), (14, -12));
        let worn = GearLine { atk_bonus: 20, ..piece("main_hand") };
        assert_eq!(headline(&edge, Beside::Instead(&worn), None).0, "6 less attack");
        assert_eq!(headline(&worn, Beside::Instead(&edge), None).0, "6 more attack");
        assert_eq!(headline(&worn, Beside::Room, None).0, "There is room for it");
    }

    #[test]
    fn a_weapon_says_how_it_hits() {
        let said = |family: &str, class| also(&GearLine { family: family.into(), ..piece("main_hand") }, class).join(" ");
        assert!(said("bow", None).contains("stabs") && said("bow", None).contains("at the back"));
        assert!(said("whip", None).contains("whole row"));
        assert!(said("spear", None).contains("both hands"));
        assert!(said("globe", None).contains("Magic"));
        assert!(said("dagger", Some(CharacterClass::Shifter)).contains("twice"));
        assert!(!said("sling", Some(CharacterClass::Shifter)).contains("twice"));
        assert!(said("", Some(CharacterClass::Explorer)).contains("cuts"), "a starting blade is its class's own");
        let branded = GearLine { family: "sword".into(), affixes: vec![rolled("brand")], ..piece("main_hand") };
        let says = also(&branded, None).join(" ");
        assert!(says.contains("fire") && !says.contains("cuts"), "{says}");
    }

    #[test]
    fn a_piece_that_does_nothing_says_so() {
        assert!(also(&piece("head"), None)[0].starts_with("It adds nothing"));
        assert!(also(&GearLine { def_bonus: 1, ..piece("head") }, None).is_empty());
    }

    #[test]
    fn armor_says_what_it_is_good_and_bad_against() {
        let plate = also(&GearLine { armor_weight: "heavy".into(), ..piece("chest") }, None).join(" ");
        assert_eq!(plate, "Heavy armor: cuts and stabs hurt less, blunt blows and lightning hurt more.");
    }

    #[test]
    fn gear_found_on_this_dive_never_claims_to_be_safe() {
        for kind in [Insurance::Insured, Insurance::Standard, Insurance::Ephemeral] {
            assert!(!kept(kind, true).contains("even if"), "{kind:?}");
        }
        assert!(kept(Insurance::Insured, false).contains("even if the party falls"));
    }

    #[test]
    fn what_is_worn_is_first_and_in_hand() {
        let mut worn = GearLine { gear_id: "worn".into(), name: "Zzz".into(), equipped_hero_slot: Some(0), ..piece("chest") };
        worn.def_bonus = 3;
        let found = GearLine { gear_id: "found".into(), name: "Aaa".into(), def_bonus: 5, ..piece("chest") };
        let broken = GearLine { gear_id: "broken".into(), max_durability: 0, ..piece("chest") };
        let inv = InventoryData { gear: vec![broken, worn], ..default() };
        let run = RunGearData { gear: vec![found] };
        let ids: Vec<&str> = candidates(&inv, &run, "chest", 0, None).iter().map(|(_, g)| g.gear_id.as_str()).collect();
        assert_eq!(ids, ["worn", "found", "broken"]);
        assert!(matches!(beside(&inv.gear[1], 0, None, &inv.gear, &run.gear), Beside::Worn));
        assert!(matches!(beside(&run.gear[0], 0, None, &inv.gear, &run.gear), Beside::Instead(w) if w.gear_id == "worn"));
    }
}
