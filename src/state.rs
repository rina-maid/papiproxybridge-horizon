//! What is kept between requests.
use crate::budget::{Budget, COMMAND};
use crate::clock::Clock;
use crate::mobs::MobCounts;
use crate::queue::Queue;
use mod_api::*;
use std::collections::BTreeMap;
use std::sync::Arc;

/// How long a dear answer is used again, in ticks.
const FRESH: u64 = 20;
/// How long it is kept for a tick that has no time to look it up anew.
const KEPT: u64 = 200;
/// The game cuts a longer line of a command's answer, between two characters.
const CUT: usize = 4096 - 3;

/// The commands that list names, however many there are. That many take the game about 20 milliseconds. With 10,000 it
/// would stop the mod for good, and how many there are only the list tells.
const LISTS: [&str; 2] = ["scoreboard players list", "team list"];
const MOST_NAMES: usize = 2000;
/// The file that is there while the first list is made.
const LISTING: &str = "listing";

/// Dear answers by what was asked, with the tick they were looked up in.
pub struct Kept<V>(BTreeMap<String, (u64, V)>);

impl<V> Default for Kept<V> {
    fn default() -> Self {
        Self(BTreeMap::new())
    }
}

impl<V: Clone> Kept<V> {
    /// What is answered without a lookup: what was kept, while it is fresh or when there is no time for another.
    /// `Err` when it is to be looked up.
    pub fn settled(&self, key: &str, now: u64, budget: &mut Budget) -> Result<Option<V>, ()> {
        let old = self.0.get(key);
        let is_fresh = old.is_some_and(|(tick, _)| now - tick < FRESH);
        if !is_fresh && budget.pay(COMMAND) {
            return Err(());
        }
        if old.is_none() {
            budget.lack();
        }
        Ok(old.map(|(_, value)| value.clone()))
    }

    pub fn keep(&mut self, key: &str, now: u64, value: V) {
        self.0.insert(key.to_owned(), (now, value));
    }

    fn tidy(&mut self, now: u64) {
        self.0.retain(|_, (tick, _)| now - *tick < KEPT);
    }
}

#[derive(Default)]
pub struct State {
    pub ticks: u64,
    pub budget: Budget,
    pub queue: Queue,
    pub clock: Clock,
    pub mobs: MobCounts,
    pub motd: Option<Text>,
    /// What players were like when it was asked for last. The dead do not tell.
    pub seen: BTreeMap<u128, Seen>,
    /// The names of items, by who has them and where, and none for one that is not to be read.
    pub items: Kept<Option<Text>>,
    commands: Kept<Vec<String>>,
    scores: Kept<Arc<Vec<(String, i32)>>>,
    mods: Option<LoadedMods>,
    /// Whether the game may be asked for lists of names, once that is known, and whether the next one is the first.
    may_list: Option<bool>,
    is_first_list: bool,
    is_warned: bool,
}

/// A player's yaw and pitch, and their name with what a team puts around it.
#[derive(Clone, Default)]
pub struct Seen {
    pub look: Option<[f32; 2]>,
    pub name: Option<String>,
}

impl State {
    pub fn tick(&mut self) {
        self.ticks += 1;
        self.budget.tick();
        if self.ticks.is_multiple_of(KEPT) {
            self.items.tidy(self.ticks);
            self.commands.tidy(self.ticks);
            self.scores.tidy(self.ticks);
        }
    }

    /// What the console is told for `command`, which must only ask.
    pub fn ask(&mut self, host: &mut dyn ServerHost, command: &str) -> Option<Vec<String>> {
        if let Ok(known) = self.commands.settled(command, self.ticks, &mut self.budget) {
            return known;
        }
        let is_list = LISTS.iter().any(|list| command.starts_with(list));
        if is_list && !self.may_list(host) {
            return None;
        }
        let answer = host.commands().run_command_with_output(command);
        if is_list {
            self.listed(host, answer.feedback.first().map_or(0, |line| names(line)));
        }
        if answer.success
            && answer.feedback.is_empty()
            && !std::mem::replace(&mut self.is_warned, true)
        {
            warn(
                host,
                "The game rule send_command_feedback is off: placeholders of teams and top scores have no value.",
            );
        }
        self.commands
            .keep(command, self.ticks, answer.feedback.clone());
        Some(answer.feedback)
    }

    /// Whether the game may be asked for a list of names. Before the first of a run a file is written, which is gone again
    /// when the list is there: if it still is there in another run, that list was the end of the mod.
    fn may_list(&mut self, host: &dyn ServerHost) -> bool {
        if self.may_list.is_none() {
            let is_new = ConfigPath::new(LISTING).is_ok_and(|file| {
                let files = host.data_files();
                matches!(files.stat(&file), Ok(None)) && files.write(&file, b"").is_ok()
            });
            self.may_list = Some(is_new);
            self.is_first_list = is_new;
            if !is_new {
                warn(
                    host,
                    "Horizon stopped this mod when it asked for a list of names, or its data folder cannot be written. \
                    So placeholders of team display names and top scores have no value. To try again, delete the file \
                    horizon-mod-data/papiproxybridge/listing.",
                );
            }
        }
        self.may_list == Some(true)
    }

    /// The game made a list of `count` names, which takes it about 9 microseconds each.
    fn listed(&mut self, host: &dyn ServerHost, count: usize) {
        if std::mem::take(&mut self.is_first_list)
            && let Ok(file) = ConfigPath::new(LISTING)
        {
            let _ = host.data_files().delete(&file);
        }
        self.budget.owe(count.saturating_mul(2) as u32);
        if count > MOST_NAMES {
            self.may_list = Some(false);
            warn(
                host,
                "There are too many names on the scoreboard or on one team for a mod to ask for them. \
                So placeholders of team display names and top scores have no value.",
            );
        }
    }

    /// Who has a score on `objective`, the highest first. `None` when the game does not tell of all.
    pub fn scores(
        &mut self,
        host: &mut dyn ServerHost,
        objective: &str,
    ) -> Option<Arc<Vec<(String, i32)>>> {
        if let Ok(known) = self.scores.settled(objective, self.ticks, &mut self.budget) {
            return known;
        }
        let answer = self.ask(host, "scoreboard players list")?;
        let holders = holders(answer.first()?)?;
        self.budget.owe(holders.len() as u32);
        let score = |holder: &&str| {
            Some((
                holder.to_string(),
                host.scoreboard_score(holder, objective)?,
            ))
        };
        let mut scores: Vec<_> = holders.iter().filter_map(score).collect();
        scores.sort_by_key(|(_, score)| std::cmp::Reverse(*score));
        let scores = Arc::new(scores);
        self.scores.keep(objective, self.ticks, scores.clone());
        Some(scores)
    }

    /// The mods, which stay the same while the server runs.
    pub fn mods(&mut self, host: &dyn ServerHost) -> LoadedMods {
        self.mods.get_or_insert_with(|| host.mods()).clone()
    }
}

pub fn warn(host: &dyn ServerHost, line: &str) {
    let _ = host
        .messages()
        .console_log(crate::ID, ConsoleLevel::Warn, line);
}

/// How many names are in a list, as its line tells: `There are 2 tracked ...` or `Team [Red] has 2 member(s): ...`.
fn names(line: &str) -> usize {
    let count = line.rsplit_once("] has ").map_or(line, |(_, rest)| rest);
    count
        .split(' ')
        .find_map(|word| word.parse().ok())
        .unwrap_or(0)
}

/// The names in the answer to `scoreboard players list`. `None` when they may not all be there.
fn holders(line: &str) -> Option<Vec<&str>> {
    let Some((head, names)) = line.split_once(": ") else {
        return Some(Vec::new());
    };
    let names: Vec<&str> = names.split(", ").collect();
    let count = head.split(' ').find_map(|word| word.parse().ok());
    (count == Some(names.len()) && line.len() < CUT).then_some(names)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn score_holders_are_all_there_or_none() {
        assert_eq!(holders("There are no tracked entities"), Some(vec![]));
        assert_eq!(
            holders("There are 2 tracked entity/entities: Steve, #x"),
            Some(vec!["Steve", "#x"])
        );
        assert_eq!(
            holders("There are 3 tracked entity/entities: Steve, #x"),
            None
        );
        let long = format!("There are 1 tracked entity/entities: {}", "a".repeat(4059));
        assert_eq!((long.len(), holders(&long)), (4096, None));
    }

    #[test]
    fn a_list_tells_how_long_it_is() {
        assert_eq!(names("There are no tracked entities"), 0);
        assert_eq!(names("There are 3000 tracked entity/entities: 7, b"), 3000);
        assert_eq!(names("Team [R 2 D] has 45 member(s): 3, 4"), 45);
        assert_eq!(names("There are no members on team [5 a]"), 0);
    }

    #[test]
    fn what_was_kept_is_answered_when_there_is_no_time() {
        let mut budget = Budget::default();
        budget.begin(1);
        let kept = Kept([("old".to_owned(), (50, 'a')), ("new".to_owned(), (99, 'b'))].into());
        assert_eq!(kept.settled("new", 100, &mut budget), Ok(Some('b')));
        assert_eq!(
            kept.settled("old", 100, &mut budget),
            Err(()),
            "it is looked up again"
        );
        budget.owe(1000);
        assert_eq!(kept.settled("old", 100, &mut budget), Ok(Some('a')));
        assert!(!budget.was_short());
        assert_eq!(kept.settled("none", 100, &mut budget), Ok(None));
        assert!(budget.was_short());
    }
}
