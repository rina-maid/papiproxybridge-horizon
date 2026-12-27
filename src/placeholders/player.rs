//! `PlayerPlaceholders`.
use super::*;
use crate::arguments::is_on;
use crate::{format, pattern};

/// The health of a player whom nothing makes stronger. How strong the dead were is not told.
const USUAL_HEALTH: f32 = 20.0;
const STATISTICS: [StatType; 9] = [
    StatType::Mined,
    StatType::Crafted,
    StatType::Used,
    StatType::Broken,
    StatType::PickedUp,
    StatType::Dropped,
    StatType::Killed,
    StatType::KilledBy,
    StatType::Custom,
];

/// A handle does not tell its team's name, but its transferred form is the world's number and then the name.
fn team_name(team: &TeamRef) -> Option<String> {
    let mut form = wire::Writer::new();
    form.put(team);
    let (_, name) = wire::Reader::new(form.bytes())
        .take::<(u64, String)>()
        .ok()?;
    Some(name)
}

fn team_color(host: &dyn ServerHost, team: TeamRef) -> Option<&'static str> {
    match team.color(host)? {
        TeamColorSetting::Color(color) => Some(color.name()),
        _ => None,
    }
}

impl Placeholders<'_> {
    pub(super) fn player(&mut self, id: &str, argument: &str, player: PlayerRef) -> Option<Text> {
        let host = &*self.host;
        let has_argument = !argument.is_empty();
        let looks =
            |axis: bool, name: &'static str| text(if axis { format::axis(name) } else { name });
        // The dead have no body.
        let living = host.living(player.entity());
        match id {
            "name" | "name_visual" | "name_unformatted" => text(player.name(host)?),
            "displayname" | "display_name" | "displayname_visual" | "display_name_visual" => {
                let color = self
                    .team(player)
                    .and_then(|team| team_color(&*self.host, team));
                let name = self.display_name(player)?;
                match color {
                    Some(color) => colored(name, color),
                    None => text(name),
                }
            }
            "displayname_unformatted" | "display_name_unformatted" => {
                text(self.display_name(player)?)
            }
            "ping" => text(player.latency(host)?.to_string()),
            "ping_colored" => {
                let ping = player.latency(host)?;
                colored(ping.to_string(), format::ping_color(ping))
            }
            "inventory_slot" | "inventory_slot_no_rarity" => {
                self.inventory_slot(player, argument, id == "inventory_slot")
            }
            "equipment_slot" | "equipment_slot_no_rarity" => {
                self.equipment_slot(player, argument, id == "equipment_slot")
            }
            "playtime" => {
                let ticks =
                    i64::from(player.stat(host, StatType::Custom, "minecraft:play_time")?);
                match argument {
                    "" => text(format::duration(ticks / 20)),
                    pattern => text(pattern::duration(ticks * 50, pattern).unwrap_or_default()),
                }
            }
            "statistic" | "statistic_raw" => {
                self.statistic(argument, player, id == "statistic_raw")
            }
            "objective" if !has_argument => invalid("No player!"),
            "objective" => match host.scoreboard_score(&player.name(host)?, argument) {
                Some(score) => text(score.to_string()),
                None => invalid("Invalid objective!"),
            },
            "facing" | "facing_axis" => {
                let [yaw, pitch] = self.look(player)?;
                looks(id == "facing_axis", format::nearest_direction(yaw, pitch))
            }
            "horizontal_facing" | "horizontal_facing_axis" => {
                let [yaw, _] = self.look(player)?;
                looks(
                    id == "horizontal_facing_axis",
                    format::horizontal_direction(yaw),
                )
            }
            "pos_x" | "pos_y" | "pos_z" => {
                let at = self.position(player)?[usize::from(id.as_bytes()[4] - b'x')];
                text(format::number(at, format::decimals(argument, 2)))
            }
            "pos_x_scaled" | "pos_y_scaled" | "pos_z_scaled" => {
                let at = self.position(player)?[usize::from(id.as_bytes()[4] - b'x')];
                let to = Identifier::parse(argument)
                    .map(|id| id.to_string())
                    .unwrap_or_default();
                let scale = self.scale(player.level(host)?.dimension_id()) / self.scale(&to);
                text(format::number(at * scale, format::decimals(argument, 2)))
            }
            "uuid" => text(format::uuid(player.uuid())),
            "health" => {
                let health = living.map_or(Some(0.0), |it| it.health(host))?;
                text(format::number(health.into(), 0))
            }
            "max_health" => {
                let health = living.map_or(Some(USUAL_HEALTH), |it| it.max_health(host))?;
                text(format::number(health.into(), 0))
            }
            "hunger" => text(player.food(host)?.level.to_string()),
            "saturation" => text(format::number(player.food(host)?.saturation.into(), 0)),
            // What `/waypoint modify` set is not told.
            "locator_color" => text(format!("#{:06X}", format::locator_color(player.uuid()))),
            "team_color" => {
                let color = self.team(player).and_then(|team| team_color(host, team));
                text(color.unwrap_or(if has_argument { argument } else { "white" }))
            }
            "team_name" => text(
                self.team(player)
                    .map_or(Some(String::new()), |team| team_name(&team))?,
            ),
            "team_displayname" | "team_displayname_formatted" => {
                let Some(team) = self.team(player) else {
                    return text("");
                };
                let command = format!("team list {}", team_name(&team)?);
                let color = team_color(host, team);
                let line = self.state.ask(self.host, &command)?.into_iter().next()?;
                let name = line.strip_prefix("Team [")?;
                let name = &name[..name.rfind("] has ")?];
                match color {
                    _ if id == "team_displayname" => text(name),
                    Some(color) => colored(format!("[{name}]"), color),
                    None => text(format!("[{name}]")),
                }
            }
            "biome" | "biome_raw" => {
                let at = self.position(player)?.map(|at| at.floor() as i32);
                let biome = player.level(host)?.biome_at(host, at)?;
                if id == "biome_raw" {
                    return text(biome);
                }
                let key = format!("biome.{}", biome.replacen(':', ".", 1));
                Some(Text::translate(key, vec![Text::literal(biome)]))
            }
            "head" => {
                let profile = player.profile(host)?;
                let id: Vec<i32> = (0..4)
                    .rev()
                    .map(|at| (player.uuid() >> (at * 32)) as i32)
                    .collect();
                let properties = profile.properties.iter().map(|it| {
                    let mut property = serde_json::json!({ "name": it.name, "value": it.value });
                    if let Some(signature) = &it.signature {
                        property["signature"] = signature.as_str().into();
                    }
                    property
                });
                let properties: Vec<Value> = properties.collect();
                let head = serde_json::json!({
                    "player": { "name": profile.name, "id": id, "properties": properties },
                    "hat": is_on(argument, true),
                });
                host.text_from_json(&head.to_string()).ok()?
            }
            _ => None,
        }
    }

    fn team(&self, player: PlayerRef) -> Option<TeamRef> {
        self.host.team_of(&ScoreHolder::Player(player))
    }

    /// `Entity.getDisplayName`: with what a team and other mods put around it, and the nickname in place of the name.
    fn display_name(&mut self, player: PlayerRef) -> Option<String> {
        let host = &*self.host;
        let name = player.name(host)?;
        // The game tells the shown name of the living only.
        let seen = self.state.seen.entry(player.uuid()).or_default();
        seen.name = player.entity().name(host).or(seen.name.take());
        let shown = seen.name.clone().unwrap_or_else(|| name.clone());
        // What stands before a name holds it more often than what comes after.
        Some(
            match (player.nickname(host).flatten(), shown.rfind(&name)) {
                (Some(nickname), Some(at)) => {
                    [&shown[..at], &nickname, &shown[at + name.len()..]].concat()
                }
                (Some(nickname), None) => nickname,
                (None, _) => shown,
            },
        )
    }

    /// Where the player is, or died, which is told to the block.
    fn position(&self, player: PlayerRef) -> Option<[f64; 3]> {
        let host = &*self.host;
        player.entity().position(host).or_else(|| {
            let BlockPos { x, y, z, .. } = player.last_death_location(host)?.pos();
            Some([f64::from(x) + 0.5, y.into(), f64::from(z) + 0.5])
        })
    }

    /// The player's yaw and pitch, and of the dead what they were when they were asked for last.
    fn look(&mut self, player: PlayerRef) -> Option<[f32; 2]> {
        let seen = self.state.seen.entry(player.uuid()).or_default();
        seen.look = player.entity().rotation(&*self.host).or(seen.look);
        seen.look
    }

    /// The scale of a level's coordinates. One that is unknown counts as the Overworld.
    fn scale(&self, level: &str) -> f64 {
        let host = &*self.host;
        match host
            .level(level)
            .and_then(|level| level.dimension_type(host))
        {
            Some(kind) => kind.coordinate_scale,
            // A level nobody went to is not there yet.
            None if level == NETHER => 8.0,
            None => 1.0,
        }
    }

    /// `<custom statistic>` or `<type> <key>`.
    fn statistic(&self, argument: &str, player: PlayerRef, is_raw: bool) -> Option<Text> {
        let host = &*self.host;
        if argument.is_empty() {
            return invalid("No player!");
        }
        let mut parts = argument.trim_end_matches(' ').split(' ');
        let first = parts.next().unwrap_or_default();
        let (kind, key) = match parts.next() {
            Some(key) => (
                STATISTICS
                    .into_iter()
                    .find(|kind| kind.path() == path(first)),
                key,
            ),
            None => (Some(StatType::Custom), first),
        };
        let key = Identifier::parse(key).ok().map(|key| key.to_string());
        let (Some(kind), Some(key)) = (kind, key) else {
            return invalid("Invalid statistic!");
        };
        let value = player.stat(host, kind, &key)?;
        let is_custom = kind == StatType::Custom;
        if is_custom && host.registry_entry("minecraft:custom_stat", &key).is_none() {
            return invalid("Invalid statistic!");
        }
        text(match is_raw {
            true => value.to_string(),
            false => format::statistic(is_custom.then(|| path(&key)), value),
        })
    }
}
