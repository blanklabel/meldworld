//! What a delve floor that lists `supplies` hands out (DG-118).

use super::*;
use meld_proto::consumables::{consumable, is_of_use, ConsumableEffect};

/// What a won fight's own potion roll comes to on a floor with these `supplies`: something the
/// party has no use for is traded for one of them, and nothing at all sometimes is.
pub(super) fn from_a_fight(supplies: &[String], rolled: &str, party: &[CharacterClass], chance: f64, seed: u64) -> String {
    let useful = |k: &str| consumable(k).is_some_and(|c| is_of_use(c, party));
    if supplies.is_empty() || useful(rolled) || (rolled.is_empty() && roll_unit(seed) >= chance) {
        return rolled.to_string();
    }
    // As with the ordinary roll, only a chest or a shop gives out a revive.
    let revives = |k: &str| consumable(k).is_some_and(|c| c.effect == ConsumableEffect::Revive);
    let given: Vec<&String> = supplies.iter().filter(|k| !revives(k)).collect();
    let pick = roll_unit(seed ^ hash_str("which supply")) * given.len() as f64;
    given.get(pick as usize).map(|k| k.to_string()).unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fights(supplies: &[&str], rolled: &str, party: &[CharacterClass]) -> Vec<String> {
        let supplies: Vec<String> = supplies.iter().map(|s| s.to_string()).collect();
        (0..4000u64).map(|i| from_a_fight(&supplies, rolled, party, 0.25, i.wrapping_mul(0x9e37_79b9_7f4a_7c15))).collect()
    }

    #[test]
    fn a_floor_with_supplies_gives_them_out_as_often_as_it_says() {
        let got = fights(&["bloom_salve", "bulwark_tonic", "waking_salt"], "", &[CharacterClass::Explorer]);
        let share = |k: &str| got.iter().filter(|g| *g == k).count() as f64 / got.len() as f64;
        assert!((share("") - 0.75).abs() < 0.03, "{}", share(""));
        assert!((share("bloom_salve") - 0.125).abs() < 0.03 && (share("bulwark_tonic") - 0.125).abs() < 0.03);
        assert_eq!(share("waking_salt"), 0.0, "a revive comes out of a chest");
        assert!(fights(&[], "", &[]).iter().all(String::is_empty), "any other floor is as it was");
    }

    #[test]
    fn what_nobody_can_use_is_traded_and_what_somebody_can_is_kept() {
        let lone = [CharacterClass::Explorer];
        for useless in ["caltrops", "fire_pot", "fury_philtre"] {
            assert!(fights(&["bloom_salve"], useless, &lone).iter().all(|g| g == "bloom_salve"), "{useless}");
            assert!(fights(&[], useless, &lone).iter().all(|g| g == useless), "only where supplies are listed");
        }
        assert!(fights(&["bloom_salve"], "ghostdust", &lone).iter().all(|g| g == "ghostdust"));
        let hunters = [CharacterClass::Explorer, CharacterClass::Hunter];
        assert!(fights(&["bloom_salve"], "fury_philtre", &hunters).iter().all(|g| g == "fury_philtre"));
    }
}
