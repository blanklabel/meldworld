//! What each item does, in numbers, worked out from `balance.toml` the way the fight does it.
//! The client shows these lines wherever it describes an item (UX-50).

use meld_balance::Balance;
use meld_proto::affixes::plates;
use meld_proto::consumables::{ConsumableDef, ConsumableEffect as E, CONSUMABLES};
use meld_proto::realtime::supplies::Supply;

use crate::ability_effects::{pct, trim};

pub fn supplies(balance: &Balance) -> Vec<Supply> {
    CONSUMABLES
        .iter()
        .map(|c| Supply { key: c.key.into(), effect: effect_line(c, balance), hp_share: hp_share(c, balance) })
        .collect()
}

/// The share of max HP it gives at once.
pub fn hp_share(c: &ConsumableDef, balance: &Balance) -> Option<f64> {
    let dose = balance.consumable.potency_mult(c.potency);
    match c.effect {
        E::Heal => Some((balance.battle.item_heal_fraction * dose).min(1.0)),
        E::FullHeal => Some(1.0),
        E::Revive => Some((balance.consumable.revive_hp_fraction * dose).min(1.0)),
        _ => None,
    }
}

/// HP given back every drip, and in all before it has faded away.
pub fn regen(c: &ConsumableDef, balance: &Balance) -> (i32, i32) {
    let b = &balance.battle;
    let each = (f64::from(balance.consumable.regen_amount) * balance.consumable.potency_mult(c.potency)).round() as i32;
    let drips = (b.regen_fades_every_ms / b.regen_every_ms.max(1)).max(1) as i32;
    let (mut left, mut total) = (each, 0);
    while left > 0 {
        total += left * drips;
        left -= (f64::from(left) * b.regen_decay_fraction).round().max(1.0) as i32;
    }
    (each, total)
}

pub fn effect_line(c: &ConsumableDef, balance: &Balance) -> String {
    let (b, con) = (&balance.battle, &balance.consumable);
    let dose = con.potency_mult(c.potency);
    let of_max = |share: f64| if share >= 0.995 { "all of their HP".to_string() } else { format!("{} of max HP", pct(share)) };
    let share = hp_share(c, balance).unwrap_or(0.0);
    match c.effect {
        E::Heal | E::FullHeal => format!("Heals {}. Does not revive.", of_max(share)),
        E::Revive => format!("Revives a fallen hero with {}.", of_max(share)),
        E::Regen => {
            let (each, total) = regen(c, balance);
            format!("Heals {each} HP every {}s, fading: about {total} HP in all. Only in a fight.", trim(b.regen_every_ms as f64 / 1000.0))
        }
        E::Barrier => {
            let n = (f64::from(con.barrier_plates) * dose).round().max(1.0) as i32;
            let n = n.min(i32::from(b.max_effect_stacks));
            format!("Gives {}. Each stops one whole hit. One falls off every {} turns. Only in a fight.", plates(n), b.plate_lasts_turns)
        }
        E::Evasion => format!(
            "+{}% chance to dodge, less {} each turn. Only in a fight.",
            (f64::from(con.evasion_pct) * dose).round(),
            pct(b.shifter_flicker_decay),
        ),
        E::Adrenaline => format!(
            "+{} Adrenaline, out of {}. Hunters only, in a fight.",
            (f64::from(con.adrenaline_amount) * dose).round(),
            b.hunter_adrenaline_max,
        ),
        E::Cleanse => "Cures dread, confusion and frenzy. Heals nothing.".into(),
        E::Panacea => "Cures every harmful condition. Heals nothing.".into(),
        E::Experience => format!("Gives one hero {} XP.", con.insight_mote_xp),
        E::ThrownAll => {
            let kind = c.damage_type.map(|t| format!("{t:?} ")).unwrap_or_default().to_lowercase();
            let who = c.only_class.map(|k| format!("{k:?}s only, in a fight.")).unwrap_or_else(|| "Only in a fight.".into());
            format!("Hits every enemy for {} of your attack in {kind}damage. {who}", pct(con.thrown_atk_mult * dose))
        }
    }
}
