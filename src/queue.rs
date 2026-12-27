//! Requests on their way: each waits for the turn of its player's level, and for time.
use crate::answer::Answer;
use crate::protocol::Request;
use mod_api::*;
use std::collections::BTreeMap;

/// How many wait at once.
const WAITING: usize = 4096;
/// How many wait of one connection, and how many bytes of text. The game takes as much of one in a tick.
const WAITING_EACH: (usize, usize) = (64, 1 << 18);
/// What a request counts for, in bytes, without its text, and how many count as much as the price of one value.
const LEAST: usize = 64;
const BYTES: usize = 8;
/// After how many ticks a request is answered with what can be had. The proxy waits for 20 or more, Velocitab for 30.
const OVERDUE: u64 = 10;

/// A request, and what is known of it.
pub struct Asked {
    pub request: Request,
    pub sender: PlayerRef,
    pub response: &'static str,
    pub is_json: bool,
    /// The tick it came in.
    pub since: u64,
    /// Where its player is, once that was looked up.
    pub level: Option<LevelRef>,
    /// What was found out so far.
    pub answer: Option<Answer>,
}

impl Asked {
    pub fn is_overdue(&self, now: u64) -> bool {
        now - self.since >= OVERDUE
    }
}

/// The requests by connection.
#[derive(Default)]
pub struct Queue(BTreeMap<u128, Vec<Asked>>);

impl Queue {
    /// Whether there is a place for another request on the connection of `sender`.
    pub fn has_place(&self, sender: u128) -> bool {
        let all: usize = self.0.values().map(Vec::len).sum();
        let own = self.0.get(&sender).map_or(&[][..], Vec::as_slice);
        let bytes: usize = own.iter().map(|asked| asked.request.text.len()).sum();
        all < WAITING && own.len() < WAITING_EACH.0 && bytes < WAITING_EACH.1
    }

    pub fn put(&mut self, asked: Asked) {
        self.0.entry(asked.sender.uuid()).or_default().push(asked);
    }

    /// Takes up to `most` of those that are `next`. First come those of whoever `used` the least, and of one connection
    /// each counts what it asked before. So neither many nor long nor dear requests keep the others waiting.
    pub fn take(
        &mut self,
        most: usize,
        next: impl Fn(&Asked) -> bool,
        used: impl Fn(u128) -> u32,
    ) -> Vec<Asked> {
        let mut taken = Vec::new();
        for (&sender, own) in &mut self.0 {
            let (used, mut length) = (used(sender) as usize, 0);
            taken.extend(own.extract_if(.., |asked| next(asked)).map(|asked| {
                length += LEAST + asked.request.text.len();
                (used + length / BYTES, asked)
            }));
        }
        taken.sort_by_key(|(order, _)| *order);
        let left = taken.split_off(most.min(taken.len()));
        left.into_iter().for_each(|(_, asked)| self.put(asked));
        self.0.retain(|_, own| !own.is_empty());
        taken.into_iter().map(|(_, asked)| asked).collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use mod_api::prelude::PlayersHost;
    use mod_api::testing::FakeHost;

    fn asked(host: &FakeHost, sender: u128, id: u128, text: &str) -> Asked {
        Asked {
            request: Request {
                requester: sender,
                id,
                format_for: sender,
                text: text.into(),
            },
            sender: host.player(sender).unwrap(),
            response: "",
            is_json: false,
            since: 0,
            level: None,
            answer: None,
        }
    }

    fn host() -> FakeHost {
        let mut host = FakeHost::new();
        for player in 0..80 {
            host.join(player, player as u32 + 1);
        }
        host
    }

    #[test]
    fn whoever_asked_the_least_comes_first() {
        let (host, mut queue) = (host(), Queue::default());
        let long = "a".repeat(5 * LEAST);
        for (sender, id, text) in [
            (1, 10, &*long),
            (1, 11, ""),
            (2, 20, ""),
            (2, 21, ""),
            (3, 30, "a"),
        ] {
            queue.put(asked(&host, sender, id, text));
        }
        let used = |sender| if sender == 3 { 1000 } else { 0 };
        let mut take = |most, next: fn(&Asked) -> bool| -> Vec<u128> {
            queue
                .take(most, next, used)
                .into_iter()
                .map(|asked| asked.request.id)
                .collect()
        };
        assert_eq!(take(9, |asked| asked.request.id == 21), [21]);
        assert_eq!(take(1, |_| true), [20]);
        assert_eq!(take(9, |_| true), [10, 11, 30]);
        assert!(take(9, |_| true).is_empty());
    }

    #[test]
    fn only_so_many_wait() {
        let (host, mut queue) = (host(), Queue::default());
        let mut waits = |sender, text: &str| {
            let has_place = |_: &_| {
                let has_place = queue.has_place(sender);
                if has_place {
                    queue.put(asked(&host, sender, 0, text));
                }
                has_place
            };
            (0..100).filter(has_place).count()
        };
        assert_eq!(waits(0, "a"), WAITING_EACH.0);
        assert_eq!(waits(1, &"a".repeat(1 << 15)), 8);
        assert_eq!(
            (2..80).map(|sender| waits(sender, "")).sum::<usize>(),
            WAITING - 64 - 8
        );
    }

    #[test]
    fn nobody_waits_for_ever() {
        let asked = Asked {
            since: 5,
            ..asked(&host(), 1, 0, "")
        };
        assert!(!asked.is_overdue(5 + OVERDUE - 1) && asked.is_overdue(5 + OVERDUE));
    }
}
