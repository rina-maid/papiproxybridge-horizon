//! The items of `PlayerPlaceholders`. One is read at a time, and only its name is worked on. The game hands over all that
//! is in an item, which for a box full of bags full of books takes it so long that it stops the mod for good. So boxes
//! and bags are read from an armor stand, emptied there, so that the contents of a full one are not built.
use super::*;

/// The slots of `Inventory`: 36, what is worn, and the other hand. The last two are for animals.
const SLOTS: usize = 43;
const PLAYER_SLOTS: usize = 41;
/// Heavier components than this are not looked at, by `weight`: they are what is in an item, not its name.
const HEAVY: u32 = 1000;
const NAME: &str = "minecraft:custom_name";
/// But the title of a signed book is in this one.
const BOOK: &str = "minecraft:written_book_content";
/// How many letters weigh as much as another tag.
const LETTERS: usize = 256;
/// Empties what is in an item, so that reading it back from an armor stand is cheap.
const EMPTY_CONTENTS: &str =
    r#"{"type":"contents","component":"container","slot_source":{"type":"slot_range","slots":"weapon.mainhand"}}"#;
const SET_COUNT_ZERO: &str = r#"{"type":"minecraft:set_count","count":0}"#;

/// The tags of what holds items, and how the names of their kinds end, before which there may be a colour. To test for a
/// tag takes the game no time, but for anything that is in an item it looks at all that is.
const BAGS: [(&str, &str); 2] = [
    ("#minecraft:shulker_boxes", "shulker_box"),
    ("#minecraft:bundles", "bundle"),
];
#[rustfmt::skip]
const COLORS: [&str; 17] = [
    "", "white_", "orange_", "magenta_", "light_blue_", "yellow_", "lime_", "pink_", "gray_", "light_gray_", "cyan_",
    "purple_", "blue_", "brown_", "green_", "red_", "black_",
];

fn air() -> Option<Text> {
    Some(Text::translate("block.minecraft.air", Vec::new()))
}

/// How long the game takes to hand over `tag`, in the time of one value.
fn weight(tag: &Tag) -> u32 {
    let letters = |count: usize| 1 + (count / LETTERS) as u32;
    match tag {
        Tag::ByteArray(it) => letters(it.len()),
        Tag::IntArray(it) => letters(it.len()),
        Tag::LongArray(it) => letters(it.len()),
        Tag::String(it) => letters(it.0.len()),
        Tag::List(it) => 1 + it.iter().map(weight).sum::<u32>(),
        Tag::Compound(it) => 1 + it.values().map(weight).sum::<u32>(),
        _ => 1,
    }
}

/// The `Inventory` slot of `slot` as a command names it.
fn item_slot(slot: usize) -> String {
    match slot {
        36 => "armor.feet".to_owned(),
        37 => "armor.legs".to_owned(),
        38 => "armor.chest".to_owned(),
        39 => "armor.head".to_owned(),
        40 => "weapon.offhand".to_owned(),
        slot => format!("container.{slot}"),
    }
}

impl Placeholders<'_> {
    pub(super) fn inventory_slot(
        &mut self,
        player: PlayerRef,
        argument: &str,
        has_rarity: bool,
    ) -> Option<Text> {
        match argument.parse::<usize>().ok().filter(|&slot| slot < SLOTS) {
            Some(slot) => self.item(player, slot, has_rarity),
            None if argument.is_empty() => invalid("No player or invalid argument!"),
            None => invalid("Invalid argument"),
        }
    }

    pub(super) fn equipment_slot(
        &mut self,
        player: PlayerRef,
        argument: &str,
        has_rarity: bool,
    ) -> Option<Text> {
        let slot = match argument {
            "mainhand" => player.selected_slot(&*self.host)?,
            "feet" => 36,
            "legs" => 37,
            "chest" => 38,
            "head" => 39,
            "offhand" => 40,
            "body" => 41,
            "saddle" => 42,
            "" => return invalid("No player or invalid argument!"),
            _ => return invalid("Invalid argument"),
        };
        self.item(player, slot, has_rarity)
    }

    /// `GeneralUtils.getItemText` for the item in `slot`, without what is shown on hover. The dead carry nothing.
    fn item(&mut self, player: PlayerRef, slot: usize, has_rarity: bool) -> Option<Text> {
        if slot >= PLAYER_SLOTS || self.host.living(player.entity()).is_none() {
            return air();
        }
        if !self.is_in_place {
            return None;
        }
        let key = format!("{}/{slot}/{has_rarity}", player.uuid());
        let State {
            ticks,
            budget,
            items,
            ..
        } = &mut *self.state;
        if let Ok(known) = items.settled(&key, *ticks, budget) {
            return known.flatten();
        }
        let shown = match self.named(player, slot) {
            Some(Some(named)) => self.name(&named, has_rarity),
            Some(None) => air(),
            None => None,
        };
        self.state.items.keep(&key, self.state.ticks, shown.clone());
        shown
    }

    /// The item in `slot` with only what may name it, or none when the slot is empty. `None` when it cannot be told.
    fn named(&mut self, player: PlayerRef, slot: usize) -> Option<Option<ItemStack>> {
        for (tag, kind) in BAGS {
            // One that is not surely something else is not read.
            if !self.is_item(player, slot, "unless", tag) {
                // A box with a name of its own is read from an armor stand, emptied there, so that
                // the contents of a full one are not built.
                if let Some(item) = self.bag_item(player, slot) {
                    return Some(Some(item));
                }
                let mut kinds = COLORS
                    .iter()
                    .map(|color| format!("minecraft:{color}{kind}"));
                let kind = kinds.find(|kind| self.is_item(player, slot, "if", kind))?;
                let kind = self.host.item_key(&Identifier::parse(&kind).ok()?)?;
                return Some(Some(ItemStack::of(kind)));
            }
        }
        let items = player.entity().capability(self.host, &ENTITY_ITEMS, ())?;
        let Some(item) = items.resource(self.host, slot) else {
            return Some(None);
        };
        let mut named = ItemStack::of(item.item());
        let components = item.as_stack().components();
        for (id, value) in components.into_iter().flat_map(|it| it.as_nbt()) {
            let weight = weight(value);
            self.state.budget.owe(weight);
            let name = id.to_string_lossy();
            if weight < HEAVY {
                named.copy_component_from(item.as_stack(), name.trim_start_matches('!'));
            } else if name == NAME {
                return None;
            } else if let Some(book) = value.get("title").filter(|_| name == BOOK) {
                let field = |name| Some((name, value.get(name)?.clone()));
                let fields = [
                    Some(("title", book.clone())),
                    field("author"),
                    Some(("pages", Tag::List(Vec::new()))),
                ];
                let book = Tag::compound(fields.into_iter().flatten());
                let _ = named.apply_components(&[(id.clone(), book)].into());
            }
        }
        Some(Some(named))
    }

    /// Whether the item in `slot` is, or with `unless` is not, of a kind or tag. False also when nobody can tell.
    fn is_item(&mut self, player: PlayerRef, slot: usize, how: &str, kind: &str) -> bool {
        let slot = item_slot(slot);
        let who = crate::format::uuid(player.uuid());
        let command = format!("execute {how} items entity {who} {slot} {kind}");
        self.state.budget.owe(COMMAND);
        self.host
            .commands()
            .run_command_with_output(&command)
            .success
    }

    /// The item in `slot` for a bag, copied to an armor stand and emptied there, so that the contents
    /// of a full one are not built. The stand goes back with the transaction. None when it cannot be told.
    fn bag_item(&mut self, player: PlayerRef, slot: usize) -> Option<ItemStack> {
        let host = &mut *self.host;
        let level = player.level(host)?;
        let pos = player.entity().position(host)?;
        let dim = level.dimension_id();
        let who = crate::format::uuid(player.uuid());
        let slot = item_slot(slot);
        self.state.budget.owe(COMMAND * 2);
        host.transaction(|host, _| -> Result<(), Option<ItemStack>> {
            let id = host
                .summon(dim, "minecraft:armor_stand", pos, Compound::default())
                .ok_or(None)?;
            let entity = host.entity(id).ok_or(None)?;
            let stand = crate::format::uuid(entity.uuid(host).ok_or(None)?);
            let _ = host.commands().run_command(&format!(
                "execute in {dim} run item replace entity {stand} weapon.mainhand from entity {who} {slot}"
            ));
            let _ = host.commands().run_command(&format!(
                "execute in {dim} run item modify entity {stand} {EMPTY_CONTENTS} {SET_COUNT_ZERO}"
            ));
            let item = match host.living(entity) {
                Some(living) => living.equipment(host, EquipmentSlot::MainHand),
                None => None,
            };
            Err(item)
        })
        .err()
        .flatten()
    }

    fn name(&self, named: &ItemStack, has_rarity: bool) -> Option<Text> {
        let host = &*self.host;
        let own_name = named.display_name(host);
        let has_own_name = own_name.is_some();
        let name = own_name.or_else(|| host.hover_name_text(named).ok())?;
        let mut shown = Text::literal("").append(name);
        shown.style.italic = has_own_name.then_some(true);
        if has_rarity {
            let color = match ItemResource::of(named).rarity(host) {
                ItemRarity::Uncommon => "yellow",
                ItemRarity::Rare => "aqua",
                ItemRarity::Epic => crate::format::LIGHT_PURPLE,
                _ => "white",
            };
            shown.style.color = Some(color.to_owned());
        }
        Some(shown)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn letters_weigh_less_than_tags() {
        let text = |length: usize| Tag::String("a".repeat(length).as_str().into());
        assert_eq!([text(1), text(LETTERS * 3)].map(|tag| weight(&tag)), [1, 4]);
        let page = || Tag::compound([("raw", text(1))]);
        assert_eq!(weight(&Tag::List(vec![page(), page()])), 5);
    }
}
