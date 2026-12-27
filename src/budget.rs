//! What requests may cost the game. Whoever is on the server can send them, so neither one player's nor all of them
//! together take more of a tick than this. Besides, the game stops a mod for good whose call takes more than 100
//! milliseconds of work. The measure is the time of one value the game is asked for, about 4 microseconds.
use std::collections::BTreeMap;

/// What a tick spends on all requests, and on those of one connection.
const TICK: u32 = 2048;
const SHARE: u32 = 256;
/// What one connection may spend at once. The shares of the next ticks pay it off, and whatever went beyond.
const AT_ONCE: u32 = 512;
/// What a tick spends at most: more than `TICK` only for connections that used no more than a little of late. So whoever
/// asks a lot, be they many, does not keep the others waiting.
const MOST: u32 = 2 * TICK;
const LITTLE: u32 = 256;
/// Which part of what was used is forgotten in each tick.
const FORGOTTEN: u32 = 16;

/// What each request costs, and each of its placeholders.
const REQUEST: u32 = 4;
pub const PLACEHOLDER: u32 = 4;
/// What a command costs, or another answer as dear.
pub const COMMAND: u32 = 16;
/// How many bytes of a request are read, or of an answer written, in the time of one value.
const BYTES: usize = 512;

/// What it costs to read or write `count` bytes.
pub fn bytes(count: usize) -> u32 {
    (count / BYTES) as u32
}

/// What a connection has not paid off yet, and what it used of late.
#[derive(Default)]
struct Account {
    debt: u32,
    used: u32,
}

#[derive(Default)]
pub struct Budget {
    spent: u32,
    accounts: BTreeMap<u128, Account>,
    asking: u128,
    is_short: bool,
}

impl Budget {
    pub fn tick(&mut self) {
        self.spent = self.spent.saturating_sub(TICK);
        self.accounts.retain(|_, account| {
            account.debt = account.debt.saturating_sub(SHARE);
            account.used -= account.used.div_ceil(FORGOTTEN);
            account.debt > 0 || account.used > 0
        });
    }

    /// What the connection of `sender` used of late.
    pub fn used(&self, sender: u128) -> u32 {
        self.accounts.get(&sender).map_or(0, |account| account.used)
    }

    /// What follows is for a request on the connection of `sender`. False when it has to wait.
    pub fn begin(&mut self, sender: u128) -> bool {
        self.asking = sender;
        self.pay(REQUEST)
    }

    /// Pays for something, or does not when no time is left for it. What is paid for is paid before it is done.
    pub fn pay(&mut self, cost: u32) -> bool {
        let account = self.accounts.entry(self.asking).or_default();
        let most = if account.used <= LITTLE { MOST } else { TICK };
        let has_time = self.spent < most && account.debt < AT_ONCE;
        if has_time {
            self.owe(cost);
        }
        has_time
    }

    /// Pays for what is done in any case. After something very dear the others wait for the next tick, but no longer.
    pub fn owe(&mut self, cost: u32) {
        self.spent = self.spent.saturating_add(cost).min(MOST);
        let account = self.accounts.entry(self.asking).or_default();
        account.debt = account.debt.saturating_add(cost);
        account.used = account.used.saturating_add(cost);
    }

    /// A placeholder goes without something that a later tick has time for.
    pub fn lack(&mut self) {
        self.is_short = true;
    }

    /// Whether the last placeholder lacked something.
    pub fn was_short(&mut self) -> bool {
        std::mem::take(&mut self.is_short)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn commands(budget: &mut Budget, sender: u128) -> usize {
        budget.begin(sender);
        (0..100).filter(|_| budget.pay(COMMAND)).count()
    }

    #[test]
    fn nobody_keeps_the_others_from_their_share() {
        let mut budget = Budget::default();
        assert_eq!(
            [1, 1, 2].map(|sender| commands(&mut budget, sender)),
            [32, 0, 32]
        );
        for tick in 0..50 {
            budget.tick();
            let spent: usize = (1..=40).map(|sender| commands(&mut budget, sender)).sum();
            assert!(spent <= (MOST / COMMAND) as usize, "{spent} in tick {tick}");
            // However many always ask, somebody else has time in the end, and not only once.
            assert!(
                tick < 5 || (0..5).all(|_| budget.begin(100 + tick)),
                "tick {tick}"
            );
        }
    }

    #[test]
    fn what_was_dear_is_paid_off_by_whom_it_was_for() {
        let mut budget = Budget::default();
        assert!(budget.begin(1));
        budget.owe(u32::MAX);
        budget.owe(u32::MAX);
        assert!(!budget.begin(2), "it took more than the tick");
        budget.tick();
        assert!(budget.begin(2) && !budget.begin(1));
        budget.accounts.get_mut(&1).unwrap().debt = AT_ONCE + SHARE;
        budget.tick();
        assert!(!budget.begin(1));
        budget.tick();
        assert!(budget.begin(1));
    }

    #[test]
    fn what_was_used_is_forgotten() {
        let mut budget = Budget::default();
        budget.begin(1);
        assert_eq!((budget.used(1), budget.used(2)), (REQUEST, 0));
        budget.owe(1600 - REQUEST);
        budget.tick();
        assert_eq!(budget.used(1), 1500);
        (0..200).for_each(|_| budget.tick());
        assert!(budget.accounts.is_empty());
    }

    #[test]
    fn a_placeholder_tells_once_what_it_lacked() {
        let mut budget = Budget::default();
        budget.lack();
        assert!(budget.was_short() && !budget.was_short());
    }
}
