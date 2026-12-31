//! Monster ability schema (Creature AI/Combat/Gear spec §1).
//!
//! A `MonsterDefinition` carries a pool of [`MonsterAbility`] options; the
//! server filters the pool at runtime (level gate, cooldown, HP threshold),
//! rolls a weighted choice, and resolves each [`AbilityEffect`] in order.
//! Lives in `meld-proto` so `meld-world` (content) and `meld-battle`
//! (execution) share one schema without depending on each other.

use serde::{Deserialize, Serialize};

use crate::enums::DamageType;

/// What an [`AbilityEffect`] mechanically does.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AbilityEffectKind {
    Damage,
    Heal,
    AtbManipulation,
    Status,
    Steal,
}

/// Which runtime stat a damage/heal/ATB effect scales from.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ScalingBase {
    Attack,
    Magic,
    Level,
    MaxHp,
}

/// Who an effect lands on.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AbilityTarget {
    SingleEnemy,
    AllEnemies,
    MonsterGroup,
    #[serde(rename = "self")]
    SelfCast,
    AllAllies,
}

/// What a `steal` effect takes from the victim's run.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum StealTargetKind {
    Chits,
    Consumable,
    Material,
}

/// One mechanical consequence of a [`MonsterAbility`], resolved in order.
/// All numbers scale dynamically off the monster's *runtime* (world-scaled)
/// stats — `stats[scaling_base] × coefficient`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct AbilityEffect {
    pub effect_kind: AbilityEffectKind,
    /// Required for damage/heal/ATB math; `None` for status/steal.
    #[serde(default)]
    pub scaling_base: Option<ScalingBase>,
    /// Multiplier applied to `scaling_base` (1.5 = 150%).
    #[serde(default)]
    pub coefficient: Option<f64>,
    /// The [`DamageType`] of the effect. Required if `effect_kind` is damage.
    #[serde(default)]
    pub damage_type: Option<DamageType>,
    pub target: AbilityTarget,
    /// Required for status (e.g. `poison`).
    #[serde(default)]
    pub status_name: Option<String>,
    /// Required for status — duration in 100 ms ATB ticks.
    #[serde(default)]
    pub duration_ticks: Option<i32>,
    /// Required for steal.
    #[serde(default)]
    pub steal_target_kind: Option<StealTargetKind>,
}

/// Ordered: a creature in Extremis also counts as Injured (DG-37).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Condition {
    Injured,
    Extremis,
}

impl Condition {
    /// The wire status token a creature in this condition carries.
    pub fn token(self) -> &'static str {
        match self {
            Condition::Injured => "injured",
            Condition::Extremis => "extremis",
        }
    }
}

/// One option in a monster's ability pool, attached to its definition.
/// Pools are permanent per creature kind but expand with level via
/// `min_level` (a L1 spider knows `web`; the L99 one also has `poisonado`).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct MonsterAbility {
    /// Content identifier (e.g. `fire_breath`, `web_bind`).
    pub ability_kind: String,
    /// Text for the client UI shout bubble (e.g. "Flame Burst!").
    pub callout_text: String,
    /// Relative probability weight for AI selection.
    pub weight: i32,
    /// 100 ms ATB ticks before reuse.
    pub cooldown_ticks: i32,
    /// If > 0, the monster shouts but delays execution (channeling).
    pub telegraph_ticks: i32,
    /// If set, the ability is only in the pool while the creature is at least this hurt.
    #[serde(default)]
    pub when: Option<Condition>,
    /// Level gate — the ability joins the pool once the monster's level
    /// reaches this (the "pool grows with level" mechanic).
    #[serde(default)]
    pub min_level: i32,
    /// Only while it wears this form; `None` in any.
    #[serde(default)]
    pub form: Option<Form>,
    /// What answers it, for one that is wound up. `None` goes by who it lands on ([`MonsterAbility::tell`]).
    #[serde(default)]
    pub tell: Option<Tell>,
    /// Ordered list of mechanical consequences.
    pub effects: Vec<AbilityEffect>,
}

/// What answers a wind-up (DG-123). Each is drawn its own way, so the picture is the answer.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Tell {
    /// Closes on one hero: that hero guards.
    Jaws,
    /// So many blows break it, however small, and each takes its share off what lands.
    Plates,
    /// One critical hit, which gets likelier on it the longer it stares.
    Eye,
    /// Nobody touches it: it goes flat by itself, and bursts on whoever strikes it.
    Swell,
}

impl Tell {
    pub const ALL: [Tell; 4] = [Tell::Jaws, Tell::Plates, Tell::Eye, Tell::Swell];

    pub fn token(self) -> &'static str {
        match self {
            Tell::Jaws => "jaws",
            Tell::Plates => "plates",
            Tell::Eye => "eye",
            Tell::Swell => "swell",
        }
    }
}

/// What a wind-up that ends in another creature, and not in a blow, looks like.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Grows {
    /// A slime pulling itself in two.
    Split,
    /// A fungus throwing its spores.
    Spores,
    /// A wolf calling another.
    Howl,
}

impl Grows {
    const ALL: [(Grows, &'static str); 3] = [(Grows::Split, "split"), (Grows::Spores, "spores"), (Grows::Howl, "howl")];

    /// `grows:<how>`, on whoever is winding up to it.
    pub fn token(self) -> String {
        let word = Self::ALL.iter().find(|g| g.0 == self).map_or("", |g| g.1);
        format!("grows:{word}")
    }

    pub fn read<S: AsRef<str>>(statuses: &[S]) -> Option<Grows> {
        let word = statuses.iter().find_map(|s| s.as_ref().strip_prefix("grows:"))?;
        Self::ALL.iter().find(|g| g.1 == word).map(|g| g.0)
    }
}

/// `tell:<tell>` on whoever is winding up, and `tell:plates:<left>:<of>`.
pub const TELL_TOKEN: &str = "tell:";

/// On a wind-up that has had its answer already, so its mark comes down before it lands.
pub const TELL_MET_TOKEN: &str = "tell_met";

/// A wind-up as everybody sees it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Told {
    pub tell: Tell,
    /// Plates still on, and how many there were.
    pub left: u8,
    pub of: u8,
}

impl Told {
    pub fn token(self) -> String {
        match self.tell {
            Tell::Plates => format!("{TELL_TOKEN}plates:{}:{}", self.left, self.of),
            other => format!("{TELL_TOKEN}{}", other.token()),
        }
    }

    /// `None` once it has been answered.
    pub fn read<S: AsRef<str>>(statuses: &[S]) -> Option<Told> {
        if statuses.iter().any(|s| s.as_ref() == TELL_MET_TOKEN) {
            return None;
        }
        let mut parts = statuses.iter().find_map(|s| s.as_ref().strip_prefix(TELL_TOKEN))?.split(':');
        let word = parts.next()?;
        let tell = Tell::ALL.into_iter().find(|t| t.token() == word)?;
        let mut count = || parts.next().and_then(|n| n.parse().ok()).unwrap_or(0);
        Some(Told { tell, left: count(), of: count() })
    }
}

/// A shape a creature can pile itself into (DG-87). One that never changes has none.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Form {
    /// No shape at all. What it starts in, and what is left when the rest of it comes loose.
    Heap,
    /// Stands up and hits one hero, slowly and very hard.
    Giant,
    /// On four legs: quick, and after whoever is weakest.
    Beast,
    /// A neck for everybody.
    Heads,
}

/// `form:<form>` on whoever wears one.
pub const FORM_TOKEN: &str = "form:";

impl Form {
    pub const SHAPES: [Form; 3] = [Form::Giant, Form::Beast, Form::Heads];

    pub fn token(self) -> &'static str {
        match self {
            Form::Heap => "heap",
            Form::Giant => "giant",
            Form::Beast => "beast",
            Form::Heads => "heads",
        }
    }

    pub fn from_token(token: &str) -> Option<Form> {
        [Form::Heap].into_iter().chain(Form::SHAPES).find(|f| f.token() == token)
    }

    pub fn worn<S: AsRef<str>>(statuses: &[S]) -> Option<Form> {
        statuses.iter().find_map(|s| Form::from_token(s.as_ref().strip_prefix(FORM_TOKEN)?))
    }

    /// What is said as it takes shape.
    pub fn shout(self) -> &'static str {
        match self {
            Form::Heap => "HE COMES APART",
            Form::Giant => "HE STANDS UP",
            Form::Beast => "HE DROPS TO ALL FOURS",
            Form::Heads => "ALL OF HIM LOOKS AT YOU",
        }
    }

    /// The blow that finds this shape's weak place, and the one it shrugs off.
    pub fn weak_and_strong(self) -> Option<(DamageType, DamageType)> {
        match self {
            Form::Heap => None,
            Form::Giant => Some((DamageType::Blunt, DamageType::Pierce)),
            Form::Beast => Some((DamageType::Pierce, DamageType::Slash)),
            Form::Heads => Some((DamageType::Slash, DamageType::Blunt)),
        }
    }
}

impl MonsterAbility {
    /// Whether it is an attack: it takes health, now or a little at a time, or robs somebody.
    pub fn hurts(&self) -> bool {
        self.effects.iter().any(|e| match e.effect_kind {
            AbilityEffectKind::Damage | AbilityEffectKind::Steal => true,
            AbilityEffectKind::Status => {
                e.status_name.as_deref().is_some_and(|n| crate::statuses::WEARS_DOWN.contains(&n))
            }
            AbilityEffectKind::Heal | AbilityEffectKind::AtbManipulation => false,
        })
    }

    /// Does this ability land on the WHOLE party rather than one hero?
    ///
    /// The distinction is the one that decides whether an encounter scales with its
    /// audience. A single-target blow is divided by the crowd in front of it: the same
    /// swing that is a quarter of a lone party's incoming damage is a sixteenth of a full
    /// raid's. A wide one is not divided by anything — every hero present takes it — so its
    /// per-hero cost is the same whoever shows up.
    ///
    /// `any`, not `all`: an ability that damages one hero and afflicts the party still
    /// reaches everybody with the half that spreads, and that half is the one that does not
    /// dilute.
    pub fn reaches_the_whole_party(&self) -> bool {
        self.effects.iter().any(|e| e.target == AbilityTarget::AllEnemies)
    }

    pub fn aims_at_one(&self) -> bool {
        self.effects.iter().any(|e| e.target == AbilityTarget::SingleEnemy)
    }
}

/// Whether a blow goes through a hero's metal plates (DG-172): a scream or a thought does not stop
/// at iron.
pub fn goes_through_plates(ty: crate::enums::DamageType) -> bool {
    use crate::enums::DamageType::{Ethereal, Mind};
    matches!(ty, Mind | Ethereal)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_wind_up_reads_back_as_it_was_told() {
        for tell in Tell::ALL {
            let (left, of) = if tell == Tell::Plates { (2, 4) } else { (0, 0) };
            let told = Told { tell, left, of };
            assert_eq!(Told::read(&["winding:50".to_string(), told.token()]), Some(told));
        }
        assert_eq!(Told::read(&["winding:50", "tell:something_new"]), None);
    }
}
