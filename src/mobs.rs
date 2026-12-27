//! The mobs that natural spawning counts (`NaturalSpawner.createState`), which the game does not tell. They are counted
//! while somebody asks, some in each turn of their level: for what the game is asked of a mob it looks through all of them.
use mod_api::*;
use std::collections::{BTreeMap, HashSet};

/// How old a count is when the next one begins, in ticks. One that is older than `OLD`, as nobody asked for so long, is
/// not told while there is time to wait for the next.
const FRESH: u64 = 100;
const OLD: u64 = 200;
/// The work of one turn: how many mobs times how many there are to look through, while somebody waits for the count and
/// while the last one still serves. The first takes the game about 7 milliseconds, the other 1.
const HASTY_TURN: usize = 1_000_000;
const EACH_TURN: usize = 140_000;
/// The chunks around a player where mobs spawn, and those of the square that makes.
const SPAWN_DISTANCE: i32 = 8;
const SPAWN_AREA: i32 = 17 * 17;
const SPECTATORS: &str = "minecraft:spectators_generate_chunks";
/// The corners of any level. To ask for all entities fails while one of its players is dead.
const LEVEL: [[f64; 3]; 2] = [[-3.2e7, -4096.0, -3.2e7], [3.2e7, 4096.0, 3.2e7]];

/// Mobs by category.
type Counts = Vec<(MobCategory, i32)>;

/// What a level held at the last count.
#[derive(Default)]
pub struct Level {
    /// The tick somebody asked in last.
    wanted: u64,
    /// The chunks where the level may spawn more.
    chunks: Option<i32>,
    /// The tick the last count was done in.
    known: Option<(u64, Counts)>,
    /// Those not looked at yet, how many there were, and the count so far.
    left: Option<(std::vec::IntoIter<EntityRef>, usize, Counts)>,
}

impl Level {
    fn is_old(&self, now: u64) -> bool {
        self.known.as_ref().is_none_or(|(tick, _)| now - tick > OLD)
    }
}

impl Level {
    /// How many mobs there were of `categories`.
    pub fn count(&self, categories: &[MobCategory]) -> Option<i32> {
        let (_, counts) = self.known.as_ref()?;
        let counts = counts.iter().filter(|(of, _)| categories.contains(of));
        Some(counts.map(|(_, count)| count).sum())
    }

    /// How many there may be of what has `most` in a square of chunks.
    pub fn cap(&self, most: i32) -> Option<i32> {
        self.chunks.map(|chunks| most * chunks / SPAWN_AREA)
    }
}

#[derive(Default)]
pub struct MobCounts(BTreeMap<String, Level>);

impl MobCounts {
    /// The last count of `level`, and whether the next is worth waiting for. From now on it is made again and again.
    pub fn of(&mut self, level: &str, now: u64) -> (&Level, bool) {
        let level = self.0.entry(level.to_owned()).or_default();
        level.wanted = now;
        let is_old = level.is_old(now);
        (level, is_old)
    }

    /// Goes on counting in the turn of `level`.
    pub fn turn(&mut self, host: &dyn ServerHost, level: LevelRef, now: u64) {
        let Some(counted) = self.0.get_mut(level.dimension_id()) else {
            return;
        };
        if counted.left.is_none() {
            let is_fresh = |(tick, _): &(u64, _)| now - tick < FRESH;
            if now - counted.wanted > OLD || counted.known.as_ref().is_some_and(is_fresh) {
                return;
            }
            let Some(entities) = level.entities_in(host, LEVEL[0], LEVEL[1]) else {
                return;
            };
            counted.chunks = Some(spawn_chunks(host, level));
            let all = entities.len().max(1);
            counted.left = Some((entities.into_iter(), all, Counts::new()));
        }
        let is_hasty = counted.is_old(now);
        let Some((left, all, counts)) = &mut counted.left else {
            return;
        };
        let work = if is_hasty { HASTY_TURN } else { EACH_TURN };
        let turn = left.by_ref().take((work / *all).max(1));
        for category in turn.filter_map(|entity| category(host, entity)) {
            match counts.iter_mut().find(|(of, _)| *of == category) {
                Some((_, count)) => *count += 1,
                None => counts.push((category, 1)),
            }
        }
        if left.len() == 0 {
            counted.known = Some((now, std::mem::take(counts)));
            counted.left = None;
        }
    }
}

/// The category of a mob that counts: one that stays for good does not.
fn category(host: &dyn ServerHost, entity: EntityRef) -> Option<MobCategory> {
    let mob = host.mob(entity)?;
    let category = entity
        .kind(host)?
        .category(host)
        .filter(|it| *it != MobCategory::Misc)?;
    let stays = mob.persistence_required(host) == Some(true)
        || mob.requires_custom_persistence(host) == Some(true);
    (!stays).then_some(category)
}

/// `DistanceManager.getNaturalSpawnChunkCount`.
fn spawn_chunks(host: &dyn ServerHost, level: LevelRef) -> i32 {
    let is_off = |rule| matches!(rule, Ok(GameRuleValue::Bool(false)));
    let has_spectators = !is_off(host.game_rule(SPECTATORS));
    let mut chunks = HashSet::new();
    for player in level.online_players(host).unwrap_or_default() {
        let counts = has_spectators || player.is_spectator(host) != Some(true);
        let Some([x, _, z]) = player.entity().position(host).filter(|_| counts) else {
            continue;
        };
        let [x, z] = [x, z].map(|at| (at / 16.0).floor() as i32);
        let around = -SPAWN_DISTANCE..=SPAWN_DISTANCE;
        chunks.extend(
            around
                .clone()
                .flat_map(|dx| around.clone().map(move |dz| (x + dx, z + dz))),
        );
    }
    chunks.len() as i32
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mobs_are_added_up() {
        let level = Level {
            known: Some((
                0,
                vec![(MobCategory::Monster, 5), (MobCategory::Creature, 2)],
            )),
            chunks: Some(2 * SPAWN_AREA + 100),
            ..Level::default()
        };
        let many = [
            MobCategory::Monster,
            MobCategory::Creature,
            MobCategory::Ambient,
        ];
        assert_eq!(
            [&many[..1], &many].map(|of| level.count(of)),
            [Some(5), Some(7)]
        );
        assert_eq!([70, -1].map(|most| level.cap(most)), [Some(164), Some(-2)]);
        assert_eq!(
            (Level::default().count(&many), Level::default().cap(1)),
            (None, None)
        );
    }

    #[test]
    fn a_count_is_waited_for_when_nobody_kept_it_new() {
        let mut mobs = MobCounts::default();
        assert!(mobs.of("a", 5).1, "there is none yet");
        mobs.0.get_mut("a").unwrap().known = Some((7, Counts::new()));
        assert!(!mobs.of("a", 7 + OLD).1 && mobs.of("a", 8 + OLD).1);
        assert!(mobs.of("b", 8).1);
    }
}
