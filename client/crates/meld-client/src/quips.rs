//! What is said to a party that has just beaten a floor (UX-43).

use bevy::prelude::*;

/// How a floor went.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub(crate) struct Went {
    /// Somebody standing was nearly not.
    pub close: bool,
    pub fallen: bool,
    /// Off a floor with a clock, with most of it left.
    pub quick: bool,
    /// Barely a scratch on anybody.
    pub clean: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum On {
    Any,
    Close,
    Fallen,
    Quick,
    Clean,
}

const LINES: &[(On, &str)] = &[
    (On::Any, "New floor, new you! Well... old you. But experienced!"),
    (On::Any, "Awww, you made it. Guess you can die on this floor instead."),
    (On::Any, "Congratulations! Your reward is more stairs."),
    (On::Any, "You learned something up there. Mostly what teeth feel like."),
    (On::Any, "The monsters upstairs left a review. One star."),
    (On::Any, "Every floor is a ground floor if you fall hard enough."),
    (On::Any, "You are now legally too experienced to be surprised by a bush."),
    (On::Any, "Down is the new up. Please do not check that."),
    (On::Any, "Somewhere, your mother is telling people you work in an office."),
    (On::Any, "That floor will be telling its therapist about you."),
    (On::Any, "Experience: what you get instead of a refund."),
    (On::Any, "You smell stronger. That is not the same as being stronger, but you are that too."),
    (On::Any, "The next floor has heard about you. It laughed, but it has heard."),
    (On::Any, "Good news: you are wiser. Bad news: you kept going down anyway."),
    (On::Any, "Mind the gap. And the claws. Mostly the claws."),
    (On::Any, "Floor beaten. It had a family, you know. You beat them too."),
    (On::Any, "You have unlocked: slightly worse lighting."),
    (On::Any, "Put it on your resume: 'Good with stairs.'"),
    (On::Any, "That is one small step for you, and one giant mess for whoever sweeps up there."),
    (On::Any, "The stairs only go down. So does the average survival rate."),
    (On::Any, "You did it! Nobody saw, but you did it!"),
    (On::Any, "Your knees filed a complaint. It was denied."),
    (On::Any, "Fun fact: nobody has ever died on the floor you just left. Again. Today."),
    (On::Any, "You are the best hero on this staircase."),
    (On::Close, "Wow, that was close. Like the first kiss you missed."),
    (On::Close, "You won! Now stop bleeding on the stairs."),
    (On::Close, "Technically alive is the best kind of alive."),
    (On::Close, "Death says hi. You two really should catch up."),
    (On::Close, "That was not a plan. That was a coin landing on its edge."),
    (On::Close, "You had them right where they wanted you."),
    (On::Close, "Have you tried not being hit? Just an idea."),
    (On::Fallen, "Everybody made it! For small values of everybody."),
    (On::Fallen, "Lift with your knees. They are heavier when they are not helping."),
    (On::Fallen, "Somebody is getting carried. This time it is not a joke."),
    (On::Fallen, "The floor took one for the team. Sorry, took one FROM the team."),
    (On::Quick, "In a hurry to be hurt somewhere else?"),
    (On::Quick, "So fast the traps are still asking who that was."),
    (On::Quick, "You ran like you left the oven on."),
    (On::Clean, "Not a scratch! The next floor takes that personally."),
    (On::Clean, "Did you even fight, or just disappoint them to death?"),
    (On::Clean, "Look at you, all clean. That will not last."),
];

/// Which lines have been said. None comes round again until every one that would do has.
#[derive(Resource, Default)]
pub(crate) struct Quips {
    said: Vec<usize>,
}

impl Quips {
    /// `roll` picks among the lines that fit. One about how it went comes before one that would
    /// do for any floor, half the time.
    pub(crate) fn next(&mut self, went: Went, roll: u64) -> &'static str {
        let fits = |on: On| match on {
            On::Any => true,
            On::Close => went.close,
            On::Fallen => went.fallen,
            On::Quick => went.quick,
            On::Clean => went.clean,
        };
        let all: Vec<usize> = (0..LINES.len()).filter(|&i| fits(LINES[i].0)).collect();
        if all.iter().all(|i| self.said.contains(i)) {
            self.said.retain(|i| !all.contains(i));
        }
        let fresh: Vec<usize> = all.into_iter().filter(|i| !self.said.contains(i)).collect();
        let about: Vec<usize> = fresh.iter().copied().filter(|&i| LINES[i].0 != On::Any).collect();
        let from = if about.is_empty() || roll & 1 == 1 { &fresh } else { &about };
        let i = from[(roll >> 1) as usize % from.len()];
        self.said.push(i);
        LINES[i].1
    }
}

pub(crate) fn roll(now: f64) -> u64 {
    use std::hash::BuildHasher;
    std::hash::RandomState::new().hash_one(now.to_bits())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn nothing_is_said_twice_until_everything_has_been() {
        let mut q = Quips::default();
        let any = LINES.iter().filter(|(on, _)| *on == On::Any).count();
        let said: std::collections::HashSet<_> = (0..any as u64).map(|i| q.next(Went::default(), i * 7919)).collect();
        assert_eq!(said.len(), any);
        q.next(Went::default(), 3);
        assert_eq!(q.said.len(), 1, "and then it starts again");
    }

    #[test]
    fn a_line_never_claims_what_did_not_happen() {
        let on = |line: &str| LINES.iter().find(|l| l.1 == line).unwrap().0;
        for i in 0..500 {
            assert_eq!(on(Quips::default().next(Went::default(), i)), On::Any);
        }
        let near = Went { close: true, ..default() };
        let about = (0..500).filter(|i| on(Quips::default().next(near, *i)) == On::Close).count();
        assert!((250..500).contains(&about), "{about} of 500 were about the narrow escape");
    }

    #[test]
    fn every_line_can_be_drawn_and_read_in_the_time_it_has() {
        for (i, (_, line)) in LINES.iter().enumerate() {
            assert!(line.is_ascii() && line.len() <= 90, "{line}");
            assert!(LINES[..i].iter().all(|l| l.1 != *line), "{line} is there twice");
        }
    }
}
