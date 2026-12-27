//! The plugin messages of PAPIProxyBridge 1.8.4 (`OnlineUser.sendMessage`, `Request.serialize`): two longs of the
//! asking player's UUID, an unsigned short length, then the request: a short version, its own UUID, the UUID of the
//! player to format for, and the text as `DataOutput.writeUTF` has it.

const VERSION: u16 = 1;
/// What a request holds besides its text: version, two UUIDs and the text's length.
const REQUEST_HEAD: usize = 2 + 16 + 16 + 2;
/// The longest text, in encoded bytes, that fits a request, whose own length is an unsigned short.
pub const MAX_TEXT: usize = u16::MAX as usize - REQUEST_HEAD;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Request {
    pub requester: u128,
    pub id: u128,
    pub format_for: u128,
    pub text: String,
}

struct Reader<'a>(&'a [u8]);

impl<'a> Reader<'a> {
    fn bytes(&mut self, count: usize) -> Option<&'a [u8]> {
        let (taken, rest) = self.0.split_at_checked(count)?;
        self.0 = rest;
        Some(taken)
    }
    fn short(&mut self) -> Option<u16> {
        Some(u16::from_be_bytes(self.bytes(2)?.try_into().ok()?))
    }
    fn uuid(&mut self) -> Option<u128> {
        Some(u128::from_be_bytes(self.bytes(16)?.try_into().ok()?))
    }
}

/// A message's request without its text, and the bytes of that; `None` for one that is cut short or of another version. As
/// in the original, what follows a whole request is ignored.
pub fn split(message: &[u8]) -> Option<(Request, &[u8])> {
    let mut outer = Reader(message);
    let requester = outer.uuid()?;
    let length = outer.short()?;
    let mut inner = Reader(outer.bytes(length.into())?);
    if inner.short()? != VERSION {
        return None;
    }
    let request = Request {
        requester,
        id: inner.uuid()?,
        format_for: inner.uuid()?,
        text: String::new(),
    };
    let length = inner.short()?;
    Some((request, inner.bytes(length.into())?))
}

/// Reads a whole message; `None` also for one that is not text.
pub fn decode(message: &[u8]) -> Option<Request> {
    let (request, text) = split(message)?;
    let text = read_utf(text)?;
    Some(Request { text, ..request })
}

/// The message that answers `request` with `text`; `None` when it is too long for one.
pub fn encode(request: &Request, text: &str) -> Option<Vec<u8>> {
    let is_short = |length| length <= MAX_TEXT;
    let text = is_short(text.len()).then(|| write_utf(text));
    let text = text.filter(|text| is_short(text.len()))?;
    let mut message = Vec::with_capacity(16 + 2 + REQUEST_HEAD + text.len());
    message.extend(request.requester.to_be_bytes());
    message.extend(((REQUEST_HEAD + text.len()) as u16).to_be_bytes());
    message.extend(VERSION.to_be_bytes());
    message.extend(request.id.to_be_bytes());
    message.extend(request.format_for.to_be_bytes());
    message.extend((text.len() as u16).to_be_bytes());
    message.extend(text);
    Some(message)
}

/// Whether a byte of UTF-8 belongs to a character that is other in Java's modified form, where the usual text is the same.
fn is_other(byte: u8) -> bool {
    byte == 0 || byte >= 0xf0
}

/// Java's modified UTF-8: each UTF-16 unit by itself in one to three bytes, and zero in two.
fn write_utf(text: &str) -> Vec<u8> {
    if !text.bytes().any(is_other) {
        return text.as_bytes().to_vec();
    }
    let mut bytes = Vec::with_capacity(text.len());
    for unit in text.encode_utf16() {
        let low = |shift: u16| 0x80 | (unit >> shift & 0x3f) as u8;
        match unit {
            1..=0x7f => bytes.push(unit as u8),
            0 | 0x80..=0x7ff => bytes.extend([0xc0 | (unit >> 6) as u8, low(0)]),
            _ => bytes.extend([0xe0 | (unit >> 12) as u8, low(6), low(0)]),
        }
    }
    bytes
}

/// A surrogate without its partner, which Java strings may hold, becomes U+FFFD.
fn read_utf(bytes: &[u8]) -> Option<String> {
    if let (false, Ok(text)) = (bytes.iter().copied().any(is_other), str::from_utf8(bytes)) {
        return Some(text.to_owned());
    }
    let mut units = Vec::with_capacity(bytes.len());
    let mut rest = bytes.iter().map(|&byte| u16::from(byte));
    while let Some(first) = rest.next() {
        let mut next = || {
            rest.next()
                .filter(|byte| byte >> 6 == 0b10)
                .map(|byte| byte & 0x3f)
        };
        units.push(match first >> 4 {
            0..=7 => first,
            12 | 13 => (first & 0x1f) << 6 | next()?,
            14 => (first & 0x0f) << 12 | next()? << 6 | next()?,
            _ => return None,
        });
    }
    Some(String::from_utf16_lossy(&units))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn request(text: &str) -> Request {
        Request {
            requester: 0x0011_2233_4455_6677_8899_aabb_ccdd_eeff,
            id: 7,
            format_for: u128::MAX,
            text: text.into(),
        }
    }

    #[test]
    fn a_message_has_the_bytes_java_writes() {
        // By hand, from OnlineUser.sendMessage and Request.serialize.
        let mut expected = vec![0x00, 0x11, 0x22, 0x33, 0x44, 0x55, 0x66, 0x77];
        expected.extend([0x88, 0x99, 0xaa, 0xbb, 0xcc, 0xdd, 0xee, 0xff]);
        expected.extend([0, 38, 0, 1]);
        expected.extend([0; 15]);
        expected.push(7);
        expected.extend([0xff; 16]);
        expected.extend([0, 2, b'h', b'i']);
        assert_eq!(encode(&request(""), "hi").unwrap(), expected);
        assert_eq!(decode(&expected), Some(request("hi")));
    }

    #[test]
    fn text_is_modified_utf8() {
        assert_eq!(
            write_utf("\0é€"),
            [0xc0, 0x80, 0xc3, 0xa9, 0xe2, 0x82, 0xac]
        );
        assert_eq!(write_utf("😀"), [0xed, 0xa0, 0xbd, 0xed, 0xb8, 0x80]);
        for text in ["", "\0", "ผู้เล่น", "ᴛᴘs 😀 &a%x%"] {
            let request = request(text);
            assert_eq!(decode(&encode(&request, text).unwrap()), Some(request));
        }
        assert_eq!(read_utf(&[0xed, 0xa0, 0xbd]).unwrap(), "\u{fffd}");
    }

    #[test]
    fn malformed_messages_are_refused() {
        let whole = encode(&request(""), "%player:name%").unwrap();
        for length in 0..whole.len() {
            assert_eq!(decode(&whole[..length]), None, "cut at {length}");
        }
        let changed = |at: usize, to: u8| {
            let mut message = whole.clone();
            message[at] = to;
            decode(&message)
        };
        assert_eq!(changed(19, 2), None, "another version");
        assert_eq!(changed(16, 0xff), None, "a length past the end");
        assert_eq!(changed(17, 3), None, "a request that is too short");
        assert_eq!(changed(52, 0xff), None, "a text past the request");
        assert_eq!(changed(54, 0x80), None, "a stray continuation byte");
        assert_eq!(changed(54, 0xff), None, "no text");
        assert_eq!(changed(66, 0xc3), None, "a character that is cut");
        assert!(decode(&[whole.clone(), vec![1, 2, 3]].concat()).is_some());
    }

    #[test]
    fn any_bytes_are_read_without_a_panic() {
        let whole = encode(&request(""), "%player:name% é€😀").unwrap();
        for at in 0..whole.len() {
            for byte in 0..=u8::MAX {
                let mut message = whole.clone();
                message[at] = byte;
                decode(&message);
            }
        }
    }

    #[test]
    fn a_text_that_does_not_fit_is_refused() {
        assert_eq!(
            encode(&request(""), &"a".repeat(MAX_TEXT)).unwrap().len(),
            18 + 0xffff
        );
        assert_eq!(encode(&request(""), &"a".repeat(MAX_TEXT + 1)), None);
        assert_eq!(encode(&request(""), &"é".repeat(MAX_TEXT / 2 + 1)), None);
    }
}
