//! The patterns that Java writes times with, in English: `SimpleDateFormat`, `DateTimeFormatter`, and the
//! `DurationFormatUtils` of Commons Lang. `None` stands for a pattern that they refuse.
use std::fmt::Write;

const SECOND: i64 = 1000;
const MINUTE: i64 = 60 * SECOND;
const HOUR: i64 = 60 * MINUTE;
const DAY: i64 = 24 * HOUR;
/// The most digits a number is padded to.
const MAX_WIDTH: usize = 32;
/// The day of 1970-01-01 in the count of `g`.
const JULIAN: i64 = 40_587;
const MONTHS: [&str; 12] = [
    "January",
    "February",
    "March",
    "April",
    "May",
    "June",
    "July",
    "August",
    "September",
    "October",
    "November",
    "December",
];
const DAYS: [&str; 7] = [
    "Sunday",
    "Monday",
    "Tuesday",
    "Wednesday",
    "Thursday",
    "Friday",
    "Saturday",
];

/// A letter and how often it stands there, another sign, or quoted text.
enum Token {
    Letter(char, usize),
    Sign(char),
    Quoted(char),
}

fn tokens(pattern: &str) -> Option<Vec<Token>> {
    let mut tokens = Vec::new();
    let mut is_quoted = false;
    let mut rest = pattern.chars().peekable();
    while let Some(c) = rest.next() {
        if c == '\'' {
            if rest.next_if_eq(&'\'').is_some() {
                tokens.push(Token::Quoted('\''));
            } else {
                is_quoted = !is_quoted;
            }
        } else if is_quoted {
            tokens.push(Token::Quoted(c));
        } else if c.is_ascii_alphabetic() {
            let mut width = 1;
            while rest.next_if_eq(&c).is_some() {
                width += 1;
            }
            tokens.push(Token::Letter(c, width));
        } else {
            tokens.push(Token::Sign(c));
        }
    }
    (!is_quoted).then_some(tokens)
}

/// A time as a calendar and a clock have it.
struct Moment {
    /// The days since 1970, and the milliseconds since midnight.
    day: i64,
    clock: i64,
    year: i64,
    month: i64,
    of_month: i64,
}

impl Moment {
    /// `offset` is in minutes ahead of UTC. The date is Howard Hinnant's `civil_from_days`.
    fn new(millis: i64, offset: i64) -> Self {
        let local = millis + offset * MINUTE;
        let day = local.div_euclid(DAY);
        let z = day + 719_468;
        let era = z.div_euclid(146_097);
        let doe = z.rem_euclid(146_097);
        let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
        let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
        let mp = (5 * doy + 2) / 153;
        let month = if mp < 10 { mp + 3 } else { mp - 9 };
        Self {
            day,
            clock: local.rem_euclid(DAY),
            year: yoe + era * 400 + i64::from(month <= 2),
            month,
            of_month: doy - (153 * mp + 2) / 5 + 1,
        }
    }

    /// The days of the year that are over.
    fn of_year(&self) -> i64 {
        self.day - days_before(self.year)
    }

    /// Sunday is 0. The first day of 1970 was a Thursday.
    fn weekday(&self) -> i64 {
        (self.day + 4).rem_euclid(7)
    }

    /// The year and week as in the United States: a week begins on Sunday, and the first has the first of January.
    fn week(&self) -> (i64, i64) {
        let weekday = self.weekday();
        if self.day + 6 - weekday >= days_before(self.year + 1) {
            return (self.year + 1, 1);
        }
        (self.year, week_at(self.of_year(), weekday))
    }

    fn month_name(&self) -> &'static str {
        MONTHS[self.month as usize - 1]
    }

    fn day_name(&self) -> &'static str {
        DAYS[self.weekday() as usize]
    }

    /// The number of a letter that both formatters know.
    fn number(&self, letter: char) -> Option<i64> {
        let hour = self.clock / HOUR;
        Some(match letter {
            'D' => self.of_year() + 1,
            'd' => self.of_month,
            'F' => (self.of_month - 1) / 7 + 1,
            'w' => self.week().1,
            'W' => week_at(self.of_month - 1, self.weekday()),
            'H' => hour,
            'k' => (hour + 23) % 24 + 1,
            'K' => hour % 12,
            'h' => (hour + 11) % 12 + 1,
            'm' => self.clock / MINUTE % 60,
            's' => self.clock / SECOND % 60,
            _ => return None,
        })
    }

    fn half(&self) -> &'static str {
        if self.clock < DAY / 2 { "AM" } else { "PM" }
    }
}

/// The week of a day that `before` days of its month or year come before.
fn week_at(before: i64, weekday: i64) -> i64 {
    (before + (weekday - before).rem_euclid(7)) / 7 + 1
}

/// The days from 1970 to the first of January of `year`.
fn days_before(year: i64) -> i64 {
    let y = year - 1;
    y * 365 + y.div_euclid(4) - y.div_euclid(100) + y.div_euclid(400) - 719_162
}

fn short(name: &str) -> &str {
    &name[..3]
}

/// `SimpleDateFormat` for the time `millis` after 1970, `offset` minutes ahead of UTC.
pub fn simple_date(millis: i64, offset: i64, pattern: &str) -> Option<String> {
    let at = Moment::new(millis, offset);
    let zone = |colon: &str| {
        let sign = if offset < 0 { '-' } else { '+' };
        format!(
            "{sign}{:02}{colon}{:02}",
            offset.abs() / 60,
            offset.abs() % 60
        )
    };
    let mut text = String::new();
    for token in tokens(pattern)? {
        let (letter, width) = match token {
            Token::Letter(letter, width) => (letter, width.min(MAX_WIDTH)),
            Token::Sign(c) | Token::Quoted(c) => {
                text.push(c);
                continue;
            }
        };
        let year = if letter == 'Y' { at.week().0 } else { at.year };
        match (letter, width) {
            ('G', _) => text += "AD",
            ('y' | 'Y', 2) => write!(text, "{:02}", year.rem_euclid(100)).ok()?,
            ('y' | 'Y', _) => write!(text, "{year:0width$}").ok()?,
            ('M' | 'L', 1 | 2) => write!(text, "{:0width$}", at.month).ok()?,
            ('M' | 'L', 3) => text += short(at.month_name()),
            ('M' | 'L', _) => text += at.month_name(),
            ('E', 1..=3) => text += short(at.day_name()),
            ('E', _) => text += at.day_name(),
            ('u', _) => write!(text, "{:0width$}", (at.weekday() + 6) % 7 + 1).ok()?,
            ('a', _) => text += at.half(),
            ('S', _) => write!(text, "{:0width$}", at.clock % SECOND).ok()?,
            ('z', _) if offset == 0 => text += "UTC",
            ('z', _) => write!(text, "GMT{}", zone(":")).ok()?,
            ('Z', _) => text += &zone(""),
            ('X', 1..=3) if offset == 0 => text.push('Z'),
            ('X', 1) => text += &zone("")[..3],
            ('X', 2) => text += &zone(""),
            ('X', 3) => text += &zone(":"),
            _ => write!(text, "{:0width$}", at.number(letter)?).ok()?,
        }
    }
    Some(text)
}

/// `DateTimeFormatter.ofPattern(..)` for a `LocalDateTime`, which has no zone.
pub fn date_time(millis: i64, offset: i64, pattern: &str) -> Option<String> {
    let at = Moment::new(millis, offset);
    let nanos = at.clock % SECOND * 1_000_000;
    let mut text = String::new();
    let mut open = 0;
    for token in tokens(pattern)? {
        let (letter, width) = match token {
            Token::Letter(letter, width) => (letter, width),
            Token::Sign('[') => {
                open += 1;
                continue;
            }
            Token::Sign(']') if open > 0 => {
                open -= 1;
                continue;
            }
            Token::Sign(']' | '#' | '{' | '}') => return None,
            Token::Sign(c) | Token::Quoted(c) => {
                text.push(c);
                continue;
            }
        };
        let year = if letter == 'Y' { at.week().0 } else { at.year };
        let quarter = (at.month + 2) / 3;
        match (letter, width) {
            ('G', 1..=3) => text += "AD",
            ('G', 4) => text += "Anno Domini",
            ('G', 5) => text.push('A'),
            ('u' | 'y' | 'Y', 2) => write!(text, "{:02}", year.rem_euclid(100)).ok()?,
            ('u' | 'y' | 'Y', ..=19) => write!(text, "{year:0width$}").ok()?,
            ('M' | 'L', 1 | 2) => write!(text, "{:0width$}", at.month).ok()?,
            ('M' | 'L', 3) => text += short(at.month_name()),
            ('M' | 'L', 4) => text += at.month_name(),
            ('M' | 'L', 5) => text += &at.month_name()[..1],
            ('Q' | 'q', 1 | 2) => write!(text, "{quarter:0width$}").ok()?,
            ('Q' | 'q', 3) => write!(text, "Q{quarter}").ok()?,
            ('Q' | 'q', 4) => {
                text += ["1st quarter", "2nd quarter", "3rd quarter", "4th quarter"]
                    [quarter as usize - 1]
            }
            ('Q' | 'q', 5) => write!(text, "{quarter}").ok()?,
            ('e', 1 | 2) | ('c', 1) => write!(text, "{:0width$}", at.weekday() + 1).ok()?,
            ('E', 1..=3) | ('e' | 'c', 3) => text += short(at.day_name()),
            ('E' | 'e' | 'c', 4) => text += at.day_name(),
            ('E' | 'e' | 'c', 5) => text += &at.day_name()[..1],
            ('a', 1) => text += at.half(),
            ('S', ..=9) => text += &format!("{nanos:09}")[..width],
            ('n', ..=19) => write!(text, "{nanos:0width$}").ok()?,
            ('A', ..=19) => write!(text, "{:0width$}", at.clock).ok()?,
            ('N', ..=19) => write!(text, "{:0width$}", at.clock * 1_000_000).ok()?,
            ('g', ..=19) => write!(text, "{:0width$}", at.day + JULIAN).ok()?,
            ('W' | 'F', 1)
            | ('D', ..=3)
            | ('w' | 'd' | 'H' | 'k' | 'K' | 'h' | 'm' | 's', ..=2) => {
                write!(text, "{:0width$}", at.number(letter)?).ok()?;
            }
            _ => return None,
        }
    }
    Some(text)
}

/// `DurationFormatUtils.formatDuration(millis, pattern, true)`. A unit that the pattern leaves out goes to the next
/// smaller one; years and months are never in a duration. What is in brackets is left out when it is 0.
pub fn duration(millis: i64, pattern: &str) -> Option<String> {
    let tokens = tokens(pattern)?;
    let mut left = millis.max(0);
    let mut units = [
        ('d', DAY, 0),
        ('H', HOUR, 0),
        ('m', MINUTE, 0),
        ('s', SECOND, 0),
        ('S', 1, 0),
    ];
    for (letter, length, count) in &mut units {
        if tokens
            .iter()
            .any(|token| matches!(token, Token::Letter(of, _) if of == letter))
        {
            *count = left / *length;
            left %= *length;
        }
    }
    let mut text = String::new();
    // Where the part in brackets began, while no unit came in it, and whether it is one.
    let (mut start, mut is_optional) = (None, false);
    let (mut was_seconds, mut was_zero) = (false, false);
    for token in tokens {
        match token {
            Token::Sign(bracket @ ('[' | ']')) => {
                if is_optional == (bracket == '[') {
                    return None;
                }
                is_optional = bracket == '[';
                start = is_optional.then_some(text.len());
                was_zero &= !is_optional;
            }
            Token::Letter(letter @ ('y' | 'M' | 'd' | 'H' | 'm' | 's' | 'S'), width) => {
                let count = units
                    .iter()
                    .find(|unit| unit.0 == letter)
                    .map_or(0, |unit| unit.2);
                was_zero = count == 0;
                let least = if letter == 'S' && was_seconds { 3 } else { 1 };
                let width = width.clamp(least, MAX_WIDTH);
                if !is_optional || !was_zero {
                    write!(text, "{count:0width$}").ok()?;
                }
                was_seconds = letter == 's';
                if let Some(start) = start.take().filter(|_| was_zero) {
                    text.truncate(start);
                }
            }
            _ if is_optional && was_zero => (),
            Token::Letter(c, width) => text.extend(std::iter::repeat_n(c, width)),
            Token::Sign(c) | Token::Quoted(c) => text.push(c),
        }
    }
    (!is_optional).then_some(text)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 2024-02-29T13:05:09.007Z, a Thursday.
    const LEAP_DAY: i64 = 1_709_211_909_007;
    /// 2026-12-27T00:00:00Z, a Sunday whose week is the first of 2027.
    const LAST_WEEK: i64 = 1_798_329_600_000;

    #[test]
    fn simple_dates() {
        for (offset, pattern, expected) in [
            (0, "HH:mm:ss", "13:05:09"),
            (
                420,
                "yyyy-MM-dd'T'HH:mm:ss.SSSXXX",
                "2024-02-29T20:05:09.007+07:00",
            ),
            (
                0,
                "EEE, d MMM yy h:mm a D u z",
                "Thu, 29 Feb 24 1:05 PM 60 4 UTC",
            ),
            (
                -90,
                "EEEE MMMM Z k K X XX",
                "Thursday February -0130 11 11 -01 -0130",
            ),
            (0, "uu Y YY w W F G S X", "04 2024 24 9 5 5 AD 7 Z"),
            (0, "h 'o''clock' '' {}", "1 o'clock ' {}"),
        ] {
            assert_eq!(
                simple_date(LEAP_DAY, offset, pattern).as_deref(),
                Some(expected),
                "{pattern}"
            );
        }
        assert_eq!(
            simple_date(LAST_WEEK, 0, "yyyy Y w dd").unwrap(),
            "2026 2027 1 27"
        );
        assert_eq!(
            simple_date(-1, 0, "yyyy-MM-dd HH:mm:ss.SSS").unwrap(),
            "1969-12-31 23:59:59.999"
        );
        for pattern in ["b", "'open", "XXXX"] {
            assert_eq!(simple_date(LEAP_DAY, 0, pattern), None, "{pattern}");
        }
    }

    #[test]
    fn date_times() {
        for (pattern, expected) in [
            ("HH:mm:ss", "13:05:09"),
            ("uuuu-MM-dd'T'HH:mm:ss.SSS", "2024-02-29T13:05:09.007"),
            ("S SS n A", "0 00 7000000 47109007"),
            (
                "Q QQ QQQ QQQQ e ee eee c M MMMMM EEEEE",
                "1 01 Q1 1st quarter 5 05 Thu 5 2 F T",
            ),
            ("[HH:mm][ a]", "13:05 PM"),
            ("'[x]' yy D DDD", "[x] 24 60 060"),
        ] {
            assert_eq!(
                date_time(LEAP_DAY, 0, pattern).as_deref(),
                Some(expected),
                "{pattern}"
            );
        }
        for pattern in [
            "z", "X", "b", "{", "]", "HHH", "aa", "cc", "MMMMMM", "'open",
        ] {
            assert_eq!(date_time(LEAP_DAY, 0, pattern), None, "{pattern}");
        }
    }

    #[test]
    fn durations() {
        let millis = DAY + HOUR + MINUTE + SECOND + 5;
        for (pattern, expected) in [
            ("d 'days' HH:mm:ss.SSS", "1 days 01:01:01.005"),
            ("H:mm", "25:01"),
            ("ss.S", "90061.005"),
            ("S", "90061005"),
            ("mm S", "1501 1005"),
            ("y MM d", "0 00 1"),
            ("'it''s' H''x", "it's 25'x"),
            ("[d'd ']HH[ y'y']", "1d 01"),
            ("m/m", "1501/1501"),
        ] {
            assert_eq!(
                duration(millis, pattern).as_deref(),
                Some(expected),
                "{pattern}"
            );
        }
        assert_eq!(duration(HOUR, "[d'd ']HH:mm").unwrap(), "01:00");
        for pattern in ["'open", "[H", "H]", "[[H]]"] {
            assert_eq!(duration(1, pattern), None, "{pattern}");
        }
    }
}
