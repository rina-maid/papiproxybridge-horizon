# PAPIProxyBridge for Horizon

A server mod for [Horizon](https://github.com/horizon-rust/horizon) that answers the placeholder requests of
[PAPIProxyBridge](https://github.com/WiIIiam278/PAPIProxyBridge) on a Velocity proxy. With it, plugins on the proxy such
as Velocitab can show what only the server behind it knows: `%server:tps_colored%`, `%player:displayname%` and so on.

It speaks the plugin messages of PAPIProxyBridge 1.8.4 and has the placeholders of
[Text Placeholder API](https://github.com/Patbox/TextPlaceholderAPI) for Minecraft 26.4. It is built for Horizon Nightly
2026-12-25 (`0342a42`).

## Install

1. Put `papiproxybridge.hmod` into the server's `horizon-mods/` folder.
2. Add the line `mod.papiproxybridge:true` to `horizon-mods.txt`.
3. Restart the server. The proxy needs nothing new, but it has to forward its players' UUIDs, as Velocity's `modern`
   forwarding does ([how to](https://github.com/horizon-rust/horizon/blob/main/docs/hosting.md#behind-a-velocity-proxy)).

Players do not need the mod, and neither vanilla nor Horizon clients are refused because of it.

## Settings

None are needed. `config/papiproxybridge/settings.yml` is read once at the start, if it is there:

```yaml
# Ahead of UTC. A mod is not told the server's time zone, so without this %server:time% is in UTC.
utc_offset: "+07:00"
```

## Placeholders

A placeholder is written `%name%` or `%name argument%`, as in the original. One that is unknown, or whose value cannot be
had, comes back as it was written, and at once.

| Group | Placeholders |
| --- | --- |
| Player | `player:name`, `displayname` (also `display_name`), each with `_visual` and `_unformatted`; `ping`, `ping_colored`, `uuid`, `head`, `locator_color`; `health`, `max_health`, `hunger`, `saturation`; `pos_x`, `pos_y`, `pos_z`, each with `_scaled`; `facing`, `facing_axis`, `horizontal_facing`, `horizontal_facing_axis`; `biome`, `biome_raw`; `inventory_slot`, `equipment_slot`, each with `_no_rarity`; `playtime`, `statistic`, `statistic_raw`, `objective`; `team_name`, `team_color`, `team_displayname`, `team_displayname_formatted` |
| Server | `server:tps`, `tps_colored`, `mspt`, `mspt_colored`; `time`, `time_new`, `uptime`; `version`, `brand`, `name`, `motd`, `online`, `max_players`; `mod_count`, `mod_version`, `mod_name`, `mod_description`; `objective_name_top`, `objective_score_top`, `objective_score_player` |
| World | `world:id`, `name`, `time`, `time_alt`, `day`, `weather`, `player_count`; `mob_count`, `mob_count_colored`, `mob_cap` |

`%papiproxybridge_handshake%` is answered with `confirmed`, so the proxy finds this server.

### What is not as in the original

Horizon does not tell a mod everything that Java tells:

- `%server:used_ram%` and `%server:max_ram%` have no value.
- `%server:motd%` has one once the game has sent the MOTD to a joining player, or a list ping has reached this server.
- `%player:locator_color%` is the colour a player has by nature, also after `/waypoint modify`.
- `%server:time_new%` format may have all letters of Java's `DateTimeFormatter` but `B` and `p`.
- Of a dead player, the position is told to the block, `max_health` is 20, they carry nothing, and their display name and
  where they look are as they were when somebody asked last. Nobody may have asked where they look: then there is no value.
- `%server:objective_name_top%` and `%server:objective_score_top%` have no value when the names of all who have scores
  take more than 4096 bytes together, and no display names of scores.
- These two and the display names of teams have no value either with the game rule `send_command_feedback` off, and once
  there are more than 2000 names on the scoreboard or on a team that is asked for. With 10,000, Horizon takes too long to
  list them, and stops the mod the first time. After the next start the mod does not ask for them again, until somebody
  deletes the file `horizon-mod-data/papiproxybridge/listing`.
- `%world:mob_count%` and its like are counted while they are asked for, every 5 seconds or so, and less often where there
  are thousands of mobs. In a level with more than 3000 entities the very first answer may come without a value.
- In component answers `%player:displayname%` and `%player:team_displayname_formatted%` have the team's colour
  throughout, and `%player:team_displayname%` has none. Nothing has hover or click events.

And some things are meant to be other than in Java:

- `%player:team_color%` is `white`, or its argument, for who has no team or whose team has no colour. The original means
  to do that, but fails and gives nothing.
- Decimals, such as in `%player:pos_x 3%`, are at most 32. A number that is none is ignored.
- A request for a player who is not on this server comes back with its `player:` and `world:` placeholders as they were.
  The original does not answer it, and the proxy waits in vain.

The answers that Velocitab asks for are plain text, so there `tps_colored` and the like show no colour of their own:
that is so with the original too. The colours are in the answers to component requests.

The `REDIS` messenger is not supported: a Horizon mod has no sockets.

## Safety

Any player can send such requests themselves. What is told of a player only ever goes to that player. Horizon stops a mod
until the next restart when one call takes more than 100 ms or panics, so everything a request may cost has a price, and
there is a limit for each player's connection and for all together in one tick. What does not fit waits for the next
ticks, those who asked the least first. After half a second a request is answered with what there is by then.

Of one text, at most 256 `%` are looked at, and of one placeholder 512 characters. Of one connection, 64 requests may wait
at once. More come back as they were, and so do those there was no time for, but a component of more than 1024 bytes comes
back empty then.

## Build and test

It needs [rustup](https://rustup.rs) and `cargo horizon-mod` of the Horizon build named in `Cargo.toml`:

```sh
cargo install --locked --git https://github.com/horizon-rust/horizon --rev 0342a42bd8279d6d5ba4b06ef6f3271b797f5667 cargo-horizon-mod
cargo horizon-mod build --wasm   # target/horizon-mod/papiproxybridge.hmod
cargo test
```

## Credits

The messages are those of PAPIProxyBridge by William278, under the Apache License 2.0. The placeholders and their formats
are ported from Text Placeholder API by Patbox, under the GNU Lesser General Public License 3.0, which is this mod's
licence too: see `LICENSE`.
