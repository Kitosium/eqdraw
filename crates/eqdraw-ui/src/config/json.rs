//! validate settings and retain unknown entries verbatim

use std::io::{self, ErrorKind};

pub(super) enum Value {
    Text(String),
    Other,
}

pub(super) struct Entry<'a> {
    pub key: String,
    pub value: Value,
    pub raw: &'a str,
}

pub(super) fn entries(source: &str) -> io::Result<Vec<Entry<'_>>> {
    let mut input = Input(source);
    let mut entries = Vec::new();
    input.space();
    let parsed = input.object(0, |entry| entries.push(entry));
    input.space();
    if parsed.is_none() || !input.0.is_empty() {
        let offset = source.len() - input.0.len();
        return Err(io::Error::new(
            ErrorKind::InvalidData,
            format!("invalid JSON at byte {offset}"),
        ));
    }
    Ok(entries)
}

struct Input<'a>(&'a str);

impl<'a> Input<'a> {
    fn space(&mut self) {
        self.0 = self.0.trim_start_matches([' ', '\n', '\r', '\t']);
    }

    fn take(&mut self, token: &str) -> bool {
        if let Some(rest) = self.0.strip_prefix(token) {
            self.0 = rest;
            true
        } else {
            false
        }
    }

    fn object(&mut self, depth: u8, mut emit: impl FnMut(Entry<'a>)) -> Option<()> {
        self.take("{").then_some(())?;
        self.space();
        if self.take("}") {
            return Some(());
        }
        loop {
            let start = self.0;
            let key = self.string()?;
            self.space();
            self.take(":").then_some(())?;
            let value = self.value(depth + 1)?;
            emit(Entry {
                key,
                value,
                raw: &start[..start.len() - self.0.len()],
            });
            self.space();
            if self.take("}") {
                return Some(());
            }
            self.take(",").then_some(())?;
            self.space();
        }
    }

    fn value(&mut self, depth: u8) -> Option<Value> {
        if depth > 64 {
            return None;
        }
        self.space();
        match self.0.as_bytes().first()? {
            b'"' => return self.string().map(Value::Text),
            b'{' => self.object(depth, |_| {})?,
            b'[' => {
                self.take("[");
                self.space();
                if !self.take("]") {
                    loop {
                        self.value(depth + 1)?;
                        self.space();
                        if self.take("]") {
                            break;
                        }
                        self.take(",").then_some(())?;
                    }
                }
            }
            b'-' | b'0'..=b'9' => {
                self.take("-");
                if !self.take("0") {
                    self.digits()?;
                }
                if self.take(".") {
                    self.digits()?;
                }
                if self.take("e") || self.take("E") {
                    if !self.take("-") {
                        self.take("+");
                    }
                    self.digits()?;
                }
            }
            _ if self.take("true") || self.take("false") || self.take("null") => {}
            _ => return None,
        }
        Some(Value::Other)
    }

    fn digits(&mut self) -> Option<()> {
        let rest = self.0.trim_start_matches(|c: char| c.is_ascii_digit());
        if rest.len() == self.0.len() {
            return None;
        }
        self.0 = rest;
        Some(())
    }

    fn next(&mut self) -> Option<char> {
        let ch = self.0.chars().next()?;
        self.0 = &self.0[ch.len_utf8()..];
        Some(ch)
    }

    fn hex(&mut self) -> Option<u16> {
        let digits = self.0.get(..4)?;
        if !digits.bytes().all(|c| c.is_ascii_hexdigit()) {
            return None;
        }
        self.0 = &self.0[4..];
        u16::from_str_radix(digits, 16).ok()
    }

    fn string(&mut self) -> Option<String> {
        self.take("\"").then_some(())?;
        let mut text = String::new();
        loop {
            text.push(match self.next()? {
                '"' => return Some(text),
                '\\' => match self.next()? {
                    c @ ('"' | '\\' | '/') => c,
                    'b' => '\x08',
                    'f' => '\x0c',
                    'n' => '\n',
                    'r' => '\r',
                    't' => '\t',
                    'u' => {
                        let hi = self.hex()?;
                        if (0xd800..=0xdbff).contains(&hi) {
                            self.take("\\u").then_some(())?;
                            char::decode_utf16([hi, self.hex()?]).next()?.ok()?
                        } else {
                            char::from_u32(u32::from(hi))?
                        }
                    }
                    _ => return None,
                },
                '\0'..='\x1f' => return None,
                c => c,
            });
        }
    }
}
