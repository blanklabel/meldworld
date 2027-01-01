//! What each item does, in numbers, worked out from `balance.toml` the way the fight does it.
//! The client shows these lines wherever it describes an item (UX-50).

use meld_balance::Balance;
use meld_proto::affixes::plates;
use meld_proto::consumables::{ConsumableDef, ConsumableEffect as E, CONSUMABLES};
use meld_proto::realtime::supplies::Supply;

use crate::ability_effects::pct;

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

/// The share of max HP a Mending Draught gives back before it is spent.
pub fn mending(c: &ConsumableDef, balance: &Balance) -> f64 {
    (balance.consumable.mending_share * balance.consumable.potency_mult(c.potency)).min(1.0)
}

pub fn effect_line(c: &ConsumableDef, balance: &Balance) -> String {
    let (b, con) = (&balance.battle, &balance.consumable);
    let dose = con.potency_mult(c.potency);
    let of_max = |share: f64| if share >= 0.995 { "all of their HP".to_string() } else { format!("{} of max HP", pct(share)) };
    let share = hp_share(c, balance).unwrap_or(0.0);
    match c.effect {
        E::Heal | E::FullHeal => format!("Heals {}. Does not revive.", of_max(share)),
        E::Revive => format!("Revives a fallen hero with {}.", of_max(share)),
        E::Regen => format!("Heals {} over {}s. Only in a fight.", of_max(mending(c, balance)), con.mending_ms / 1000),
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
            ((f64::from(con.adrenaline_amount) * dose).round() as i32).min(b.hunter_adrenaline_max),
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
