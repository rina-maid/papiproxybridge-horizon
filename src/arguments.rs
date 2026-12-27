//! `StringArgs` and `SimpleArguments` of Text Placeholder API.

fn is_quote(c: char) -> bool {
    matches!(c, '"' | '\'' | '`')
}

/// The value of `name` among arguments such as `name:value other:'a value'`; of equal names the last counts, and one
/// without a colon has an empty value. A value in
/// brackets, which the original takes for arguments of its own, is a value like others here.
pub fn named(arguments: &str, name: &str) -> Option<String> {
    let (mut value, mut key, mut quote) = (None, None::<String>, None);
    let mut part = String::new();
    let mut rest = arguments.chars().peekable();
    loop {
        let c = rest.next();
        let next = rest.peek().copied();
        match c {
            Some(':') if quote.is_none() && key.is_none() => key = Some(std::mem::take(&mut part)),
            Some(c) if next.is_some() && (c == '\\' || next == Some(c) && is_quote(c)) => {
                part.extend(rest.next());
            }
            Some(c) if is_quote(c) && quote.is_none_or(|open| open == c) => {
                quote = if quote.is_none() { Some(c) } else { None };
            }
            Some(c) if c != ' ' || quote.is_some() => part.push(c),
            // An argument ends at a space, and the last one at the end.
            _ => {
                let given = std::mem::take(&mut part);
                match key.take() {
                    Some(key) if key == name => value = Some(unquoted(given)),
                    None if unquoted(given.clone()) == name => value = Some(String::new()),
                    _ => (),
                }
                if c.is_none() {
                    return value;
                }
            }
        }
    }
}

/// `SimpleArguments.unwrap`: without the quotes that still are around the whole.
fn unquoted(text: String) -> String {
    let first = text.chars().next().filter(|c| is_quote(*c));
    let inner = first.and_then(|quote| text.strip_prefix(quote)?.strip_suffix(quote));
    match (first, inner) {
        (Some(quote), Some(inner)) => {
            inner.replace(&quote.to_string().repeat(2), &quote.to_string())
        }
        _ => text,
    }
}

/// `SimpleArguments.bool`.
pub fn is_on(argument: &str, usual: bool) -> bool {
    match argument.to_lowercase().as_str() {
        it if it.trim().is_empty() => usual,
        it => ["true", "tru", "yes", "y", "1", "enabled", "enable", "on"].contains(&it),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn arguments_are_found_by_name() {
        for (arguments, expected) in [
            ("format:HH", Some("HH")),
            ("zone:+07:00 format:'dd/MM HH:mm' x:1", Some("dd/MM HH:mm")),
            ("x format:HH", Some("HH")),
            ("format:HH' 'mm", Some("HH mm")),
            ("format:'dd ''at'' HH'", Some("dd 'at' HH")),
            (r"format:HH\ mm", Some("HH mm")),
            ("format:a format:b", Some("b")),
            (r#"format:"'a'""#, Some("a")),
            ("format:", Some("")),
            ("format:'open x", Some("open x")),
            ("format:[HH]:mm", Some("[HH]:mm")),
            ("format:HH\\", Some("HH\\")),
            ("", None),
            ("format", Some("")),
            ("format:HH format", Some("")),
            ("zone:format", None),
        ] {
            assert_eq!(
                named(arguments, "format").as_deref(),
                expected,
                "{arguments}"
            );
        }
    }

    #[test]
    fn switches() {
        assert_eq!(
            ["", " ", "YES", "on", "no", "0", "x"].map(|it| is_on(it, true)),
            [true, true, true, true, false, false, false]
        );
        assert!(!is_on("", false));
    }
}
