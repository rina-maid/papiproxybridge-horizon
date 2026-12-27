//! `WorldPlaceholders`.
use super::*;
use crate::format;

/// `MobCategory` in order, with the mobs of each that are allowed in a square of chunks.
const CATEGORIES: [(&str, MobCategory, i32); 8] = [
    ("MONSTER", MobCategory::Monster, 70),
    ("CREATURE", MobCategory::Creature, 10),
    ("AMBIENT", MobCategory::Ambient, 15),
    ("AXOLOTLS", MobCategory::Axolotls, 5),
    (
        "UNDERGROUND_WATER_CREATURE",
        MobCategory::UndergroundWaterCreature,
        5,
    ),
    ("WATER_CREATURE", MobCategory::WaterCreature, 5),
    ("WATER_AMBIENT", MobCategory::WaterAmbient, 20),
    ("MISC", MobCategory::Misc, -1),
];

impl Placeholders<'_> {
    pub(super) fn world(&mut self, id: &str, argument: &str) -> Option<Text> {
        let host = &*self.host;
        let level = self.player?.level(host)?;
        // A level without a clock of its own, such as the Nether, stands at 0.
        let clock = || level.clock_time(host).unwrap_or(0);
        match id {
            "time" => {
                let (hour, minute) = format::world_time(clock());
                text(format!("{hour:02}:{minute:02}"))
            }
            "time_alt" => {
                let (hour, minute) = format::world_time(clock());
                let half = if hour > 11 { "PM" } else { "AM" };
                text(format!("{:02}:{minute:02} {half}", (hour + 11) % 12 + 1))
            }
            "day" => text((clock() / 24_000).to_string()),
            "id" => text(level.dimension_id()),
            "name" => text(format::title(path(level.dimension_id()))),
            "player_count" => {
                self.state.budget.owe(COMMAND);
                text(level.online_players(host)?.len().to_string())
            }
            "weather" => text(
                match (level.is_thundering(host)?, level.is_raining(host)?) {
                    (true, _) => "rain & thunder",
                    (_, true) => "rain",
                    _ => "clear",
                },
            ),
            "mob_count" | "mob_count_colored" | "mob_cap" => self.mobs(id, argument, level),
            _ => None,
        }
    }

    fn mobs(&mut self, id: &str, argument: &str, level: LevelRef) -> Option<Text> {
        let name = argument.to_uppercase();
        let named = CATEGORIES
            .iter()
            .filter(|(of, ..)| name.is_empty() || *of == name);
        let (categories, most): (Vec<_>, Vec<_>) =
            named.map(|(_, category, most)| (*category, *most)).unzip();
        if categories.is_empty() {
            return text("");
        }
        let State {
            mobs,
            budget,
            ticks,
            ..
        } = &mut *self.state;
        let (mobs, is_old) = mobs.of(level.dimension_id(), *ticks);
        if is_old {
            budget.lack();
        }
        let cap = mobs.cap(most.iter().sum())?;
        let count = if id == "mob_cap" {
            cap
        } else {
            mobs.count(&categories)?
        };
        match id {
            "mob_count_colored" if count > 0 => {
                colored(count.to_string(), format::mob_color(count, cap))
            }
            "mob_count_colored" => colored("-", "gray"),
            _ => text(count.to_string()),
        }
    }
}
