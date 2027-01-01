//! Boss trials (FS-4, docs/proposals/boss-trials.md), shared by engine, client and autoplayers.
//! Numbers are `[boss_trials]` in `balance.toml`.

use crate::bosses::BRIAR_RETURNED;
use crate::enums::DamageType;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Opens {
    Every,
    AtInjured,
    /// While the boss is in this stage of its fight, from 1 ([`STAGES`]).
    Stage(u8),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Mode {
    /// Drawn as a wind-up, with a clock. The garden's Briar Lord has only his plain blows until
    /// it closes (DG-116).
    Channel,
    /// It fights on with everything it has.
    Acts,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Watch {
    /// A plate lifts for a hero who strikes out of a guard, and drops again. Enough must be up at once.
    Plates,
    /// The named hero is taken, and wakes to a blow from another. Alone, a guard breaks it.
    Wake,
    /// Damage counts while the named hero stands in a guard. Alone, each guard does.
    Brace,
    /// One body is bare. A blow aimed at it counts and moves it; one at a closed body burns.
    Bare,
    Marked,
    Body,
    Guards,
    /// Nobody strikes, and whoever takes a turn guards in one of them.
    RefrainStrikes,
    /// Any order but a guard, a draught or a Flee breaks it.
    Silence,
    /// Struck out of a guard once it starts to crack; an earlier blow asks for more.
    Timing,
    /// A light stands on one hero at a time, who guards to pass it on. A guard out of turn puts
    /// them all out.
    Signals,
    /// A blow aimed at a pod cuts it, and it grows back. All must be down at once.
    Pods,
    /// So many blows and no more, then left alone while it swallows. Whoever takes a turn then
    /// guards in one of them.
    Feed,
    /// No hero may give the same kind of order twice running: a blow, a guard, or neither.
    /// Whoever takes two turns guards in one of them.
    Echo,
    /// Its bodies crawl back to it one after another ([`ROAD_TOKEN`]). One that gets there heals
    /// it, and teaches it to shrug off whatever the body was struck with.
    Homeward,
    /// The same, all of them at once.
    Homecoming,
    /// As `Marked`, but part way through the finger moves to somebody else. Alone, it comes back.
    Wavers,
    /// One hand points at a hero, who guards. The other beckons one ([`CALLED_TOKEN`]), who strikes
    /// the boss. Alone, both are for the same hero: the guard and then the blow.
    Hands,
    /// It points at every hero in turn, and again at whoever wears a rose. A hero in a guard as the
    /// thorn lands throws it back, and the next comes sooner.
    Volley,
    /// A chain ties two heroes ([`TIED_TOKEN`]): what one takes, both take. A blow by one pulls at it
    /// while the other stands in a guard ([`TAUT_TOKEN`]), and both have to have pulled. Alone, it
    /// ties the hero to the boss, and each blow struck out of a guard pulls.
    Chained,
    /// Its wings close round one hero, whom nothing can reach. Their blows break the chain through its
    /// heart, and each blow from outside asks for one more. Then the wings fall open
    /// ([`HOLD_TOKEN`]) for blows struck out of a guard.
    Wings,
    /// Ghosts get up, each tied to a headstone ([`GHOST_TOKEN`]). Nothing hurts a ghost, and it goes
    /// when its stone does.
    Haunted,
    /// It is under the ground, where nothing reaches it, and comes up out of one of the graves still
    /// standing. The earth stirs over the right one first ([`BARE_TOKEN`], [`HOLD_TOKEN`]), and blows
    /// aimed there drive it back down. A broken grave is one it cannot use.
    Burrows,
    /// The boss changes places among its bodies, and only the real one's eyes are red
    /// ([`BARE_TOKEN`]). A blow aimed at it counts and moves it; one at any other is bitten back.
    Among,
    /// Nothing can be seen but the hero it is coming for. It bites into a guard and hangs there
    /// ([`HOLD_TOKEN`]), open to everybody. Each body still up is another bite.
    Prey,
    /// They kneel, and each one praying makes it stronger. A blow gets one up, and then it fights.
    Kneels,
    /// It drinks whoever is on their knees, one at a time ([`BARE_TOKEN`] on the next). One that has
    /// been struck is on its feet and safe. The loudest hero is asked for too, and guards to refuse.
    Collects,
    /// It draws two heroes together. As they meet, one stands in a guard and the other
    /// ([`CALLED_TOKEN`]) has just struck, whichever is which. Two guards bounce. Alone, the hero is
    /// drawn to it, and guards.
    Poles,
    /// A needle for each thing it took, at whoever it took it from, and some of its own. A guard
    /// catches one and gets that thing back.
    Spikes,
    /// Each body has hold of a hero ([`HELD_TOKEN`]) and drains them. A guard keeps that hero from
    /// being pulled under. Killing the body frees them, and raises the water.
    Holds,
    /// The water closes over everybody and the boss is at the bottom of it. A hero in a guard sinks
    /// ([`DEPTH_TOKEN`]), and floats back up out of one. Only a blow struck from the bottom reaches
    /// it. Every bar runs slow, and the clock is the breath they have.
    Sinks,
    /// Its plates lie on the floor, and it puts out an arm for one of them at a time
    /// ([`HOLD_TOKEN`]). A blow while the arm is out knocks the plate away; at any other time it has
    /// the plate there and then, and swipes at whoever struck.
    Reach,
    /// As `Plates`, for as many as it is wearing.
    Patched,
    /// As `Wake`, but the hero she has taken sings for her, and each of their turns is a voice she
    /// keeps.
    Duet,
    /// One breath. As it ends, every voice still singing is let go at once ([`BARE_TOKEN`] is on
    /// each). A blow at one hushes it for a while.
    Verse,
    /// The boss's fire is on a hero, and a guard sends it on to the next. While it is out he is open
    /// to everybody else; a blow from whoever holds it gives it back.
    Passed,
    /// Only the blows of the hero who burns as he does are safe. Any other feeds him. For a hero
    /// alone ([`HOLD_TOKEN`]) they count out of a guard.
    Both,
    /// The boss is under the floor, which swells beneath one hero and then another. It comes up where
    /// it stops ([`HOLD_TOKEN`]), and that hero must be standing in a guard.
    Under,
    /// Its fire climbs to its mouth ([`RING_TOKEN`]). A blow while it is at a broken ring
    /// ([`HOLD_TOKEN`]) lets some out, and any other drives it on. At the mouth everybody guards.
    Inhale,
    /// She is off. A current goes from one part of her to the next, and only a blow aimed at the one
    /// it is in ([`HOLD_TOKEN`], [`BARE_TOKEN`]) tells. Any other at a part shocks whoever struck.
    /// She starts on whatever is left.
    ColdStart,
    /// As `Signals`, lit twice over. A guard out of turn puts out only the half they are in.
    Express,
    /// Something of hers in the named hero. Each bite they do not guard against feeds it, and so does
    /// whatever anybody gives them. Fed enough, it opens over everybody.
    Seed,
    /// She is down, and everything lying there opens in turn ([`BARE_TOKEN`] on the next). Clear it all
    /// and she stays down. She gets up on whatever opened.
    Undying,
    /// A dish in front of each hero ([`SERVED_TOKEN`]), as good as it looks. A blow at it takes it, and
    /// a guard sends it back. What is taken goes on the bill ([`BILL_TOKEN`]).
    Dishes,
    /// He does one thing after another ([`SHOWS_TOKEN`]): strikes, guards or drinks. Once it counts
    /// ([`HOLD_TOKEN`]) any hero who does the same is his for it. Anything else is an answer.
    Mimic,
    /// A blow for everything each hero has had, one at a time and the next on [`MARK_TOKEN`]. A guard
    /// pays for it.
    Bill,
    /// Blows he has struck already, each on a clock of its own over the hero it is for
    /// ([`crate::statuses::LATE_TOKEN`]). A guard meets one and is spent on it.
    Overdue,
    /// While the hours are lit ([`HOLD_TOKEN`]) he sees what each hero does, and then does it all back
    /// in the same order: a blow for whoever struck one ([`OWES_TOKEN`]), which a guard meets.
    Replays,
}

impl Watch {
    pub const ALL: [Watch; 48] = [
        Watch::Plates,
        Watch::Wake,
        Watch::Brace,
        Watch::Bare,
        Watch::Marked,
        Watch::Body,
        Watch::Guards,
        Watch::RefrainStrikes,
        Watch::Silence,
        Watch::Timing,
        Watch::Signals,
        Watch::Pods,
        Watch::Feed,
        Watch::Echo,
        Watch::Homeward,
        Watch::Homecoming,
        Watch::Wavers,
        Watch::Hands,
        Watch::Volley,
        Watch::Chained,
        Watch::Wings,
        Watch::Haunted,
        Watch::Burrows,
        Watch::Among,
        Watch::Prey,
        Watch::Kneels,
        Watch::Collects,
        Watch::Poles,
        Watch::Spikes,
        Watch::Holds,
        Watch::Sinks,
        Watch::Reach,
        Watch::Patched,
        Watch::Duet,
        Watch::Verse,
        Watch::Passed,
        Watch::Both,
        Watch::Under,
        Watch::Inhale,
        Watch::ColdStart,
        Watch::Express,
        Watch::Seed,
        Watch::Undying,
        Watch::Dishes,
        Watch::Mimic,
        Watch::Bill,
        Watch::Overdue,
        Watch::Replays,
    ];

    /// Value of the boss's `trial:<watch>` status.
    pub fn token(self) -> &'static str {
        match self {
            Watch::Plates => "plates",
            Watch::Wake => "wake",
            Watch::Brace => "brace",
            Watch::Bare => "bare",
            Watch::Marked => "marked",
            Watch::Body => "body",
            Watch::Guards => "guards",
            Watch::RefrainStrikes => "no_strikes",
            Watch::Silence => "silence",
            Watch::Timing => "wait",
            Watch::Signals => "signals",
            Watch::Pods => "pods",
            Watch::Feed => "feed",
            Watch::Echo => "echo",
            Watch::Homeward => "homeward",
            Watch::Homecoming => "homecoming",
            Watch::Wavers => "wavers",
            Watch::Hands => "hands",
            Watch::Volley => "volley",
            Watch::Chained => "chained",
            Watch::Wings => "wings",
            Watch::Haunted => "haunted",
            Watch::Burrows => "burrows",
            Watch::Among => "among",
            Watch::Prey => "prey",
            Watch::Kneels => "kneels",
            Watch::Collects => "collects",
            Watch::Poles => "poles",
            Watch::Spikes => "spikes",
            Watch::Holds => "holds",
            Watch::Sinks => "sinks",
            Watch::Reach => "reach",
            Watch::Patched => "patched",
            Watch::Duet => "duet",
            Watch::Verse => "verse",
            Watch::Passed => "passed",
            Watch::Both => "both",
            Watch::Under => "under",
            Watch::Inhale => "inhale",
            Watch::ColdStart => "cold_start",
            Watch::Express => "express",
            Watch::Seed => "seed",
            Watch::Undying => "undying",
            Watch::Dishes => "dishes",
            Watch::Mimic => "mimic",
            Watch::Bill => "bill",
            Watch::Overdue => "overdue",
            Watch::Replays => "replays",
        }
    }

    pub fn from_token(token: &str) -> Option<Watch> {
        Watch::ALL.into_iter().find(|w| w.token() == token)
    }

    /// So a dreaded party must be freed.
    pub fn wants_strikes(self) -> bool {
        !matches!(
            self,
            Watch::Marked
                | Watch::Guards
                | Watch::RefrainStrikes
                | Watch::Silence
                | Watch::Signals
                | Watch::Wavers
                | Watch::Volley
                | Watch::Prey
                | Watch::Spikes
                | Watch::Under
                | Watch::Express
                | Watch::Seed
        )
    }

    /// Whether a wind-up answered this way would ask the opposite of what this asks.
    pub fn bars(self, tell: crate::abilities::Tell) -> bool {
        use crate::abilities::Tell;
        use Watch::*;
        let holds = matches!(self, Guards | RefrainStrikes | Silence | Timing | Signals | Feed | Echo | Wings | Burrows | Among | Sinks | Reach | Both | Inhale | ColdStart | Express | Dishes | Mimic | Bill | Overdue | Replays);
        let strikes = matches!(self, Plates | Brace | Timing | Feed | Hands | Chained | Wings | Burrows | Among | Prey | Poles | Holds | Sinks | Reach | Patched | Passed | Both | Inhale | ColdStart | Mimic);
        match tell {
            Tell::Plates | Tell::Eye => holds,
            // Nobody may guard twice running in an echo, and a swelling leaves them little else.
            Tell::Swell => strikes || self == Echo,
            Tell::Jaws => false,
        }
    }

    /// It has taken a hero over, and a friend's blow brings them back.
    pub fn takes_a_hero(self) -> bool {
        matches!(self, Watch::Wake | Watch::Duet)
    }

    /// Its bodies stand unhurt until it closes.
    pub fn bodies_are_proof(self) -> bool {
        matches!(self, Watch::Bare | Watch::Pods | Watch::Among | Watch::ColdStart | Watch::Undying | Watch::Dishes)
    }

    pub fn goes_home(self) -> bool {
        matches!(self, Watch::Homeward | Watch::Homecoming)
    }

    /// Leaving it be is as good a choice as any, so nothing is held against the party.
    pub fn forgives(self) -> bool {
        self == Watch::Kneels
    }

    /// Settled when the window ends.
    pub fn runs_to_the_end(self) -> bool {
        matches!(self, Watch::RefrainStrikes | Watch::Silence | Watch::Echo | Watch::Verse)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Missed {
    /// The named hero takes `marked_hit`, or `marked_hit_guarded` standing in a guard.
    HitsTheMarked,
    /// Every hero takes `wide_hit`, or in a `Breath` `wide_hit_guarded` standing in a guard.
    HitsAll,
    /// The boss heals `missed_heal`.
    HealsTheBoss,
    /// The named hero takes `grip_bite` each boss turn, then `wide_hit`.
    GripsTheMarked,
    /// As `GripsTheMarked`, but `crush_hit` at the end.
    CrushesTheMarked,
    /// Every hero takes `offence_hit` for each offence, up to `offence_cap`.
    AllPayPerOffence,
    /// Each offender takes `offence_hit` for each of its own, up to `offence_cap`.
    OffendersPay,
    /// Underfed it hits every hero for `wide_hit`; overfed it heals `missed_heal`.
    HungersOrGorges,
    /// Each hand that was not answered: its hero takes `marked_hit`, and wears a rose from then on.
    EachHandPays,
    /// Both heroes on the chain take `chain_hit`.
    BothEndsPay,
    /// Nothing more: it was paid for on the way.
    PaidOnTheWay,
    /// She heals `start_heal` for each part still on her.
    StartsOnWhatIsLeft,
    /// Every hero takes `drown_hit`.
    Drowns,
    /// Each hero who left a dish standing takes `dish_hit`. Nothing for what was taken.
    GoesCold,
}

/// What a trial about bodies summons. A boss that keeps them ([`builds`]) makes up the number.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Bodies {
    pub name: &'static str,
    pub count: usize,
    /// A body that never acts has no speed; one that does is a pack minion shielding the boss.
    pub acts: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Trial {
    pub boss: &'static str,
    pub opens: Opens,
    pub mode: Mode,
    pub watch: Watch,
    /// The boss takes `shell_damage_mult` of every blow while open.
    pub shell: bool,
    pub missed: Missed,
    pub bodies: Option<Bodies>,
    /// Its window is `quick_mult` of the usual.
    pub quick: bool,
    /// `{hero}` is the named hero. No line says what to do: finding out is the game. The client
    /// performs these (`boss_words.rs`).
    pub tell: &'static str,
    pub answered_text: &'static str,
    pub missed_text: &'static str,
}

impl Trial {
    /// That hero wears `trial_mark`.
    pub fn names_a_hero(&self) -> bool {
        matches!(self.watch, Watch::Marked | Watch::Wake | Watch::Duet | Watch::Wavers | Watch::Hands | Watch::Wings | Watch::Prey | Watch::Passed | Watch::Both | Watch::Under | Watch::Seed)
            || matches!(self.missed, Missed::HitsTheMarked | Missed::GripsTheMarked | Missed::CrushesTheMarked)
    }

    /// The hero a `Wake` takes only sways, for a boss that sings. Any other puts them to work on
    /// their friends.
    pub fn turns_the_taken(&self) -> bool {
        self.watch == Watch::Wake && self.mode == Mode::Acts && builds(self.boss) != Some(Built::Voices)
    }
}

pub fn fill(text: &str, hero: &str) -> String {
    text.replace("{hero}", hero)
}

/// One stage of a fight that has several (DG-197). The numbers are `[boss_stages]`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Stage {
    pub boss: &'static str,
    /// What it looks like now, or `None` for how it looks at first.
    pub look: Option<&'static str>,
    /// Said as the stage begins. Nothing for the first.
    pub line: &'static str,
    pub weak: &'static [DamageType],
    pub tough: &'static [DamageType],
    /// What it only does in this stage. The rest of its book is open in all of them.
    pub only_now: &'static [&'static str],
}

/// In order. A boss that is not here has one stage, and nothing below happens to it.
pub const STAGES: &[Stage] = &[
    Stage { boss: BRIAR_RETURNED, look: None, line: "", weak: &[], tough: &[], only_now: &["a_gloved_hand", "still_in_bloom"] },
    Stage {
        boss: BRIAR_RETURNED,
        look: Some("iron"),
        line: "Did you think that was skin?",
        weak: &[DamageType::Blunt, DamageType::Lightning],
        tough: &[DamageType::Slash, DamageType::Pierce],
        only_now: &["iron_hand", "iron_roses", "rung_like_a_bell"],
    },
    Stage {
        boss: BRIAR_RETURNED,
        look: Some("bone"),
        line: "There was never anybody in here",
        weak: &[DamageType::Blunt],
        tough: &[DamageType::Pierce],
        only_now: &["finger_bones", "hollow_embrace", "the_laughing_teeth"],
    },
    Stage { boss: "gloamhound", look: None, line: "", weak: &[], tough: &[], only_now: &[] },
    Stage { boss: "gloamhound", look: Some("smoke"), line: "Three pairs of eyes", weak: &[], tough: &[], only_now: &[] },
    Stage { boss: "gloamhound", look: Some("ember"), line: "The last light goes out", weak: &[], tough: &[], only_now: &[] },
    Stage { boss: "rustfang", look: None, line: "", weak: &[], tough: &[], only_now: &[] },
    Stage { boss: "rustfang", look: Some("bare"), line: "Its plates are all over the floor", weak: &[], tough: &[], only_now: &[] },
    Stage { boss: "rustfang", look: Some("welded"), line: "It burns hot enough to weld", weak: &[], tough: &[], only_now: &[] },
    Stage { boss: "choirmother", look: None, line: "", weak: &[], tough: &[], only_now: &[] },
    Stage { boss: "choirmother", look: Some("gilt"), line: "The statues open their mouths", weak: &[], tough: &[], only_now: &[] },
    Stage { boss: "choirmother", look: Some("white"), line: "There is nothing left of her but song", weak: &[], tough: &[], only_now: &[] },
    Stage { boss: "pyrewarden", look: None, line: "", weak: &[], tough: &[], only_now: &[] },
    Stage { boss: "pyrewarden", look: Some("unlit"), line: "He lets his fire off the leash", weak: &[], tough: &[], only_now: &[] },
    Stage { boss: "pyrewarden", look: Some("cloaked"), line: "He puts on all the fire there is", weak: &[], tough: &[], only_now: &[] },
    Stage { boss: "ashenleviathan", look: None, line: "", weak: &[], tough: &[], only_now: &[] },
    Stage { boss: "ashenleviathan", look: Some("risen"), line: "The floor under it has gone soft", weak: &[], tough: &[], only_now: &[] },
    Stage { boss: "ashenleviathan", look: Some("drawing"), line: "Every ring of it is alight", weak: &[], tough: &[], only_now: &[] },
    Stage { boss: "termina", look: None, line: "", weak: &[], tough: &[], only_now: &[] },
    Stage { boss: "termina", look: Some("stoked"), line: "She opens like the door of a furnace", weak: &[], tough: &[], only_now: &[] },
    Stage { boss: "termina", look: Some("cold"), line: "All stop", weak: &[], tough: &[], only_now: &[] },
    Stage { boss: "nestiph", look: None, line: "", weak: &[], tough: &[], only_now: &[] },
    Stage { boss: "nestiph", look: Some("budding"), line: "Something under the floor turns over", weak: &[], tough: &[], only_now: &[] },
    Stage { boss: "nestiph", look: Some("swarming"), line: "It is all still moving", weak: &[], tough: &[], only_now: &[] },
    Stage { boss: "nestiph", look: Some("blooming"), line: "All of her opens at once", weak: &[], tough: &[], only_now: &[] },
    Stage { boss: "slake", look: None, line: "", weak: &[], tough: &[], only_now: &[] },
    Stage { boss: "slake", look: Some("candlelit"), line: "The kitchen doors swing open", weak: &[], tough: &[], only_now: &[] },
    Stage { boss: "slake", look: Some("flushed"), line: "He has been counting", weak: &[], tough: &[], only_now: &[] },
    Stage { boss: "slake", look: Some("porcelain"), line: "That was never his face", weak: &[], tough: &[], only_now: &[] },
    Stage { boss: "slake", look: Some("starving"), line: "All of it, and he is still hungry", weak: &[], tough: &[], only_now: &[] },
    Stage { boss: "ometus", look: None, line: "", weak: &[], tough: &[], only_now: &[] },
    Stage { boss: "ometus", look: Some("signalled"), line: "You have been here before", weak: &[], tough: &[], only_now: &[] },
    Stage { boss: "ometus", look: Some("overgrown"), line: "Her garden was always here", weak: &[], tough: &[], only_now: &[] },
    Stage { boss: "ometus", look: Some("feasting"), line: "Sit. You sat here yesterday", weak: &[], tough: &[], only_now: &[] },
    Stage { boss: "ometus", look: Some("sanded"), line: "It is later than it was", weak: &[], tough: &[], only_now: &[] },
    Stage { boss: "ometus", look: Some("noon"), line: "Every clock here says the same", weak: &[], tough: &[], only_now: &[] },
    Stage { boss: "ometus", look: Some("undone"), line: "No. That never happened", weak: &[], tough: &[], only_now: &[] },
    Stage { boss: "weepingcolossus", look: None, line: "", weak: &[], tough: &[], only_now: &[] },
    Stage { boss: "weepingcolossus", look: Some(RAIN_LOOK), line: "I'm so lonely", weak: &[], tough: &[], only_now: &[] },
    Stage { boss: "weepingcolossus", look: Some("bright"), line: "Free me from my shame", weak: &[], tough: &[], only_now: &[] },
    Stage { boss: "sepulcher", look: None, line: "", weak: &[], tough: &[], only_now: &[] },
    Stage { boss: "sepulcher", look: Some("wisp"), line: "You have met before", weak: &[], tough: &[], only_now: &[] },
    Stage { boss: "sepulcher", look: Some("clay"), line: "The graves are all empty", weak: &[], tough: &[], only_now: &[] },
    Stage { boss: "hollowbishop", look: None, line: "", weak: &[], tough: &[], only_now: &[] },
    Stage { boss: "hollowbishop", look: Some("vigil"), line: "Let us have a congregation", weak: &[], tough: &[], only_now: &[] },
    Stage { boss: "hollowbishop", look: Some("bowl"), line: "All that prayer has made him thirsty", weak: &[], tough: &[], only_now: &[] },
    Stage { boss: "ironmaw", look: None, line: "", weak: &[], tough: &[], only_now: &[] },
    Stage { boss: "ironmaw", look: Some("poles"), line: "Something inside it starts to hum", weak: &[], tough: &[], only_now: &[] },
    Stage { boss: "ironmaw", look: Some("mane"), line: "Its needles are red hot", weak: &[], tough: &[], only_now: &[] },
    Stage { boss: "miredrowned", look: None, line: "", weak: &[], tough: &[], only_now: &[] },
    Stage { boss: "miredrowned", look: Some("teeming"), line: "They were here first", weak: &[], tough: &[], only_now: &[] },
    Stage { boss: "miredrowned", look: Some("under"), line: "There is no floor", weak: &[], tough: &[], only_now: &[] },
];

pub fn stages_of(boss: &str) -> impl Iterator<Item = &'static Stage> + '_ {
    STAGES.iter().filter(move |s| s.boss == boss)
}

/// Bosses whose power is the health they have lost, and cannot be knocked out of them.
pub fn stronger_as_it_dies(boss: &str) -> bool {
    boss == BRIAR_RETURNED
}

/// Bosses made stronger by each hero they see badly hurt, until that hero is mended or their move
/// is answered.
pub fn grieves(boss: &str) -> bool {
    boss == "weepingcolossus"
}

/// Bosses whose headstones stand until they are broken or its move is answered, each making it
/// stronger.
pub fn buries(boss: &str) -> bool {
    boss == "sepulcher"
}

/// Bosses made stronger by whoever is kneeling to them.
pub fn preaches(boss: &str) -> bool {
    boss == "hollowbishop"
}

/// `trial_prayer:<n>`: how many are praying to it.
pub const PRAYER_TOKEN: &str = "trial_prayer:";
/// `trial_bowl:<n>`: how many it has drunk since it last cast anything.
pub const BOWL_TOKEN: &str = "trial_bowl:";
/// On each of them that is on its knees.
pub const KNEELS_TOKEN: &str = "trial_kneels";
/// The status effect as one is drunk.
pub const DRUNK_STATUS: &str = "trial_drunk";

/// Whether it pulls the metal off the party and wears it in its mane, each piece a step of power to
/// what it casts.
pub fn pulls_metal(boss: &str) -> bool {
    boss == "ironmaw"
}

/// Whether the water rises round it, each step of it a step of power to what it casts.
pub fn floods(boss: &str) -> bool {
    boss == "miredrowned"
}

/// `trial_water:<n>`: how deep it is.
pub const WATER_TOKEN: &str = "trial_water:";
/// On a hero one of the Drowned has hold of, and `trial_holds:<hero>` on that one.
pub const HELD_TOKEN: &str = "trial_held";
pub const HOLDS_TOKEN: &str = "trial_holds:";
/// The status effect as a hero is pulled under.
pub const UNDERWATER_STATUS: &str = "trial_underwater";
/// `trial_depth:<n>/<of>` on each hero in a `Sinks`: how far they have sunk, and where the bottom is.
pub const DEPTH_TOKEN: &str = "trial_depth:";

pub fn depth_on<S: AsRef<str>>(statuses: &[S]) -> Option<(u32, u32)> {
    let (n, of) = statuses.iter().find_map(|s| s.as_ref().strip_prefix(DEPTH_TOKEN)?.split_once('/'))?;
    Some((n.parse().ok()?, of.parse().ok()?))
}

/// `trial_blades:<n>` and `trial_mail:<n>`: the weapons and the plates in its mane.
pub const BLADES_TOKEN: &str = "trial_blades:";
pub const MAIL_TOKEN: &str = "trial_mail:";
/// On a hero whose weapon is up there.
pub const DISARMED_TOKEN: &str = "trial_disarmed";
/// The status effects as something of a hero's goes, and as it comes back.
pub const PULLED_OFF_STATUS: &str = "trial_pulled_off";
pub const GIVEN_BACK_STATUS: &str = "trial_given_back";
/// The status effect as two guards bounce off one another.
pub const BOUNCED_STATUS: &str = "trial_bounced";

/// `trial_dead:<n>`: how many headstones are standing.
pub const DEAD_TOKEN: &str = "trial_dead:";
/// `trial_ghost:<stone>` on a ghost: the headstone it goes with.
pub const GHOST_TOKEN: &str = "trial_ghost:";
/// On a boss that is under the ground.
pub const UNDER_TOKEN: &str = "trial_under";
/// The status effect as it is driven back down, and as it comes up.
pub const DRIVEN_STATUS: &str = "trial_driven";
pub const ROSE_UP_STATUS: &str = "trial_rose_up";
/// What a boss adds to itself as its fight goes on, each a step of power to what it casts.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Built {
    /// Bodies it calls on its own turns, which stand by it until they are put down or its move is
    /// answered.
    Shades,
    /// What it wears. It has all of them until its first stage ends, and then those it picks up.
    Plates,
    /// Her choir, but for those that have been hushed, and what a hero has sung for her.
    Voices,
    /// Thrown off by every mistake.
    Cinders,
    /// Its rings, lit from the tail up.
    Heat,
    /// What is bolted to her ([`PARTS`]), each giving her something until it is broken off.
    Parts,
    /// What has died by her and sprouted ([`GROWTH`]), a fallen hero among them.
    Growth,
    /// Everything he has talked the party into, and what Velvetmaw brings him.
    Appetite,
    /// The others' shades, each that has beaten the party.
    Past,
}

pub fn builds(boss: &str) -> Option<Built> {
    match boss {
        "gloamhound" => Some(Built::Shades),
        "rustfang" => Some(Built::Plates),
        "choirmother" => Some(Built::Voices),
        "pyrewarden" => Some(Built::Cinders),
        "ashenleviathan" => Some(Built::Heat),
        "termina" => Some(Built::Parts),
        "nestiph" => Some(Built::Growth),
        "slake" => Some(Built::Appetite),
        "ometus" => Some(Built::Past),
        _ => None,
    }
}

/// The kind of body a boss has by it: what a move of its calls, or what it builds up.
pub fn bodies_of(boss: &str) -> Option<Bodies> {
    match builds(boss) {
        Some(Built::Voices) => Some(Bodies { name: "Chorister", count: 3, acts: false }),
        Some(Built::Cinders) => Some(Bodies { name: "Cinder", count: 1, acts: false }),
        _ => trials_of(boss).find_map(|t| t.bodies),
    }
}

/// He gets up once, after the last stage but one, and only falls in the last.
pub fn gets_up_again(boss: &str) -> bool {
    boss == crate::bosses::LAST
}

/// Whose move it was before it was his.
pub fn shade_of(watch: Watch) -> Option<&'static str> {
    match watch {
        Watch::Signals => Some("termina"),
        Watch::Pods => Some("nestiph"),
        Watch::Feed => Some("slake"),
        _ => None,
    }
}

/// `trial_shade:<boss>` on him, for each that stays.
pub const SHADE_TOKEN: &str = "trial_shade:";
/// `trial_owes:<n>` on a hero: how many blows are coming back to them.
pub const OWES_TOKEN: &str = "trial_owes:";
/// The status effect as he gets up.
pub const NOT_FALLEN_STATUS: &str = "trial_not_fallen";

pub fn shades_on<S: AsRef<str>>(statuses: &[S]) -> impl Iterator<Item = &str> {
    statuses.iter().filter_map(|s| s.as_ref().strip_prefix(SHADE_TOKEN))
}

pub fn owes_on<S: AsRef<str>>(statuses: &[S]) -> usize {
    number_on(statuses, OWES_TOKEN)
}

pub const VELVETMAW: &str = "Velvetmaw";
/// All of a hero's health.
pub const ROAST: &str = "Roast";
/// Another turn at once, and all of a Hunter's Adrenaline.
pub const GOBLET: &str = "Goblet";
/// The next blow at him, doubled.
pub const SWEET: &str = "Sweet";
pub const DISHES: [&str; 3] = [ROAST, GOBLET, SWEET];
/// `trial_bill:<n>` on a hero: how much they have had.
pub const BILL_TOKEN: &str = "trial_bill:";
/// On a hero with a dish in front of them, and `trial_for:<hero>` on the dish.
pub const SERVED_TOKEN: &str = "trial_served";
pub const FOR_TOKEN: &str = "trial_for:";
/// On a hero whose next blow is doubled.
pub const SWEET_TOKEN: &str = "trial_sweet";
/// `trial_shows:<what>` on the boss.
pub const SHOWS_TOKEN: &str = "trial_shows:";
pub const KNIFE: &str = "knife";
pub const PLATE: &str = "plate";
pub const CUP: &str = "cup";
/// The status effects as a dish is taken, as one is sent back, as a hero does what he does, and as
/// Velvetmaw brings him something.
pub const TOOK_STATUS: &str = "trial_took";
pub const REFUSED_STATUS: &str = "trial_refused";
pub const COPIED_STATUS: &str = "trial_copied";
pub const SERVED_STATUS: &str = "trial_waited_on";

pub fn bill_on<S: AsRef<str>>(statuses: &[S]) -> usize {
    number_on(statuses, BILL_TOKEN)
}

pub fn shown_on<S: AsRef<str>>(statuses: &[S]) -> Option<&str> {
    statuses.iter().find_map(|s| s.as_ref().strip_prefix(SHOWS_TOKEN))
}

pub const GROWTH: &str = "Growth";
pub const GRUB: &str = "Grub";
pub const VATMOTHER: &str = "Vatmother";
/// The body to go for where there are others.
pub fn leads(name: Option<&str>) -> bool {
    matches!(name, Some(COGWRIGHT | VATMOTHER | VELVETMAW))
}
/// `trial_seed:<percent>` on the hero who has it: how near it is to opening.
pub const SEED_TOKEN: &str = "trial_seed:";
/// A heal the seed drank.
pub const DRANK_STATUS: &str = "trial_drank";
/// Something that had died got up again.
pub const ROSE_STATUS: &str = "trial_rose";

pub const COGWRIGHT: &str = "Cogwright";
pub const LAMP: &str = "Lamp";
pub const PISTON: &str = "Piston";
pub const BOILER: &str = "Boiler";
/// In the order they go on.
pub const PARTS: [&str; 3] = [LAMP, PISTON, BOILER];
/// `trial_heat:<n>` on a Boiler, 1 to 3: how near it is to bursting.
pub const HEAT_TOKEN: &str = "trial_heat:";
/// The status effect as it does.
pub const BURST_STATUS: &str = "trial_burst";
/// The status effect on whatever the Cogwright has just seen to.
pub const MENDED_STATUS: &str = "trial_mended";

/// `trial_built:<n>`: how much of it the boss has now.
pub const BUILT_TOKEN: &str = "trial_built:";

/// `trial_grief:<n>`: how many heroes it is weeping for.
pub const GRIEF_TOKEN: &str = "trial_grief:";
/// On each of them.
pub const WEPT_TOKEN: &str = "trial_wept";
/// The look of a boss standing in rain that mends it.
pub const RAIN_LOOK: &str = "rain";
/// `trial_rain:<n>`: how hard it falls, from 1. Not worn while it has stopped.
pub const RAIN_TOKEN: &str = "trial_rain:";
/// A hero's blow of one of these stops it for a while.
pub const DRIES: &[DamageType] = &[DamageType::Fire, DamageType::Celestial];
/// On both ends of the chain.
pub const TIED_TOKEN: &str = "trial_tied";
/// On an end of it while the other is braced.
pub const TAUT_TOKEN: &str = "trial_taut";
/// On an end that has pulled.
pub const PULLED_TOKEN: &str = "trial_pulled";
/// The status effect, and the line, as the wings fall open.
pub const PARTED_STATUS: &str = "trial_parted";
pub const PARTED_LINE: &str = "Its wings fall open";

/// The status effect as it bites into a guard and hangs there.
pub const CAUGHT_STATUS: &str = "trial_caught";
/// Said as it gets a plate in a `Reach`.
pub const PICKED_UP_STATUS: &str = "trial_picked_up";
/// Said as it comes up through the floor in an `Under`.
pub const CAME_UP_STATUS: &str = "trial_came_up";

/// `trial_ring:<n>` on a boss drawing breath: the ring its fire has climbed to, of [`MOUTH`].
pub const RING_TOKEN: &str = "trial_ring:";
/// `trial_cracks:<n>`: how many of [`CRACKED_RINGS`] have been broken.
pub const CRACKS_TOKEN: &str = "trial_cracks:";
pub const MOUTH: usize = 10;
/// The rings that break, in the order they do, counted from the tail.
pub const CRACKED_RINGS: [usize; 4] = [6, 4, 8, 2];

fn number_on<S: AsRef<str>>(statuses: &[S], token: &str) -> usize {
    statuses.iter().find_map(|s| s.as_ref().strip_prefix(token)?.parse().ok()).unwrap_or(0)
}

pub fn ring_on<S: AsRef<str>>(statuses: &[S]) -> usize {
    number_on(statuses, RING_TOKEN)
}

pub fn cracks_on<S: AsRef<str>>(statuses: &[S]) -> usize {
    number_on(statuses, CRACKS_TOKEN)
}
/// Said of a hero his fire has burned in a `Passed`.
pub const BURNED_STATUS: &str = "trial_burned";

/// `trial_look:<look>` on a boss past its first stage.
pub const LOOK_TOKEN: &str = "trial_look:";
/// `trial_stage:<n>`, from 1.
pub const STAGE_TOKEN: &str = "trial_stage:";
/// On a boss changing from one stage to the next.
pub const TURNING_TOKEN: &str = "trial_turning";
/// On a boss whose next look has begun to come through.
pub const SHOWING_TOKEN: &str = "trial_showing";
/// The status effect as it starts to.
pub const TURNED_STATUS: &str = "stage_turned";
/// The status effect as the finger moves.
pub const MOVED_STATUS: &str = "trial_moved";
/// Said as the finger moves to another hero, and as it comes back to one who is alone.
pub const MOVED_LINE: &str = "Or you, {hero}?";
pub const BACK_LINE: &str = "No... you, {hero}";
/// On the hero a `Hands` boss beckons.
pub const CALLED_TOKEN: &str = "trial_called";
/// On a hero a `Volley` is finished with.
pub const PASSED_TOKEN: &str = "trial_passed";
/// On a hero an iron rose has grown at the feet of.
pub const ROSE_TOKEN: &str = "trial_rose";

pub fn built_on<S: AsRef<str>>(statuses: &[S]) -> usize {
    statuses.iter().find_map(|s| s.as_ref().strip_prefix(BUILT_TOKEN)?.parse().ok()).unwrap_or(0)
}

pub fn look_on<S: AsRef<str>>(statuses: &[S]) -> Option<&str> {
    statuses.iter().find_map(|s| s.as_ref().strip_prefix(LOOK_TOKEN))
}

pub const TRIALS: &[Trial] = &[
    Trial {
        boss: BRIAR_RETURNED,
        opens: Opens::Stage(1),
        mode: Mode::Acts,
        watch: Watch::Marked,
        shell: true,
        missed: Missed::HitsTheMarked,
        bodies: None,
        quick: false,
        tell: "The briarlord points at {hero}",
        answered_text: "The thorns break on a raised guard",
        missed_text: "The thorns go deep",
    },
    Trial {
        boss: BRIAR_RETURNED,
        opens: Opens::Stage(1),
        mode: Mode::Acts,
        watch: Watch::Wavers,
        shell: true,
        missed: Missed::HitsTheMarked,
        bodies: None,
        quick: false,
        tell: "The briarlord points at {hero}, smiling",
        answered_text: "The thorns break where he never looked",
        missed_text: "The thorns find somebody else",
    },
    Trial {
        boss: BRIAR_RETURNED,
        opens: Opens::Stage(2),
        mode: Mode::Acts,
        watch: Watch::Hands,
        shell: true,
        missed: Missed::EachHandPays,
        bodies: None,
        quick: false,
        tell: "An iron hand points, and another beckons",
        answered_text: "Both hands close on nothing",
        missed_text: "Iron closes, and something takes root",
    },
    Trial {
        boss: BRIAR_RETURNED,
        opens: Opens::Stage(3),
        mode: Mode::Acts,
        watch: Watch::Volley,
        shell: false,
        missed: Missed::PaidOnTheWay,
        bodies: None,
        quick: false,
        tell: "He points at all of you",
        answered_text: "His own thorns stand in him",
        missed_text: "The bones laugh",
    },
    Trial {
        boss: "briarlord",
        opens: Opens::Every,
        mode: Mode::Channel,
        watch: Watch::Marked,
        shell: true,
        missed: Missed::HitsTheMarked,
        bodies: None,
        quick: false,
        tell: "The briarlord points at {hero}",
        answered_text: "The thorns break on a raised guard",
        missed_text: "The thorns go deep",
    },
    Trial {
        boss: "gloamhound",
        opens: Opens::Stage(1),
        mode: Mode::Acts,
        watch: Watch::Body,
        shell: true,
        missed: Missed::HitsAll,
        bodies: Some(Bodies { name: "Shade", count: 2, acts: true }),
        quick: false,
        tell: "Something answers its howl",
        answered_text: "It howls, and nothing answers",
        missed_text: "The dark closes round it",
    },
    Trial {
        boss: "gloamhound",
        opens: Opens::Stage(2),
        mode: Mode::Acts,
        watch: Watch::Among,
        shell: true,
        missed: Missed::HitsAll,
        bodies: Some(Bodies { name: "Shade", count: 3, acts: true }),
        quick: false,
        tell: "It goes in among its own shadows",
        answered_text: "The red eyes open, and lose the dark",
        missed_text: "Every eye goes out together",
    },
    Trial {
        boss: "gloamhound",
        opens: Opens::Stage(3),
        mode: Mode::Acts,
        watch: Watch::Prey,
        shell: true,
        missed: Missed::PaidOnTheWay,
        bodies: None,
        quick: false,
        tell: "It can still see {hero}",
        answered_text: "It lets go, and the light comes back",
        missed_text: "It eats, and the dark is fuller",
    },
    Trial {
        boss: "rustfang",
        opens: Opens::Stage(1),
        mode: Mode::Acts,
        watch: Watch::Plates,
        shell: true,
        missed: Missed::HitsAll,
        bodies: None,
        quick: false,
        tell: "Its plates slam shut",
        answered_text: "Its plates hang open",
        missed_text: "The plates burst outward",
    },
    Trial {
        boss: "rustfang",
        opens: Opens::Stage(2),
        mode: Mode::Acts,
        watch: Watch::Reach,
        shell: false,
        missed: Missed::PaidOnTheWay,
        bodies: None,
        quick: false,
        tell: "It feels about for what it dropped",
        answered_text: "It closes its hand on nothing",
        missed_text: "It hammers them back on",
    },
    Trial {
        boss: "rustfang",
        opens: Opens::Stage(3),
        mode: Mode::Acts,
        watch: Watch::Patched,
        shell: true,
        missed: Missed::HitsAll,
        bodies: None,
        quick: false,
        tell: "It shuts behind what it has left",
        answered_text: "What is left of it falls off",
        missed_text: "Every plate it has bursts outward",
    },
    Trial {
        boss: "choirmother",
        opens: Opens::Stage(1),
        mode: Mode::Acts,
        watch: Watch::Wake,
        shell: true,
        missed: Missed::HealsTheBoss,
        bodies: None,
        quick: false,
        tell: "She begins to sing",
        answered_text: "Her voice breaks",
        missed_text: "Her own song mends her",
    },
    Trial {
        boss: "choirmother",
        opens: Opens::Stage(2),
        mode: Mode::Acts,
        watch: Watch::Duet,
        shell: true,
        missed: Missed::HealsTheBoss,
        bodies: None,
        quick: false,
        tell: "Something sings through {hero}",
        answered_text: "The words go out of {hero}",
        missed_text: "They sing it to the end together",
    },
    Trial {
        boss: "choirmother",
        opens: Opens::Stage(3),
        mode: Mode::Acts,
        watch: Watch::Verse,
        shell: false,
        missed: Missed::HitsAll,
        bodies: None,
        quick: false,
        tell: "The whole choir breathes in with her",
        answered_text: "There is nobody left to sing it",
        missed_text: "Every voice lets go at once",
    },
    Trial {
        boss: "pyrewarden",
        opens: Opens::Stage(1),
        mode: Mode::Acts,
        watch: Watch::RefrainStrikes,
        shell: true,
        missed: Missed::AllPayPerOffence,
        bodies: None,
        quick: false,
        tell: "He cloaks himself in fire!",
        answered_text: "Unfed, the fire burns out",
        missed_text: "The fire you fed bursts out",
    },
    Trial {
        boss: "pyrewarden",
        opens: Opens::Stage(2),
        mode: Mode::Acts,
        watch: Watch::Passed,
        shell: false,
        missed: Missed::PaidOnTheWay,
        bodies: None,
        quick: false,
        tell: "The fire wants somebody new",
        answered_text: "The fire finds nobody, and goes out",
        missed_text: "The fire comes home, and is fed",
    },
    Trial {
        boss: "pyrewarden",
        opens: Opens::Stage(3),
        mode: Mode::Acts,
        watch: Watch::Both,
        shell: true,
        missed: Missed::HitsAll,
        bodies: None,
        quick: false,
        tell: "Fire knows fire",
        answered_text: "He burns down to the grate",
        missed_text: "He takes all of it back",
    },
    Trial {
        boss: "sepulcher",
        opens: Opens::Stage(1),
        mode: Mode::Acts,
        watch: Watch::Body,
        shell: true,
        missed: Missed::GripsTheMarked,
        bodies: Some(Bodies { name: "Headstone", count: 1, acts: false }),
        quick: false,
        tell: "A grave opens",
        answered_text: "The stone falls, and the grave with it",
        missed_text: "What the stone held down climbs out",
    },
    Trial {
        boss: "sepulcher",
        opens: Opens::Stage(2),
        mode: Mode::Acts,
        watch: Watch::Haunted,
        shell: true,
        missed: Missed::PaidOnTheWay,
        bodies: Some(Bodies { name: "Headstone", count: 2, acts: false }),
        quick: false,
        tell: "What you buried here sits up",
        answered_text: "They lie down again, and stay down",
        missed_text: "They remember what you did",
    },
    Trial {
        boss: "sepulcher",
        opens: Opens::Stage(3),
        mode: Mode::Acts,
        watch: Watch::Burrows,
        shell: true,
        missed: Missed::PaidOnTheWay,
        bodies: Some(Bodies { name: "Headstone", count: 1, acts: false }),
        quick: false,
        tell: "It goes to ground",
        answered_text: "There is no grave left that will have it",
        missed_text: "It was under you the whole time",
    },
    Trial {
        boss: "hollowbishop",
        opens: Opens::Stage(1),
        mode: Mode::Acts,
        watch: Watch::Silence,
        shell: false,
        missed: Missed::OffendersPay,
        bodies: None,
        quick: false,
        tell: "Sermon of silence!",
        answered_text: "The silence passes, unbroken",
        missed_text: "The silence broke, and he heard",
    },
    Trial {
        boss: "hollowbishop",
        opens: Opens::Stage(2),
        mode: Mode::Acts,
        watch: Watch::Kneels,
        shell: false,
        missed: Missed::PaidOnTheWay,
        bodies: Some(Bodies { name: "Penitent", count: 3, acts: false }),
        quick: false,
        tell: "He says kneel, and they kneel",
        answered_text: "Nobody is praying any more",
        missed_text: "And all of them say amen",
    },
    Trial {
        boss: "hollowbishop",
        opens: Opens::Stage(3),
        mode: Mode::Acts,
        watch: Watch::Collects,
        shell: true,
        missed: Missed::PaidOnTheWay,
        bodies: Some(Bodies { name: "Penitent", count: 3, acts: false }),
        quick: false,
        tell: "He has come to collect",
        answered_text: "The bowl comes back empty",
        missed_text: "He drinks, and wipes his mouth",
    },
    Trial {
        boss: "ironmaw",
        opens: Opens::Stage(1),
        mode: Mode::Acts,
        watch: Watch::Brace,
        shell: true,
        missed: Missed::CrushesTheMarked,
        bodies: None,
        quick: false,
        tell: "The jaws close",
        answered_text: "The jaws are forced wide",
        missed_text: "The jaws meet",
    },
    Trial {
        boss: "ironmaw",
        opens: Opens::Stage(2),
        mode: Mode::Acts,
        watch: Watch::Poles,
        shell: false,
        missed: Missed::PaidOnTheWay,
        bodies: None,
        quick: false,
        tell: "The needles all swing round",
        answered_text: "The needles have lost their north",
        missed_text: "North and south have met",
    },
    Trial {
        boss: "ironmaw",
        opens: Opens::Stage(3),
        mode: Mode::Acts,
        watch: Watch::Spikes,
        shell: false,
        missed: Missed::PaidOnTheWay,
        bodies: None,
        quick: false,
        tell: "The whole mane stands up",
        answered_text: "All of it comes clattering down",
        missed_text: "It is growing more of them",
    },
    Trial {
        boss: "weepingcolossus",
        opens: Opens::Stage(1),
        mode: Mode::Acts,
        watch: Watch::Timing,
        shell: true,
        missed: Missed::HitsAll,
        bodies: None,
        quick: false,
        tell: "It folds in on itself",
        answered_text: "It cracks open, hollow and bright",
        missed_text: "It shuts tighter still",
    },
    Trial {
        boss: "weepingcolossus",
        opens: Opens::Stage(2),
        mode: Mode::Acts,
        watch: Watch::Chained,
        shell: true,
        missed: Missed::BothEndsPay,
        bodies: None,
        quick: false,
        tell: "Its chain goes looking for company",
        answered_text: "The chain comes apart, link by link",
        missed_text: "It is alone no longer",
    },
    Trial {
        boss: "weepingcolossus",
        opens: Opens::Stage(3),
        mode: Mode::Acts,
        watch: Watch::Wings,
        shell: true,
        missed: Missed::HealsTheBoss,
        bodies: None,
        quick: false,
        tell: "It folds its wings around {hero}",
        answered_text: "The light gets out",
        missed_text: "It pulls its chain tight, and mends",
    },
    Trial {
        boss: "miredrowned",
        opens: Opens::Stage(1),
        mode: Mode::Acts,
        watch: Watch::Guards,
        shell: false,
        missed: Missed::HitsAll,
        bodies: None,
        quick: false,
        tell: "The water is rising",
        answered_text: "The water falls back",
        missed_text: "The water comes down on you all",
    },
    Trial {
        boss: "miredrowned",
        opens: Opens::Stage(2),
        mode: Mode::Acts,
        watch: Watch::Holds,
        shell: false,
        missed: Missed::PaidOnTheWay,
        bodies: Some(Bodies { name: "Drowned", count: 3, acts: false }),
        quick: false,
        tell: "Hands reach up out of the water",
        answered_text: "They let go, and sink",
        missed_text: "Somebody is under the water",
    },
    Trial {
        boss: "miredrowned",
        opens: Opens::Stage(3),
        mode: Mode::Acts,
        watch: Watch::Sinks,
        shell: false,
        missed: Missed::Drowns,
        bodies: None,
        quick: false,
        tell: "The water closes over everybody",
        answered_text: "Up, and into the air",
        missed_text: "Nobody has any breath left",
    },
    Trial {
        boss: "ashenleviathan",
        opens: Opens::Stage(1),
        mode: Mode::Acts,
        watch: Watch::Bare,
        shell: true,
        missed: Missed::HitsAll,
        bodies: Some(Bodies { name: "Scale", count: 3, acts: false }),
        quick: false,
        tell: "Its rings close",
        answered_text: "A ring of it hangs broken",
        missed_text: "Its rings flare white hot",
    },
    Trial {
        boss: "ashenleviathan",
        opens: Opens::Stage(2),
        mode: Mode::Acts,
        watch: Watch::Under,
        shell: true,
        missed: Missed::PaidOnTheWay,
        bodies: None,
        quick: false,
        tell: "The floor is hot",
        answered_text: "It comes up under a guard, and falls",
        missed_text: "It comes up through the floor",
    },
    Trial {
        boss: "ashenleviathan",
        opens: Opens::Stage(3),
        mode: Mode::Acts,
        watch: Watch::Inhale,
        shell: true,
        missed: Missed::HitsAll,
        bodies: None,
        quick: false,
        tell: "The whole room leans toward it",
        answered_text: "Its fire runs out through its sides",
        missed_text: "The breath comes back as fire",
    },
    Trial {
        boss: "termina",
        opens: Opens::Stage(1),
        mode: Mode::Acts,
        watch: Watch::Signals,
        shell: true,
        missed: Missed::HitsAll,
        bodies: None,
        quick: false,
        tell: "Signals light down the line",
        answered_text: "The points switch, and the train goes by",
        missed_text: "The train runs straight through",
    },
    Trial {
        boss: "termina",
        opens: Opens::Stage(2),
        mode: Mode::Acts,
        watch: Watch::Body,
        shell: true,
        missed: Missed::HealsTheBoss,
        bodies: Some(Bodies { name: "Cogwright", count: 1, acts: true }),
        quick: false,
        tell: "The Cogwright climbs out of the works",
        answered_text: "Nobody is left to wind her",
        missed_text: "The Cogwright sets her right",
    },
    Trial {
        boss: "termina",
        opens: Opens::Stage(3),
        mode: Mode::Acts,
        watch: Watch::ColdStart,
        shell: true,
        missed: Missed::StartsOnWhatIsLeft,
        bodies: None,
        quick: false,
        tell: "Something in her is still turning over",
        answered_text: "The last of it winds down",
        missed_text: "It catches, and all of her lights up",
    },
    Trial {
        boss: "termina",
        opens: Opens::Stage(3),
        mode: Mode::Acts,
        watch: Watch::Express,
        shell: true,
        missed: Missed::HitsAll,
        bodies: None,
        quick: false,
        tell: "The last train is on the line",
        answered_text: "The last train goes by, and is gone",
        missed_text: "The last train stops for nobody",
    },
    Trial {
        boss: "nestiph",
        opens: Opens::Stage(1),
        mode: Mode::Acts,
        watch: Watch::Pods,
        shell: true,
        missed: Missed::HitsAll,
        bodies: Some(Bodies { name: "Pod", count: 3, acts: false }),
        quick: false,
        tell: "Pods swell and split around her",
        answered_text: "All of it withers together",
        missed_text: "What was cut has grown back",
    },
    Trial {
        boss: "nestiph",
        opens: Opens::Stage(2),
        mode: Mode::Acts,
        watch: Watch::Wake,
        shell: true,
        missed: Missed::HealsTheBoss,
        bodies: None,
        quick: false,
        tell: "Spores settle over {hero}",
        answered_text: "The last of it is coughed up",
        missed_text: "It flowers in {hero}, and she is fed",
    },
    Trial {
        boss: "nestiph",
        opens: Opens::Stage(3),
        mode: Mode::Acts,
        watch: Watch::Body,
        shell: true,
        missed: Missed::HealsTheBoss,
        bodies: Some(Bodies { name: VATMOTHER, count: 1, acts: true }),
        quick: false,
        tell: "She never lets anything go to waste",
        answered_text: "Nothing of hers gets up again",
        missed_text: "She goes back down, and Nestiph is fed",
    },
    Trial {
        boss: "nestiph",
        opens: Opens::Stage(4),
        mode: Mode::Acts,
        watch: Watch::Seed,
        shell: true,
        missed: Missed::HitsAll,
        bodies: None,
        quick: false,
        tell: "Something of mine, in {hero}",
        answered_text: "It dries up in {hero}",
        missed_text: "It was fed, and it opens",
    },
    Trial {
        boss: "nestiph",
        opens: Opens::Stage(4),
        mode: Mode::Acts,
        watch: Watch::Undying,
        shell: true,
        missed: Missed::StartsOnWhatIsLeft,
        bodies: None,
        quick: false,
        tell: "There. Was that so hard?",
        answered_text: "She has nothing left to get up with",
        missed_text: "She comes up out of what was left",
    },
    Trial {
        boss: "slake",
        opens: Opens::Stage(1),
        mode: Mode::Channel,
        watch: Watch::Feed,
        shell: true,
        missed: Missed::HungersOrGorges,
        bodies: None,
        quick: false,
        tell: "He lays his table and opens his mouth",
        answered_text: "He sits back, content",
        missed_text: "He asked for something else",
    },
    Trial {
        boss: "slake",
        opens: Opens::Stage(2),
        mode: Mode::Acts,
        watch: Watch::Dishes,
        shell: false,
        missed: Missed::GoesCold,
        bodies: Some(Bodies { name: VELVETMAW, count: 1, acts: true }),
        quick: false,
        tell: "You look half starved",
        answered_text: "He has to eat it all himself",
        missed_text: "He makes a note of it",
    },
    Trial {
        boss: "slake",
        opens: Opens::Stage(3),
        mode: Mode::Acts,
        watch: Watch::Marked,
        shell: true,
        missed: Missed::GripsTheMarked,
        bodies: None,
        quick: false,
        tell: "A chair is drawn out for {hero}",
        answered_text: "The plate goes back full",
        missed_text: "Another course, and another",
    },
    Trial {
        boss: "slake",
        opens: Opens::Stage(4),
        mode: Mode::Acts,
        watch: Watch::Mimic,
        shell: false,
        missed: Missed::PaidOnTheWay,
        bodies: None,
        quick: false,
        tell: "Go on. Just like me",
        answered_text: "Nobody here has any manners",
        missed_text: "They learn so very fast",
    },
    Trial {
        boss: "slake",
        opens: Opens::Stage(5),
        mode: Mode::Acts,
        watch: Watch::Bill,
        shell: false,
        missed: Missed::PaidOnTheWay,
        bodies: None,
        quick: false,
        tell: "Shall we settle up?",
        answered_text: "There is nothing left on it",
        missed_text: "He keeps the change",
    },
    Trial {
        boss: "allfather",
        opens: Opens::Every,
        mode: Mode::Acts,
        watch: Watch::Homeward,
        shell: false,
        missed: Missed::PaidOnTheWay,
        bodies: Some(Bodies { name: "Slimeling", count: 3, acts: true }),
        quick: false,
        tell: "Little ones roll off to see the world",
        answered_text: "Nobody comes home",
        missed_text: "It tells him everything it saw",
    },
    Trial {
        boss: "allfather",
        opens: Opens::AtInjured,
        mode: Mode::Channel,
        watch: Watch::Homecoming,
        shell: false,
        missed: Missed::PaidOnTheWay,
        bodies: Some(Bodies { name: "Slimeling", count: 6, acts: false }),
        quick: false,
        tell: "He calls, and all of them set off home",
        answered_text: "He calls again, and nothing comes",
        missed_text: "They pile back in, and he is whole",
    },
    Trial {
        boss: "ometus",
        opens: Opens::Stage(1),
        mode: Mode::Acts,
        watch: Watch::Echo,
        shell: false,
        missed: Missed::AllPayPerOffence,
        bodies: None,
        quick: false,
        tell: "This moment has happened before",
        answered_text: "The moment passes, and stays past",
        missed_text: "It happens again, and worse",
    },
    Trial {
        boss: "ometus",
        opens: Opens::Stage(2),
        mode: Mode::Acts,
        watch: Watch::Signals,
        shell: true,
        missed: Missed::HitsAll,
        bodies: None,
        quick: true,
        tell: "Far off, her signals light again",
        answered_text: "Another train goes by",
        missed_text: "The train was always coming",
    },
    Trial {
        boss: "ometus",
        opens: Opens::Stage(3),
        mode: Mode::Channel,
        watch: Watch::Pods,
        shell: true,
        missed: Missed::HitsAll,
        bodies: Some(Bodies { name: "Pod", count: 3, acts: false }),
        quick: true,
        tell: "Her garden comes up through the floor",
        answered_text: "Her garden withers",
        missed_text: "It grows back as if never cut",
    },
    Trial {
        boss: "ometus",
        opens: Opens::Stage(4),
        mode: Mode::Acts,
        watch: Watch::Feed,
        shell: true,
        missed: Missed::HungersOrGorges,
        bodies: None,
        quick: true,
        tell: "His table is laid again",
        answered_text: "The plate is pushed away",
        missed_text: "The feast is never right",
    },
    Trial {
        boss: "ometus",
        opens: Opens::Stage(5),
        mode: Mode::Acts,
        watch: Watch::Overdue,
        shell: false,
        missed: Missed::PaidOnTheWay,
        bodies: None,
        quick: false,
        tell: "I struck you a while ago",
        answered_text: "The hour passes over empty",
        missed_text: "It was over before it began",
    },
    Trial {
        boss: "ometus",
        opens: Opens::Stage(6),
        mode: Mode::Acts,
        watch: Watch::Replays,
        shell: false,
        missed: Missed::PaidOnTheWay,
        bodies: None,
        quick: false,
        tell: "Again, and always again",
        answered_text: "The circle does not close",
        missed_text: "Round it comes, as before",
    },
    Trial {
        boss: "hindmost",
        opens: Opens::Every,
        mode: Mode::Acts,
        watch: Watch::Marked,
        shell: true,
        missed: Missed::HitsTheMarked,
        bodies: None,
        quick: false,
        tell: "Everybody runs, and the last is {hero}",
        answered_text: "It goes by over {hero}",
        missed_text: "It has caught up with {hero}",
    },
];

/// In the order the boss reaches them.
pub fn trials_of(boss: &str) -> impl Iterator<Item = &'static Trial> + '_ {
    TRIALS.iter().filter(move |t| t.boss == boss)
}

pub fn open_on<S: AsRef<str>>(statuses: &[S]) -> Option<Watch> {
    statuses.iter().find_map(|s| Watch::from_token(s.as_ref().strip_prefix("trial:")?))
}

/// Row index from 0.
pub fn row_on<S: AsRef<str>>(boss: &str, statuses: &[S]) -> Option<usize> {
    let watch = open_on(statuses)?;
    trials_of(boss).position(|t| t.watch == watch)
}

/// Whoever it names.
pub fn is_line_of(boss: &str, text: &str) -> bool {
    let moves = stages_of(boss).next().map(|_| [MOVED_LINE, BACK_LINE, PARTED_LINE]).into_iter().flatten();
    trials_of(boss).flat_map(|t| [t.tell, t.answered_text, t.missed_text]).chain(moves).any(|line| {
        match line.split_once("{hero}") {
            Some((before, after)) => {
                text.len() >= before.len() + after.len() && text.starts_with(before) && text.ends_with(after)
            }
            None => text == line,
        }
    })
}

/// `trial_clock:<left>/<of>`, whole seconds. A `Timing` clock runs out at the crack, not the close.
pub const CLOCK_TOKEN: &str = "trial_clock:";

/// 1 to 0.
pub fn clock_on<S: AsRef<str>>(statuses: &[S]) -> Option<f32> {
    share_on(statuses, CLOCK_TOKEN)
}

fn share_on<S: AsRef<str>>(statuses: &[S], token: &str) -> Option<f32> {
    let (left, of) = statuses.iter().find_map(|s| s.as_ref().strip_prefix(token)?.split_once('/'))?;
    let (left, of) = (left.parse::<f32>().ok()?, of.parse::<f32>().ok()?);
    Some((left / of.max(1.0)).clamp(0.0, 1.0))
}

pub const MARK_TOKEN: &str = "trial_mark";

/// On a hero standing in a guard it ordered. In a `RefrainStrikes` or a full `Feed`, on one that has;
/// in an `Echo`, on one whose last order was a guard.
pub const GUARD_TOKEN: &str = "trial_guard";

/// On the bare body of a `Bare` trial, or each pod still standing.
pub const BARE_TOKEN: &str = "trial_bare";

/// On a boss lying open after its move was answered: it cannot act, and takes more.
pub const OPEN_TOKEN: &str = "trial_lies_open";

/// On a boss that has drawn its breath and holds it, or has its mouth full, or hangs
/// from a guard it has bitten into.
pub const HOLD_TOKEN: &str = "trial_hold";

/// `trial_road:<left>/<of>` in whole seconds, on a body crawling back to its boss.
pub const ROAD_TOKEN: &str = "trial_road:";

/// 1 where it was dropped, 0 home.
pub fn road_on<S: AsRef<str>>(statuses: &[S]) -> Option<f32> {
    share_on(statuses, ROAD_TOKEN)
}

/// The status effect on a body as it gets there.
pub const HOME_STATUS: &str = "trial_home";

/// `taught:<TYPE>:<times>` on a boss: a damage type it has learned to shrug off.
pub const TAUGHT_TOKEN: &str = "taught:";

pub const SUMMONED_TOKEN: &str = "summoned";

/// `trial_grudge:<n>`: unanswered misses.
pub const GRUDGE_TOKEN: &str = "trial_grudge:";

/// Every class can do all of these.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Answer {
    Strike,
    StrikeTheBody,
    /// The body wearing [`BARE_TOKEN`].
    StrikeTheBare,
    /// The hero wearing [`MARK_TOKEN`].
    StrikeTheTaken,
    Defend,
    /// Heal or Defend; no attack or offensive skill.
    HoldFire,
    /// Defend, or an item that is not thrown. Even a Psyker's Hold is heard.
    Hush,
    /// Anything but to give the hero wearing [`MARK_TOKEN`] health.
    LeaveThem,
    Free,
}

/// `boss` and `hero` are what each wears. `None` with no trial open.
pub fn answer<B: AsRef<str>, H: AsRef<str>>(boss: &[B], hero: &[H]) -> Option<Answer> {
    let counts = boss.iter().any(|s| s.as_ref().starts_with("trial_count:"));
    let holds = boss.iter().any(|s| s.as_ref() == HOLD_TOKEN);
    let wears = |token: &str| hero.iter().any(|s| s.as_ref() == token);
    let (marked, guarded) = (wears(MARK_TOKEN), wears(GUARD_TOKEN));
    let (called, passed) = (wears(CALLED_TOKEN), wears(PASSED_TOKEN));
    let (tied, taut, pulled) = (wears(TIED_TOKEN), wears(TAUT_TOKEN), wears(PULLED_TOKEN));
    Some(match open_on(boss)? {
        Watch::Hands if called && (!marked || guarded) => Answer::Strike,
        Watch::Holds if wears(HELD_TOKEN) => Answer::Defend,
        Watch::Holds => Answer::StrikeTheBody,
        Watch::Sinks if depth_on(hero).is_some_and(|(n, of)| n >= of) => Answer::Strike,
        Watch::Sinks => Answer::Defend,
        Watch::Poles if called => Answer::Strike,
        Watch::Spikes if passed => Answer::Free,
        Watch::Spikes => Answer::Defend,
        Watch::Volley if passed => Answer::Free,
        Watch::Volley if guarded => Answer::HoldFire,
        Watch::Volley => Answer::Defend,
        Watch::Chained if !tied => Answer::Free,
        Watch::Chained if taut && !pulled => Answer::Strike,
        Watch::Chained if guarded => Answer::HoldFire,
        Watch::Chained => Answer::Defend,
        Watch::Wings if holds && guarded => Answer::Strike,
        Watch::Wings if holds => Answer::Defend,
        Watch::Wings if marked => Answer::Strike,
        Watch::Wings if guarded => Answer::HoldFire,
        Watch::Wings => Answer::Defend,
        Watch::Among => Answer::StrikeTheBare,
        Watch::Prey if holds => Answer::Strike,
        Watch::Prey if marked && guarded => Answer::HoldFire,
        Watch::Prey if marked => Answer::Defend,
        Watch::Prey if built_on(boss) > 0 => Answer::StrikeTheBody,
        Watch::Prey => Answer::Free,
        Watch::Reach if holds => Answer::Strike,
        Watch::Reach => Answer::HoldFire,
        Watch::Plates | Watch::Patched if guarded => Answer::Strike,
        Watch::Plates | Watch::Patched => Answer::Defend,
        Watch::Wake | Watch::Duet if marked => Answer::Defend,
        Watch::Wake | Watch::Duet => Answer::StrikeTheTaken,
        Watch::Verse => Answer::StrikeTheBare,
        Watch::Passed if marked => Answer::Defend,
        Watch::Passed => Answer::Strike,
        Watch::Both if marked && holds && !guarded => Answer::Defend,
        Watch::Both if marked => Answer::Strike,
        Watch::Both => Answer::HoldFire,
        Watch::Under if holds && marked && !guarded => Answer::Defend,
        Watch::Under => Answer::Free,
        Watch::Inhale if holds => Answer::Strike,
        Watch::Inhale if ring_on(boss) >= MOUTH => Answer::Defend,
        Watch::Inhale => Answer::HoldFire,
        Watch::ColdStart if holds => Answer::StrikeTheBare,
        Watch::ColdStart => Answer::HoldFire,
        Watch::Express if marked => Answer::Defend,
        Watch::Express => Answer::Free,
        Watch::Seed if marked => Answer::Defend,
        Watch::Seed => Answer::LeaveThem,
        Watch::Undying => Answer::StrikeTheBare,
        Watch::Dishes if wears(SERVED_TOKEN) => Answer::Defend,
        Watch::Dishes => Answer::Strike,
        Watch::Mimic if !holds => Answer::Free,
        Watch::Mimic if shown_on(boss) == Some(PLATE) => Answer::Strike,
        Watch::Mimic => Answer::Defend,
        Watch::Bill if bill_on(hero) == 0 => Answer::Strike,
        Watch::Overdue if hero.iter().any(|s| s.as_ref().starts_with(crate::statuses::LATE_TOKEN)) => Answer::Defend,
        Watch::Replays if !holds && owes_on(hero) > 0 => Answer::Defend,
        Watch::Overdue | Watch::Replays => Answer::Strike,
        Watch::Bill => Answer::Defend,
        Watch::Brace if marked => Answer::Defend,
        Watch::Brace => Answer::Strike,
        Watch::Bare | Watch::Pods => Answer::StrikeTheBare,
        Watch::Burrows if holds => Answer::StrikeTheBare,
        Watch::Collects if marked => Answer::Defend,
        Watch::Collects if holds => Answer::Free,
        Watch::Kneels | Watch::Collects => Answer::StrikeTheBare,
        Watch::Body | Watch::Homeward | Watch::Homecoming | Watch::Haunted | Watch::Burrows => Answer::StrikeTheBody,
        Watch::Marked | Watch::Signals | Watch::Wavers | Watch::Hands | Watch::Poles if marked => Answer::Defend,
        Watch::Marked | Watch::Signals | Watch::Wavers | Watch::Hands | Watch::Poles => Answer::Free,
        Watch::Feed if holds && guarded => Answer::HoldFire,
        Watch::Feed if holds => Answer::Defend,
        Watch::Feed => Answer::Strike,
        Watch::Echo if guarded => Answer::Strike,
        Watch::Echo => Answer::Defend,
        Watch::Guards => Answer::Defend,
        Watch::RefrainStrikes if guarded => Answer::HoldFire,
        Watch::RefrainStrikes => Answer::Defend,
        Watch::Silence => Answer::Hush,
        // It says how many blows it wants only once they count.
        Watch::Timing if counts && guarded => Answer::Strike,
        Watch::Timing => Answer::Defend,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashMap;

    #[test]
    fn a_trial_bars_the_wind_ups_that_ask_the_opposite() {
        use crate::abilities::Tell;
        use Watch::*;
        for w in Watch::ALL {
            let (guard, plates, swell) = match w {
                Plates | Patched | Brace | Hands | Chained | Poles | Holds => (false, false, true),
                Prey | Passed => (false, false, true),
                Timing | Feed | Echo | Wings | Among | Burrows | Sinks | Reach | Both | Inhale | ColdStart | Mimic => (true, true, true),
                Guards | RefrainStrikes | Silence | Signals | Express | Dishes | Bill | Overdue | Replays => (true, true, false),
                Under | Wake | Duet | Verse | Bare | Marked | Body | Pods | Homeward | Homecoming | Wavers | Volley | Haunted | Seed | Undying | Kneels | Collects | Spikes => (false, false, false),
            };
            assert!(!w.bars(Tell::Jaws), "{w:?}");
            assert_eq!(w.bars(Tell::Plates), plates, "{w:?}");
            assert_eq!(w.bars(Tell::Eye), guard, "{w:?}");
            assert_eq!(w.bars(Tell::Swell), swell, "{w:?}");
        }
    }

    #[test]
    fn every_named_boss_has_a_trial_from_the_start_or_at_injured() {
        for boss in crate::bosses::keys() {
            assert!(trials_of(boss).next().is_some(), "{boss} asks nothing of the party");
        }
        for t in TRIALS {
            assert!(crate::bosses::keys().any(|k| k == t.boss), "{} is no boss", t.boss);
        }
    }

    #[test]
    fn no_two_bosses_ask_the_same_thing_the_same_way() {
        let mut seen: HashMap<(Watch, Mode, Opens, bool), &str> = HashMap::new();
        for t in TRIALS {
            if let Some(other) = seen.insert((t.watch, t.mode, t.opens, t.bodies.is_some_and(|b| b.acts)), t.boss) {
                panic!("{} and {other} share a trial", t.boss);
            }
        }
    }

    /// A mid-fight client has only statuses to tell rows apart.
    #[test]
    fn a_boss_s_rows_are_told_apart_by_what_it_wears() {
        for boss in crate::bosses::keys() {
            for (i, t) in trials_of(boss).enumerate() {
                assert_eq!(row_on(boss, &[format!("trial:{}", t.watch.token())]), Some(i), "{boss}");
            }
        }
        assert_eq!(row_on("briarlord", &["trial_grudge:2"]), None);
    }

    #[test]
    fn a_trial_s_lines_are_known_whoever_they_name() {
        assert!(is_line_of("briarlord", "The briarlord points at Ada"));
        assert!(is_line_of("hollowbishop", "Sermon of silence!"));
        assert!(!is_line_of("hollowbishop", "THE HYMN OF NOTHING!"));
        assert!(!is_line_of("sepulcher", "The briarlord points at Ada"));
        assert_eq!(clock_on(&["trial_clock:3/12"]), Some(0.25));
        assert_eq!(clock_on(&["trial_secs:3"]), None);
    }

    #[test]
    fn every_line_is_said_and_short() {
        for t in TRIALS {
            for text in [t.tell, t.answered_text, t.missed_text] {
                assert!(!text.is_empty(), "{} has a line missing", t.boss);
                assert!(text.len() <= 50, "{}: too long to read in a fight: {text}", t.boss);
                assert!(!text.contains("{hero}") || t.names_a_hero(), "{}: {text}", t.boss);
            }
        }
    }

    #[test]
    fn no_line_tells_the_party_what_to_do_or_how_many_times() {
        const ORDERS: &[&str] = &[
            "attack", "strike", "hit", "hurt", "kill", "defend", "guard", "heal", "wait", "stop",
            "use", "keep", "do", "don't", "must", "break", "free", "save", "ready", "now", "first",
            "times", "once", "twice", "one", "two", "three", "four",
        ];
        for t in TRIALS {
            for text in [t.tell, t.answered_text, t.missed_text] {
                assert!(!text.contains("{n}") && !text.contains(|c: char| c.is_ascii_digit()), "{text}");
            }
            // Only the opening line is held to words.
            let said = t.tell.to_lowercase();
            for word in said.split(|c: char| !c.is_alphanumeric() && c != '\'') {
                assert!(!ORDERS.contains(&word), "{}: `{word}` gives it away: {}", t.boss, t.tell);
            }
        }
    }

    #[test]
    fn only_a_trial_about_bodies_summons_them() {
        for t in TRIALS {
            let about = matches!(t.watch, Watch::Body | Watch::Bare | Watch::Pods | Watch::Haunted | Watch::Burrows | Watch::Among | Watch::Kneels | Watch::Collects | Watch::Holds | Watch::Dishes) || t.watch.goes_home();
            assert_eq!(t.bodies.is_some(), about, "{}", t.boss);
            assert!(t.bodies.is_none_or(|b| b.count > 0), "{}", t.boss);
            // Or striking the boss past the body would be the better play.
            // Those who are asked answer by guarding, whatever the others strike.
            let guarded = matches!(t.watch, Watch::Holds | Watch::Dishes);
            assert!(t.bodies.is_none() || t.shell || t.watch.goes_home() || t.watch.forgives() || guarded, "{}", t.boss);
        }
    }

    #[test]
    fn the_token_round_trips_and_a_watch_that_wants_strikes_is_answered_by_one() {
        for w in Watch::ALL {
            assert_eq!(open_on(&[format!("trial:{}", w.token())]), Some(w));
            let arm = if matches!(w, Watch::Reach | Watch::Inhale | Watch::ColdStart | Watch::Mimic) { HOLD_TOKEN } else { "" };
            let on = [format!("trial:{}", w.token()), "trial_count:2".to_string(), arm.to_string(), format!("{SHOWS_TOKEN}{PLATE}")];
            let struck = [&[][..], &[GUARD_TOKEN], &[MARK_TOKEN], &[CALLED_TOKEN], &[TIED_TOKEN, TAUT_TOKEN], &["trial_depth:4/4"]].iter().any(|hero| {
                use Answer::*;
                matches!(
                    answer(&on, hero),
                    Some(Strike | StrikeTheBody | StrikeTheBare | StrikeTheTaken)
                )
            });
            assert_eq!(w.wants_strikes(), struck, "{w:?}");
        }
        let (nobody, marked, guarded) = (&[][..] as &[&str], &[MARK_TOKEN][..], &[GUARD_TOKEN][..]);
        assert_eq!(answer(&["trial_secs:4", "trial_left:50"], marked), None);
        assert_eq!(answer(&["trial:marked"], nobody), Some(Answer::Free));
        assert_eq!(answer(&["trial:marked"], marked), Some(Answer::Defend));
        assert_eq!(answer(&["trial:wait"], guarded), Some(Answer::Defend));
        assert_eq!(answer(&["trial:wait", "trial_count:2"], nobody), Some(Answer::Defend));
        assert_eq!(answer(&["trial:wait", "trial_count:2"], guarded), Some(Answer::Strike));
        assert_eq!(answer(&["trial:no_strikes"], nobody), Some(Answer::Defend));
        assert_eq!(answer(&["trial:no_strikes"], guarded), Some(Answer::HoldFire));
        assert_eq!(answer(&["trial:plates"], nobody), Some(Answer::Defend));
        assert_eq!(answer(&["trial:plates"], guarded), Some(Answer::Strike));
        assert_eq!(answer(&["trial:inhale", "trial_ring:4"], nobody), Some(Answer::HoldFire));
        assert_eq!(answer(&["trial:inhale", "trial_ring:4", HOLD_TOKEN], nobody), Some(Answer::Strike));
        assert_eq!(answer(&["trial:inhale", "trial_ring:10"], nobody), Some(Answer::Defend));
        assert_eq!(answer(&["trial:brace"], marked), Some(Answer::Defend));
        assert_eq!(answer(&["trial:wake"], nobody), Some(Answer::StrikeTheTaken));
        assert_eq!(answer(&["trial:sinks"], &["trial_depth:1/3", GUARD_TOKEN]), Some(Answer::Defend));
        assert_eq!(answer(&["trial:sinks"], &["trial_depth:3/3", GUARD_TOKEN]), Some(Answer::Strike));
        assert_eq!(answer(&["trial:prey", "trial_built:2"], nobody), Some(Answer::StrikeTheBody));
        assert_eq!(answer(&["trial:prey", "trial_built:2", HOLD_TOKEN], nobody), Some(Answer::Strike));
    }
}
