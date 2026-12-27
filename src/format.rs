//! How Text Placeholder API, and the parts of Java and the game it uses, write numbers, directions and the like.

pub const GREEN: &str = "green";
pub const GOLD: &str = "gold";
pub const RED: &str = "red";
pub const LIGHT_PURPLE: &str = "light_purple";
/// The most decimals an argument may ask for.
const MAX_DECIMALS: usize = 32;

/// `String.format("%.<decimals>f")`: Java rounds the shortest decimal form of a number, and a half away from zero.
pub fn number(value: f64, decimals: usize) -> String {
    let shortest = value.to_string();
    let is_half = |(_, digits): (&str, &str)| digits.len() == decimals + 1 && digits.ends_with('5');
    let is_half = shortest.split_once('.').is_some_and(is_half);
    let value = if is_half {
        f64::from_bits(value.to_bits() + 1)
    } else {
        value
    };
    format!("{value:.decimals$}")
}

/// The decimals an argument asks for, or `usual` when it is none.
pub fn decimals(argument: &str, usual: usize) -> usize {
    let asked = argument.parse().ok().filter(|&asked| asked <= MAX_DECIMALS);
    asked.unwrap_or(usual)
}

/// The ticks a second of a server that aims at `rate` and takes `mspt` milliseconds a tick.
pub fn tps(rate: f32, mspt: f64) -> f64 {
    1000.0 / mspt.max(1000.0 / f64::from(rate))
}

pub fn tps_color(tps: f64) -> &'static str {
    match tps {
        tps if tps > 19.0 => GREEN,
        tps if tps > 16.0 => GOLD,
        _ => RED,
    }
}

pub fn mspt_color(mspt: f64) -> &'static str {
    match mspt {
        mspt if mspt < 45.0 => GREEN,
        mspt if mspt < 51.0 => GOLD,
        _ => RED,
    }
}

pub fn ping_color(ping: i32) -> &'static str {
    match ping {
        ..100 => GREEN,
        100..200 => GOLD,
        _ => RED,
    }
}

pub fn mob_color(count: i32, cap: i32) -> &'static str {
    let is_over = |share: f64| f64::from(count) > share * f64::from(cap);
    match () {
        () if count > cap => LIGHT_PURPLE,
        () if is_over(0.8) => RED,
        () if is_over(0.5) => GOLD,
        () => GREEN,
    }
}

/// `GeneralUtils.durationToString`.
pub fn duration(seconds: i64) -> String {
    let (s, m, h, d) = (
        seconds % 60,
        seconds / 60 % 60,
        seconds / 3600 % 24,
        seconds / 86400,
    );
    match (d, h, m, s) {
        (1.., ..) => format!("{d}d{h}h{m}m{s}s"),
        (_, 1.., ..) => format!("{h}h{m}m{s}s"),
        (_, _, 1.., _) => format!("{m}m{s}s"),
        (.., 1..) => format!("{s}s"),
        _ => "---".into(),
    }
}

/// The minutes ahead of UTC of `UTC`, `Z`, `+7`, `+0700`, `+07:00` or `GMT+07:00`.
pub fn offset(zone: &str) -> Option<i64> {
    let zone = zone.trim();
    let names = ["UTC", "GMT", "UT", "Z"];
    let rest = names
        .iter()
        .find_map(|name| zone.strip_prefix(name))
        .unwrap_or(zone);
    if rest.is_empty() {
        return (!zone.is_empty()).then_some(0);
    }
    let (sign, rest) = match rest.strip_prefix('-') {
        Some(rest) => (-1, rest),
        None => (1, rest.strip_prefix('+')?),
    };
    let without_colon = || {
        if rest.len() == 4 {
            rest.split_at_checked(2)
        } else {
            None
        }
    };
    let (hours, minutes) = rest
        .split_once(':')
        .or_else(without_colon)
        .unwrap_or((rest, "0"));
    let part = |part: &str, most: u8| part.parse::<u8>().ok().filter(|&it| it <= most);
    Some(sign * (i64::from(part(hours, 18)?) * 60 + i64::from(part(minutes, 59)?)))
}

/// The minutes ahead of UTC of a zone by name (`Asia/Bangkok`) at `now` milliseconds since 1970, from the time zone
/// database of `jiff-tzdb`. `None` for a name it does not have. Java's `ZoneId.of` is strict about case; `get` is not.
pub fn zone_offset(name: &str, now: i64) -> Option<i64> {
    let (_, data) = jiff_tzdb::get(name)?;
    let zone = jiff::tz::TimeZone::tzif(name, data).ok()?;
    let timestamp = jiff::Timestamp::from_millisecond(now).ok()?;
    Some(i64::from(zone.to_offset(timestamp).seconds()) / 60)
}

/// The hour and minute of a level's clock.
pub fn world_time(clock: i64) -> (i64, i64) {
    let minutes = (clock as f64 * 3.6 / 60.0) as i64;
    ((minutes / 60 + 6) % 24, minutes % 60)
}

/// `StatFormatter`: by the name of a custom statistic, or `None` for one of another type.
pub fn statistic(custom: Option<&str>, value: i32) -> String {
    let exact = f64::from(value);
    let unit = |units: &[(f64, &str)]| {
        let largest = units.iter().find(|(amount, _)| *amount > 0.5);
        largest.map(|(amount, unit)| format!("{amount:.2} {unit}"))
    };
    match custom.unwrap_or_default() {
        "play_time" | "total_world_time" | "time_since_death" | "time_since_rest"
        | "sneak_time" => {
            let seconds = exact / 20.0;
            let minutes = seconds / 60.0;
            let hours = minutes / 60.0;
            let days = hours / 24.0;
            unit(&[
                (days / 365.0, "y"),
                (days, "d"),
                (hours, "h"),
                (minutes, "min"),
            ])
            .unwrap_or_else(|| format!("{seconds:?} s"))
        }
        name if name.ends_with("_one_cm") => {
            let meters = exact / 100.0;
            unit(&[(meters / 1000.0, "km"), (meters, "m")]).unwrap_or_else(|| format!("{value} cm"))
        }
        name if name.starts_with("damage_") => format!("{:.2}", exact * 0.1),
        _ => grouped(value),
    }
}

/// `1234567` as `1,234,567`.
fn grouped(value: i32) -> String {
    let digits = value.unsigned_abs().to_string();
    let mut text = String::from(if value < 0 { "-" } else { "" });
    for (at, digit) in digits.chars().enumerate() {
        if at > 0 && (digits.len() - at).is_multiple_of(3) {
            text.push(',');
        }
        text.push(digit);
    }
    text
}

/// `Direction.getApproximateNearest` of the view: of equals the first in the game's order.
pub fn nearest_direction(yaw: f32, pitch: f32) -> &'static str {
    let (pitch_sin, pitch_cos) = pitch.to_radians().sin_cos();
    let (yaw_sin, yaw_cos) = (-yaw).to_radians().sin_cos();
    let [x, y, z] = [yaw_sin * pitch_cos, -pitch_sin, yaw_cos * pitch_cos];
    let directions = [
        ("down", -y),
        ("up", y),
        ("north", -z),
        ("south", z),
        ("west", -x),
        ("east", x),
    ];
    let first = ("north", f32::MIN_POSITIVE);
    directions
        .into_iter()
        .fold(first, |best, it| if it.1 > best.1 { it } else { best })
        .0
}

/// `Direction.fromYRot`.
pub fn horizontal_direction(yaw: f32) -> &'static str {
    let quarter = (f64::from(yaw) / 90.0 + 0.5).floor() as i64;
    ["south", "west", "north", "east"][quarter.rem_euclid(4) as usize]
}

pub fn axis(direction: &str) -> &'static str {
    match direction {
        "east" => "+X",
        "west" => "-X",
        "up" => "+Y",
        "down" => "-Y",
        "south" => "+Z",
        _ => "-Z",
    }
}

pub fn uuid(uuid: u128) -> String {
    let hex = format!("{uuid:032x}");
    [
        &hex[..8],
        &hex[8..12],
        &hex[12..16],
        &hex[16..20],
        &hex[20..],
    ]
    .join("-")
}

/// The locator bar's colour of who has none of their own: of `UUID.hashCode()`, at nine tenths.
pub fn locator_color(uuid: u128) -> u32 {
    let hash = (uuid >> 96) ^ (uuid >> 64) ^ (uuid >> 32) ^ uuid;
    let part = |shift: u32| (((hash >> shift & 0xff) as f32 * 0.9) as u32) << shift;
    part(16) | part(8) | part(0)
}

/// `the_nether` as `The Nether`.
pub fn title(path: &str) -> String {
    let words = path.split('_').map(|word| {
        let mut letters = word.chars();
        let first = letters.next().into_iter().flat_map(char::to_uppercase);
        first.chain(letters).collect::<String>()
    });
    words.collect::<Vec<_>>().join(" ")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn colours_change_where_the_original_changes_them() {
        assert_eq!(
            [20.0, 19.01, 19.0, 16.01, 16.0, 0.0].map(tps_color),
            [GREEN, GREEN, GOLD, GOLD, RED, RED]
        );
        assert_eq!(
            [0.0, 44.99, 45.0, 50.99, 51.0].map(mspt_color),
            [GREEN, GREEN, GOLD, GOLD, RED]
        );
        assert_eq!(
            [0, 99, 100, 199, 200].map(ping_color),
            [GREEN, GREEN, GOLD, GOLD, RED]
        );
        let mobs = [50, 51, 80, 81, 100, 101].map(|count| mob_color(count, 100));
        assert_eq!(mobs, [GREEN, GOLD, GOLD, RED, RED, LIGHT_PURPLE]);
    }

    #[test]
    fn ticks_a_second_stay_at_the_rate() {
        assert_eq!(tps(20.0, 3.0), 20.0);
        assert_eq!(tps(20.0, 100.0), 10.0);
        assert_eq!(tps(40.0, 0.0), 40.0);
    }

    #[test]
    fn numbers_round_as_java_does() {
        for (value, decimals, expected) in [
            (0.5, 0, "1"),
            (2.5, 0, "3"),
            (-2.5, 0, "-3"),
            (0.125, 2, "0.13"),
            (1.005, 2, "1.01"),
            (-39.995, 2, "-40.00"),
            (19.96, 1, "20.0"),
            (-30_000_000.0, 2, "-30000000.00"),
            (f64::NAN, 2, "NaN"),
        ] {
            assert_eq!(number(value, decimals), expected);
        }
        for (argument, expected) in [
            ("", 2),
            ("0", 0),
            ("3", 3),
            ("-1", 2),
            ("x", 2),
            ("999999999", 2),
        ] {
            assert_eq!(decimals(argument, 2), expected);
        }
    }

    #[test]
    fn durations() {
        assert_eq!(
            [0, 5, 65, 3605, 90061].map(duration),
            ["---", "5s", "1m5s", "1h0m5s", "1d1h1m1s"]
        );
    }

    #[test]
    fn zones() {
        for (zone, minutes) in [
            ("UTC", 0),
            ("Z", 0),
            ("+7", 420),
            ("+0530", 330),
            ("+07:00", 420),
            ("GMT-3:30", -210),
        ] {
            assert_eq!(offset(zone), Some(minutes), "{zone}");
        }
        for zone in [
            "",
            "Asia/Bangkok",
            "+",
            "7",
            "+99",
            "+07:60",
            "+é",
            "+ééé",
            "+é12",
        ] {
            assert_eq!(offset(zone), None, "{zone}");
        }
    }

    #[test]
    fn zones_by_name() {
        assert_eq!(zone_offset("Asia/Bangkok", 0), Some(420));
        assert_eq!(
            zone_offset("utc", 0),
            Some(0),
            "get is not strict about case"
        );
        assert_eq!(
            zone_offset("America/New_York", 0),
            Some(-300),
            "winter is EST"
        );
        assert_eq!(
            zone_offset("America/New_York", 1_719_792_000_000),
            Some(-240),
            "2024-07-01 is EDT"
        );
        assert_eq!(zone_offset("No/Such/Zone", 0), None);
    }

    #[test]
    fn directions() {
        let level = [0.0, 90.0, 180.0, -90.0, 270.0, 720.0].map(horizontal_direction);
        assert_eq!(level, ["south", "west", "north", "east", "east", "south"]);
        let near = [
            (0.0, 10.0),
            (90.0, 10.0),
            (180.0, 10.0),
            (-90.0, 10.0),
            (0.0, 90.0),
            (0.0, -90.0),
            (0.0, 45.0),
            (0.0, -45.0),
        ];
        let near = near.map(|(yaw, pitch)| nearest_direction(yaw, pitch));
        assert_eq!(
            near,
            ["south", "west", "north", "east", "down", "up", "down", "up"]
        );
        assert_eq!(["east", "down", "north"].map(axis), ["+X", "-Y", "-Z"]);
    }

    #[test]
    fn statistics() {
        assert_eq!(statistic(None, 1_234_567), "1,234,567");
        assert_eq!(statistic(None, i32::MIN), "-2,147,483,648");
        assert_eq!(statistic(Some("jump"), -100), "-100");
        assert_eq!(statistic(Some("play_time"), 70), "3.5 s");
        assert_eq!(statistic(Some("play_time"), 75_240), "1.05 h");
        assert_eq!(statistic(Some("walk_one_cm"), 12), "12 cm");
        assert_eq!(statistic(Some("walk_one_cm"), 1234), "12.34 m");
        assert_eq!(statistic(Some("damage_dealt"), 25), "2.50");
    }

    #[test]
    fn the_rest() {
        assert_eq!(
            uuid(0x0011_2233_4455_6677_8899_aabb_ccdd_eeff),
            "00112233-4455-6677-8899-aabbccddeeff"
        );
        assert_eq!(locator_color(0xff_ffff), 0xe5e5e5);
        assert_eq!(
            [0, 6000, 18_000, 24_000].map(world_time),
            [(6, 0), (12, 0), (0, 0), (6, 0)]
        );
        assert_eq!(title("the_nether"), "The Nether");
        assert_eq!(title(""), "");
    }
}
