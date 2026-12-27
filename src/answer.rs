//! The answer to a request: its text with the placeholders filled in, as far as there was time so far.
use crate::budget;
use crate::placeholders;
use crate::protocol::{self, MAX_TEXT, Request};
use crate::template::{self, Piece};
use mod_api::serde_json;

const HANDSHAKE: (&str, &str) = ("%papiproxybridge_handshake%", "confirmed");
/// How many pieces are put together in the time of one value.
const PIECES: usize = 8;

pub struct Answer {
    /// The literals are as they are answered, so for a component each is one in JSON.
    pieces: Vec<Piece>,
    is_json: bool,
    /// How long the text is, and the values together.
    text_length: usize,
    length: usize,
}

impl Answer {
    pub fn new(text: &str, is_json: bool) -> Self {
        let mut pieces = template::parse(
            &text.replace(HANDSHAKE.0, HANDSHAKE.1),
            placeholders::is_known,
        );
        for piece in &mut pieces {
            if let Piece::Literal(text) = piece {
                *text = shown_as(text, is_json);
            }
        }
        Self {
            pieces,
            is_json,
            text_length: text.len(),
            length: 0,
        }
    }

    /// What it costs to make this, or a message of it.
    pub fn cost(&self) -> u32 {
        budget::bytes(self.text_length + self.length) + (self.pieces.len() / PIECES) as u32
    }

    /// Fills in what `shown` tells of a placeholder: its value, or that it has none, or `None` when it is to be asked
    /// for again. True when nothing is left to ask for.
    pub fn fill(&mut self, mut shown: impl FnMut(&str, &str) -> Option<Option<String>>) -> bool {
        let mut is_done = true;
        for piece in &mut self.pieces {
            let Piece::Tag {
                id,
                argument,
                source,
            } = piece
            else {
                continue;
            };
            // What does not fit in the end needs no more values.
            if self.length > MAX_TEXT {
                return true;
            }
            match shown(id, argument) {
                Some(value) => {
                    let value = value.unwrap_or_else(|| shown_as(source, self.is_json));
                    self.length += value.len();
                    *piece = Piece::Literal(value);
                }
                None => is_done = false,
            }
        }
        is_done
    }

    /// What there is to answer now. Placeholders that were not filled in are as they were written.
    fn text(&self) -> String {
        let pieces = self.pieces.iter().map(|piece| match piece {
            Piece::Literal(text) => text.clone(),
            Piece::Tag { source, .. } => shown_as(source, self.is_json),
        });
        match self.is_json {
            false => pieces.collect(),
            true if self.pieces.is_empty() => shown_as("", true),
            true => {
                let pieces: Vec<String> = pieces.collect();
                format!(r#"{{"text":"","extra":[{}]}}"#, pieces.join(","))
            }
        }
    }

    /// The message that answers `request` with this, or with its own text when this is too long.
    pub fn message(&self, request: &Request) -> Vec<u8> {
        let text = (self.length <= MAX_TEXT).then(|| self.text());
        text.and_then(|text| protocol::encode(request, &text))
            .unwrap_or_else(|| unchanged(request, self.is_json, MAX_TEXT))
    }
}

/// The message that answers `request` with its own text. A component that would be longer than `most` is an empty one.
pub fn unchanged(request: &Request, is_json: bool, most: usize) -> Vec<u8> {
    let fits = !is_json || json_length(&request.text) <= most;
    let text = if fits { &request.text } else { "" };
    let message = protocol::encode(request, &shown_as(text, is_json));
    // A component takes some more signs than its text.
    message
        .or_else(|| protocol::encode(request, &shown_as("", is_json)))
        .unwrap_or_default()
}

/// `text` as it is, or as a component in JSON.
fn shown_as(text: &str, is_json: bool) -> String {
    match is_json {
        true => serde_json::json!({ "text": text }).to_string(),
        false => text.to_owned(),
    }
}

/// How long `text` is at most in JSON.
fn json_length(text: &str) -> usize {
    let length = |byte| match byte {
        0..=0x1f => 6,
        b'"' | b'\\' => 2,
        _ => 1,
    };
    text.bytes().map(length).sum()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn asked(text: &str) -> Request {
        Request {
            requester: 1,
            id: 2,
            format_for: 3,
            text: text.into(),
        }
    }

    fn shown(id: &str, argument: &str) -> Option<Option<String>> {
        Some(match id {
            "player:name" => Some("Rina".into()),
            "server:tps" => Some(format!("20{argument}")),
            _ => None,
        })
    }

    /// What the proxy reads.
    fn read(message: &[u8]) -> Request {
        protocol::decode(message).unwrap()
    }

    fn answer(text: &str) -> Request {
        let mut answer = Answer::new(text, false);
        assert!(answer.fill(shown));
        read(&answer.message(&asked(text)))
    }

    #[test]
    fn an_answer_goes_back_under_the_ids_it_was_asked_with() {
        assert_eq!(
            answer("&r%player:name% %server:tps .0%"),
            asked("&rRina 20.0")
        );
    }

    #[test]
    fn a_placeholder_without_a_value_comes_back_unchanged() {
        for text in [
            "%luckperms_prefix%",
            "%server:used_ram gb%",
            "%player:health%",
            "100%",
            "",
        ] {
            assert_eq!(answer(text).text, text);
        }
    }

    #[test]
    fn the_handshake_is_confirmed() {
        assert_eq!(answer(HANDSHAKE.0).text, "confirmed");
    }

    #[test]
    fn a_component_is_json() {
        let shown = |_: &str, _: &str| Some(Some(r#"{"color":"green","text":"20.0"}"#.to_owned()));
        let mut answer = Answer::new("a \"b\" %server:tps%%x%", true);
        assert!(answer.fill(shown));
        let expected = serde_json::json!({ "text": "", "extra": [
            { "text": "a \"b\" " }, { "text": "20.0", "color": "green" }, { "text": "%x%" },
        ] });
        let read: serde_json::Value = serde_json::from_str(&answer.text()).unwrap();
        assert_eq!(read, expected);
        assert_eq!(Answer::new("", true).text(), r#"{"text":""}"#);
    }

    #[test]
    fn what_was_found_out_is_not_asked_for_again() {
        let mut answer = Answer::new("%player:name% %server:tps% %player:health%", false);
        let text = |answer: &Answer| read(&answer.message(&asked("?"))).text;
        assert!(!answer.fill(|id, argument| (id == "player:name").then(|| shown(id, argument))?));
        assert_eq!(text(&answer), "Rina %server:tps% %player:health%");
        let mut again = Vec::new();
        assert!(answer.fill(|id, argument| {
            again.push(id.to_owned());
            shown(id, argument)
        }));
        assert_eq!(again, ["server:tps", "player:health"]);
        assert_eq!(text(&answer), "Rina 20 %player:health%");
    }

    #[test]
    fn what_is_too_long_is_answered_with_what_was_asked() {
        let answer = |text: &str, is_json, value: usize| {
            let (mut answer, mut count) = (Answer::new(text, is_json), 0);
            assert!(answer.fill(|_, _| {
                count += 1;
                Some(Some("1".repeat(value)))
            }));
            (count, read(&answer.message(&asked(text))).text)
        };
        let text = "\"%player:name%%player:name%%player:name%";
        assert_eq!(answer(text, false, MAX_TEXT), (2, text.into()));
        let json = shown_as(text, true);
        assert_eq!(answer(text, true, MAX_TEXT), (2, json));
        assert_eq!(answer(&"\u{1}".repeat(20_000), true, 0).1, r#"{"text":""}"#);
        // A component is somewhat longer than its text, which alone would fit.
        assert_eq!(answer(&"a".repeat(MAX_TEXT), true, 0).1, r#"{"text":""}"#);
        assert_eq!(answer(&"a".repeat(MAX_TEXT), false, 0).1.len(), MAX_TEXT);
    }

    #[test]
    fn what_there_is_no_time_for_comes_back_as_it_is() {
        let text = |text: &str, is_json| read(&unchanged(&asked(text), is_json, 100)).text;
        assert_eq!(text("%player:name%", false), "%player:name%");
        assert_eq!(text("%player:name%", true), r#"{"text":"%player:name%"}"#);
        assert_eq!(text(&"a".repeat(101), true), r#"{"text":""}"#);
        assert_eq!(text(&"a".repeat(101), false), "a".repeat(101));
    }
}
