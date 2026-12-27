//! The built-in placeholders of Text Placeholder API.
mod item;
mod player;
mod server;
mod world;

use crate::budget::{COMMAND, PLACEHOLDER};
use crate::state::State;
use mod_api::text::TextContent;
use mod_api::*;
use serde_json::Value;

/// `%server:used_ram%` and `%server:max_ram%` are left out: no mod is told the server's memory.
#[rustfmt::skip]
const KNOWN: &[&str] = &[
    "player:name", "player:name_visual", "player:name_unformatted", "player:ping", "player:ping_colored",
    "player:displayname", "player:display_name", "player:displayname_visual", "player:display_name_visual",
    "player:displayname_unformatted", "player:display_name_unformatted", "player:inventory_slot",
    "player:inventory_slot_no_rarity", "player:equipment_slot", "player:equipment_slot_no_rarity", "player:playtime",
    "player:statistic", "player:statistic_raw", "player:objective", "player:facing", "player:facing_axis",
    "player:horizontal_facing", "player:horizontal_facing_axis", "player:pos_x", "player:pos_y", "player:pos_z",
    "player:pos_x_scaled", "player:pos_y_scaled", "player:pos_z_scaled", "player:uuid", "player:health",
    "player:max_health", "player:hunger", "player:saturation", "player:locator_color", "player:team_color",
    "player:team_name", "player:team_displayname", "player:team_displayname_formatted", "player:biome",
    "player:biome_raw", "player:head",
    "server:tps", "server:tps_colored", "server:mspt", "server:mspt_colored", "server:time", "server:time_new",
    "server:uptime", "server:version", "server:motd", "server:mod_version", "server:mod_name", "server:brand",
    "server:mod_count", "server:mod_description", "server:name", "server:online", "server:max_players",
    "server:objective_name_top", "server:objective_score_top", "server:objective_score_player",
    "world:time", "world:time_alt", "world:day", "world:id", "world:name", "world:player_count",
    "world:mob_count_colored", "world:mob_count", "world:mob_cap", "world:weather",
];
/// What each part of a component costs that the game takes, and how many bytes of its JSON are made in the time of one
/// value.
const PART: u32 = 4;
const JSON_BYTES: usize = 64;
const NETHER: &str = "minecraft:the_nether";

pub fn is_known(id: &str) -> bool {
    KNOWN.contains(&id)
}

fn text(text: impl Into<String>) -> Option<Text> {
    Some(Text::literal(text))
}

fn colored(shown: impl Into<String>, color: &str) -> Option<Text> {
    let mut text = Text::literal(shown);
    text.style.color = Some(color.to_owned());
    Some(text)
}

/// `PlaceholderResult.invalid`.
fn invalid(why: &str) -> Option<Text> {
    let mut text = colored(format!("[{why}]"), "gray")?;
    text.style.italic = Some(true);
    Some(text)
}

fn path(id: &str) -> &str {
    id.split_once(':').map_or(id, |(_, path)| path)
}

/// What a request's placeholders are answered from.
pub struct Placeholders<'a> {
    pub host: &'a mut dyn ServerHost,
    pub state: &'a mut State,
    pub player: Option<PlayerRef>,
    /// Whether the player's level has its turn now. In another's, nothing is told of what they carry.
    pub is_in_place: bool,
    /// Whether the request cannot wait any longer.
    pub is_last: bool,
}

impl Placeholders<'_> {
    /// The value of a placeholder, as plain text or as a component in JSON, or none when it has none. `None` when a
    /// later tick is to tell.
    pub fn shown(&mut self, id: &str, argument: &str, is_json: bool) -> Option<Option<String>> {
        let has_time = self.state.budget.pay(PLACEHOLDER);
        if !has_time {
            self.state.budget.lack();
        }
        let text = has_time.then(|| self.value(id, argument)).flatten();
        let shown = text.and_then(|text| self.form(&text, is_json));
        let is_short = self.state.budget.was_short();
        (self.is_last || !is_short).then_some(shown)
    }

    fn value(&mut self, id: &str, argument: &str) -> Option<Text> {
        match id.split_once(':')? {
            ("player", id) => self.player(id, argument, self.player?),
            ("server", id) => self.server(id, argument),
            (_, id) => self.world(id, argument),
        }
    }

    fn form(&mut self, text: &Text, is_json: bool) -> Option<String> {
        let budget = &mut self.state.budget;
        if let (false, TextContent::Literal(plain), true) =
            (is_json, &text.content, text.children.is_empty())
        {
            return Some(plain.clone());
        }
        // The game takes no deeper one, and stops a mod for good that hands it over.
        text.validate_depth().ok()?;
        budget.owe(PART * parts(text));
        if !is_json {
            return self.host.text_string(text).ok();
        }
        let component = self.host.text_to_nbt(text).ok()?;
        let component = json(&component, &|key| self.host.translate(key)).to_string();
        budget.owe((component.len() / JSON_BYTES) as u32);
        Some(component)
    }
}

/// How many components `text` is made of.
fn parts(text: &Text) -> u32 {
    1 + text.children.iter().map(parts).sum::<u32>()
}

/// A component as it is saved, in the JSON form of the same. As in the original's answers, what is to be translated has
/// the server's translation too.
fn json(tag: &Tag, translate: &dyn Fn(&str) -> Option<String>) -> Value {
    const SWITCHES: [&str; 7] = [
        "bold",
        "italic",
        "underlined",
        "strikethrough",
        "obfuscated",
        "interpret",
        "hat",
    ];
    match tag {
        Tag::End => Value::Null,
        Tag::Byte(it) => (*it).into(),
        Tag::Short(it) => (*it).into(),
        Tag::Int(it) => (*it).into(),
        Tag::Long(it) => (*it).into(),
        Tag::Float(bits) => f32::from_bits(*bits).into(),
        Tag::Double(bits) => f64::from_bits(*bits).into(),
        Tag::ByteArray(it) => it.iter().map(|it| Value::from(*it as i8)).collect(),
        Tag::String(it) => it.to_string_lossy().into(),
        Tag::List(it) => it.iter().map(|it| json(it, translate)).collect(),
        Tag::IntArray(it) => it.iter().copied().map(Value::from).collect(),
        Tag::LongArray(it) => it.iter().copied().map(Value::from).collect(),
        Tag::Compound(it) => {
            let fields = it.iter().map(|(key, value)| (key.to_string_lossy(), value));
            let fields = fields.map(|(key, value)| match value {
                Tag::Byte(on) if SWITCHES.contains(&key.as_str()) => (key, (*on != 0).into()),
                value => (key, json(value, translate)),
            });
            let mut fields: serde_json::Map<String, Value> = fields.collect();
            if let Some(key) = fields
                .get("translate")
                .and_then(Value::as_str)
                .map(str::to_owned)
            {
                let known = translate(&key);
                let shown = known
                    .map(Value::from)
                    .or(fields.remove("fallback"))
                    .unwrap_or(key.into());
                fields.insert("fallback".into(), shown);
            }
            fields.into()
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn components_become_json() {
        let tag = Tag::compound([
            ("text", Tag::String("20.0".into())),
            ("color", Tag::String("green".into())),
            ("italic", Tag::Byte(1)),
            ("extra", Tag::List(vec![Tag::String("a".into())])),
        ]);
        let expected =
            serde_json::json!({ "text": "20.0", "color": "green", "italic": true, "extra": ["a"] });
        assert_eq!(json(&tag, &|_| None), expected);
    }

    #[test]
    fn what_is_to_be_translated_has_a_translation() {
        let translate = |key: &str| (key == "item.stone").then(|| "Stone".to_owned());
        let shown = |key: &str, fallback: Option<&str>| {
            let fields = [("translate", Some(key)), ("fallback", fallback)];
            let fields = fields
                .into_iter()
                .filter_map(|(name, it)| Some((name, Tag::String(it?.into()))));
            json(&Tag::compound(fields), &translate)["fallback"]
                .as_str()
                .unwrap()
                .to_owned()
        };
        assert_eq!(shown("item.stone", None), "Stone");
        assert_eq!(shown("item.stone", Some("x")), "Stone");
        assert_eq!(shown("item.other", Some("x")), "x");
        assert_eq!(shown("item.other", None), "item.other");
    }
}
