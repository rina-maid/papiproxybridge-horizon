//! The time, and the smoothed tick time. A mod is not told the time, but the game tells it of each
//! player who is on; and Java's own smoothed tick time is kept here from the ring of tick times.
use crate::format;
use mod_api::*;

/// How many ticks `host.tick_times()` keeps, in a ring.
const SAMPLES: usize = 100;
const SETTINGS: &str = "papiproxybridge/settings.yml";

#[derive(Default)]
pub struct Clock {
    /// Minutes ahead of UTC, from `utc_offset`.
    offset: i64,
    /// The zone of `time_zone`, by name, when it is set; its offset is read at the time asked.
    zone: Option<String>,
    /// Whether the settings were read.
    is_read: bool,
    /// Java's smoothed tick time, in milliseconds, the EMA of `MinecraftServer.tickServer`.
    smoothed: f32,
    /// The last `tick_times()` and the slot written last, to find the tick since the last reading.
    seen: Vec<u64>,
    newest: Option<usize>,
    /// The wall time of the server's first tick, once somebody asked for the uptime.
    started: Option<f64>,
}

impl Clock {
    /// At the start of each tick: read the settings once, and smooth the tick that just ended.
    pub fn start_tick(&mut self, host: &dyn ServerHost) {
        if !self.is_read {
            self.is_read = true;
            self.read_settings(host);
        }
        if let Some(ns) = self.hear(host.tick_times()) {
            self.smoothed = self.smoothed * 0.8 + ns as f32 / 1_000_000.0 * 0.199_999_99;
        }
    }

    /// Java's smoothed tick time, in milliseconds; `None` until a tick has been heard.
    pub fn smoothed(&self) -> Option<f32> {
        (self.smoothed != 0.0).then_some(self.smoothed)
    }

    /// The milliseconds since 1970, as the game tells it of a player who is on: now, read in that
    /// very call. Any player on gives the same time, so the first who is on is used when none is
    /// named.
    pub fn now(&self, host: &dyn ServerHost, player: Option<u128>) -> Option<f64> {
        let uuid = player.or_else(|| host.players().server_players().first().map(|p| p.uuid()))?;
        host.player_last_played(uuid).map(|ms| ms as f64)
    }

    /// The milliseconds since the server's first tick: `now - (now - ticks * 50)` at the first ask,
    /// then `now - started`.
    pub fn uptime(&mut self, host: &dyn ServerHost, player: Option<u128>, ticks: u64) -> i64 {
        let Some(now) = self.now(host, player) else {
            return (ticks as i64) * 50;
        };
        let started = self.started.get_or_insert(now - ticks as f64 * 50.0);
        (now - *started) as i64
    }

    /// The minutes ahead of UTC at `now`: the zone of `time_zone` when it is set, else `utc_offset`.
    pub fn offset_at(&self, now: i64) -> i64 {
        match &self.zone {
            Some(zone) => format::zone_offset(zone, now).unwrap_or(self.offset),
            None => self.offset,
        }
    }

    /// The tick since the last reading, from what changed in `tick_times()`. The ring holds the last
    /// `SAMPLES` ticks, tick `n` at `n % SAMPLES`, so the next tick written is one slot on from the
    /// last. A reading that moved more than the one slot is a jump (a restart, a skipped tick), and
    /// nothing is heard until the ring is whole again.
    fn hear(&mut self, times: Vec<u64>) -> Option<u64> {
        let n = SAMPLES;
        debug_assert_eq!(times.len(), n);
        if self.seen.len() != n {
            self.seen = vec![0; n];
        }
        let changed: Vec<usize> = (0..n).filter(|&i| times[i] != self.seen[i]).collect();
        let next = self.newest.map(|at| (at + 1) % n);
        let tick = match (next, &changed[..]) {
            (Some(next), [] | [_]) if changed.first().is_none_or(|&at| at == next) => {
                self.newest = Some(next);
                Some(times[next])
            }
            (None, [at]) => {
                self.newest = Some(*at);
                Some(times[*at])
            }
            (None, []) => None,
            (Some(next), changed) => {
                let run = (0..n)
                    .take_while(|&i| changed.contains(&((next + i) % n)))
                    .count();
                if run < n && run == changed.len() {
                    self.newest = Some((next + run - 1) % n);
                    Some(times[next])
                } else {
                    self.newest = None;
                    None
                }
            }
            (None, _) => None,
        };
        self.seen = times;
        tick
    }

    /// `utc_offset` and `time_zone` from `config/papiproxybridge/settings.yml`, read once.
    fn read_settings(&mut self, host: &dyn ServerHost) {
        let file = ConfigPath::new(SETTINGS).and_then(|file| host.config_files().read(&file));
        let text = file
            .map(|bytes| String::from_utf8_lossy(&bytes).into_owned())
            .unwrap_or_default();
        if setting(&text, "messenger") == Some("REDIS") {
            crate::state::warn(
                host,
                "settings.yml: a Horizon mod cannot use REDIS. Set PLUGIN_MESSAGE here and on the proxy.",
            );
        }
        if let Some(zone) = setting(&text, "time_zone").filter(|zone| !zone.is_empty()) {
            if format::zone_offset(zone, 0).is_some() {
                self.zone = Some(zone.to_owned());
            } else {
                let message = format!(
                    "settings.yml: time_zone {zone:?} is no zone such as Asia/Bangkok, so the utc_offset is used."
                );
                crate::state::warn(host, &message);
            }
        }
        if let Some(zone) = setting(&text, "utc_offset") {
            self.offset = match format::offset(zone) {
                Some(offset) => offset,
                None => {
                    crate::state::warn(
                        host,
                        "settings.yml: utc_offset is no offset such as +07:00, so times are in UTC.",
                    );
                    0
                }
            };
        }
    }
}

fn setting<'a>(text: &'a str, name: &str) -> Option<&'a str> {
    let mut values = text
        .lines()
        .filter_map(|line| line.strip_prefix(name)?.strip_prefix(':'));
    let value = values.next()?;
    Some(value.split(" #").next()?.trim().trim_matches(['"', '\'']))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn settings_are_read_from_yaml() {
        let text =
            "# x\nmessenger: REDIS\nredis:\n  utc_offset: no\nutc_offset: '+07:00' # Bangkok\n";
        assert_eq!(setting(text, "messenger"), Some("REDIS"));
        assert_eq!(setting(text, "utc_offset"), Some("+07:00"));
        assert_eq!(setting("", "utc_offset"), None);
    }

    #[test]
    fn hear_finds_the_tick_written_since_last() {
        let mut clock = Clock::default();
        // No tick yet: nothing is heard.
        assert_eq!(clock.hear(vec![0; SAMPLES]), None);
        // One tick written at slot 5.
        let mut times = vec![0; SAMPLES];
        times[5] = 1_234;
        assert_eq!(clock.hear(times.clone()), Some(1_234));
        // The ring moves on: the next tick is one slot on, at slot 6.
        times[6] = 2_345;
        assert_eq!(clock.hear(times), Some(2_345));
    }

    #[test]
    fn hear_says_nothing_when_the_ring_jumps() {
        let mut clock = Clock::default();
        let mut times = vec![0; SAMPLES];
        times[5] = 1_234;
        clock.hear(times.clone());
        // Slots 6 and 8 move but 7 does not: not a clean run, so nothing is heard and the ring is
        // re-anchored.
        times[6] = 2_345;
        times[8] = 3_456;
        assert_eq!(clock.hear(times.clone()), None);
        // From the new anchor, the next single slot is heard again.
        times[9] = 4_567;
        assert_eq!(clock.hear(times), Some(4_567));
    }

    #[test]
    fn offset_at_uses_the_zone_when_set() {
        let mut clock = Clock::default();
        clock.offset = 420; // +07:00
        // No zone: the fixed offset.
        assert_eq!(clock.offset_at(0), 420);
        // A zone: its own offset at that time, New York in January is EST.
        clock.zone = Some("America/New_York".into());
        assert_eq!(clock.offset_at(0), -300);
        // A zone that is not there falls back to the fixed offset.
        clock.zone = Some("No/Such".into());
        assert_eq!(clock.offset_at(0), 420);
    }
}
