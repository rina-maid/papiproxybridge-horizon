//! `ServerPlaceholders`.
use super::*;
use crate::arguments::named;
use crate::{format, pattern};

const USUAL_TIME: &str = "HH:mm:ss";

impl Placeholders<'_> {
    pub(super) fn server(&mut self, id: &str, argument: &str) -> Option<Text> {
        let host = &*self.host;
        match id {
            "tps" | "tps_colored" => {
                let (rate, mspt) = host.tick_stats();
                // Java's own smoothed tick time, falling back to the ring average until a tick has
                // been heard.
                let mspt = self.state.clock.smoothed().map(f64::from).unwrap_or(mspt);
                let tps = format::tps(rate, mspt);
                let shown = format::number(tps, format::decimals(argument, 1));
                if id == "tps" {
                    text(shown)
                } else {
                    colored(shown, format::tps_color(tps))
                }
            }
            "mspt" | "mspt_colored" => {
                let (_, mspt) = host.tick_stats();
                let mspt = self.state.clock.smoothed().map(f64::from).unwrap_or(mspt);
                let shown = format::number(mspt, 0);
                if id == "mspt" {
                    text(shown)
                } else {
                    colored(shown, format::mspt_color(mspt))
                }
            }
            "time" => {
                let now = self
                    .state
                    .clock
                    .now(host, self.player.as_ref().map(|p| p.uuid()))?
                    as i64;
                let pattern = if argument.trim().is_empty() {
                    USUAL_TIME
                } else {
                    argument
                };
                let offset = self.state.clock.offset_at(now);
                text(pattern::simple_date(now, offset, pattern).unwrap_or_default())
            }
            "time_new" => {
                let now = self
                    .state
                    .clock
                    .now(host, self.player.as_ref().map(|p| p.uuid()))?
                    as i64;
                // A zone by name (Asia/Bangkok) or by offset (+07:00); with neither, the server's own.
                let offset = match named(argument, "zone") {
                    Some(zone) if zone.is_empty() => return text(""),
                    Some(zone) => format::offset(&zone).or_else(|| format::zone_offset(&zone, now)),
                    None => Some(self.state.clock.offset_at(now)),
                };
                let offset = offset?;
                let pattern = named(argument, "format").unwrap_or_else(|| USUAL_TIME.to_owned());
                text(pattern::date_time(now, offset, &pattern).unwrap_or_default())
            }
            "uptime" => {
                let ticks = self.state.ticks;
                let uptime =
                    self.state
                        .clock
                        .uptime(host, self.player.as_ref().map(|p| p.uuid()), ticks);
                match argument {
                    "" => text(format::duration(uptime / 1000)),
                    pattern => text(pattern::duration(uptime, pattern).unwrap_or_default()),
                }
            }
            "version" => text(host.game_version()),
            // Only a server list ping tells it.
            "motd" => self.state.motd.clone(),
            "mod_version" | "mod_name" | "mod_description" => {
                let mods = self.state.mods(host);
                let (version, name, description) = match mods.get(argument) {
                    Some(found) => (found.version(), found.name(), found.description()),
                    // One of the mods to Fabric.
                    None if argument == "minecraft" => (host.game_version(), "Minecraft", ""),
                    None => return invalid("Invalid argument"),
                };
                text(match id {
                    "mod_version" => version,
                    "mod_name" => name,
                    _ => description,
                })
            }
            // What the game tells its clients.
            "brand" => text("horizon"),
            "mod_count" => text(self.state.mods(host).ids().count().to_string()),
            // The name of the server's thread, which is what the original shows.
            "name" => text("Server"),
            "online" => {
                self.state.budget.owe(COMMAND);
                text(host.players().server_players().len().to_string())
            }
            "max_players" => text(host.server_max_players()?.to_string()),
            "objective_name_top" | "objective_score_top" => {
                let Some((objective, position)) = argument.split_once(' ') else {
                    return invalid("Not enough arguments!");
                };
                if !self.is_objective(objective)? {
                    return invalid("Invalid objective!");
                }
                let position = position.split(' ').next()?.parse::<usize>().ok();
                let scores = self.state.scores(self.host, objective)?;
                match position.and_then(|position| scores.get(position.checked_sub(1)?)) {
                    Some((name, _)) if id == "objective_name_top" => text(name),
                    Some((_, score)) => text(score.to_string()),
                    None => invalid("Invalid position!"),
                }
            }
            "objective_score_player" => {
                let mut parts = argument.split(' ');
                let (Some(objective), Some(name)) = (parts.next(), parts.next()) else {
                    return invalid("Not enough arguments!");
                };
                match host.scoreboard_score(name, objective) {
                    Some(score) => text(score.to_string()),
                    None if self.is_objective(objective)? => invalid("Player Not Found!"),
                    None => invalid("Invalid Objective!"),
                }
            }
            _ => None,
        }
    }

    /// Whether there is an objective `name`, which only a command tells. `execute if score` is used,
    /// not `scoreboard players get`: the latter copies every holder's name for tab completion, so it
    /// grows with the board, while this does not.
    fn is_objective(&mut self, name: &str) -> Option<bool> {
        let is_plain = |c: char| c.is_ascii_alphanumeric() || "_-.+".contains(c);
        if name.is_empty() || !name.chars().all(is_plain) {
            return Some(false);
        }
        self.state.budget.owe(COMMAND);
        let answer = self
            .host
            .commands()
            .run_command_with_output(&format!("execute if score # {name} matches 0"));
        Some(
            !answer
                .feedback
                .first()
                .is_some_and(|line| line.starts_with("Unknown scoreboard objective")),
        )
    }
}
