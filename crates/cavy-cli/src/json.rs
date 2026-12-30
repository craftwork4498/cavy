//! Finds the strings in a JSON file, so that problems can be reported by line, and put
//! right without changing anything else in the file.

use std::collections::HashMap;

use cavy_core::prose::Edit;

/// A string in the file.
#[derive(Debug, Default)]
pub struct Text {
    pub value: String,
    /// Where each byte of `value` came from, and where the string ends.
    at: Vec<usize>,
}

impl Text {
    /// The place in the file of a position in `value`.
    pub fn place(&self, position: usize) -> usize {
        self.at[position]
    }

    /// The same change, but to the file.
    pub fn edit(&self, edit: &Edit) -> Edit {
        let quoted = serde_json::to_string(&edit.with).expect("a string serialises");
        let with = quoted[1..quoted.len() - 1].to_owned();
        Edit { start: self.at[edit.start], end: self.at[edit.end], with }
    }
}

/// Every string in `json`, by the keys and positions that lead to it. It must be valid.
pub fn strings(json: &str) -> HashMap<Vec<String>, Text> {
    let mut reader = Reader { json, at: 0, path: vec![], found: HashMap::new() };
    reader.value();
    reader.found
}

struct Reader<'a> {
    json: &'a str,
    at: usize,
    path: Vec<String>,
    found: HashMap<Vec<String>, Text>,
}

impl Reader<'_> {
    fn peek(&mut self) -> Option<u8> {
        let rest = &self.json.as_bytes()[self.at..];
        self.at += rest.iter().take_while(|b| b.is_ascii_whitespace()).count();
        self.json.as_bytes().get(self.at).copied()
    }

    fn value(&mut self) {
        match self.peek() {
            Some(b'"') => {
                let text = self.string();
                self.found.insert(self.path.clone(), text);
            }
            Some(open @ (b'{' | b'[')) => {
                self.at += 1;
                let mut n = 0;
                while let Some(c) = self.peek() {
                    match c {
                        b'}' | b']' => {
                            self.at += 1;
                            break;
                        }
                        b',' => {
                            self.at += 1;
                            continue;
                        }
                        _ => {}
                    }
                    let key = if open == b'{' {
                        let key = self.string().value;
                        self.peek(); // To the colon.
                        self.at += 1;
                        key
                    } else {
                        n += 1;
                        (n - 1).to_string()
                    };
                    self.path.push(key);
                    self.value();
                    self.path.pop();
                }
            }
            // A number, true, false or null.
            _ => {
                let rest = &self.json.as_bytes()[self.at..];
                self.at += rest.iter().take_while(|b| !matches!(b, b',' | b'}' | b']')).count();
            }
        }
    }

    fn string(&mut self) -> Text {
        self.at += 1;
        let mut text = Text::default();
        while let Some(c) = self.json[self.at..].chars().next().filter(|c| *c != '"') {
            let start = self.at;
            let c = if c == '\\' {
                self.escape()
            } else {
                self.at += c.len_utf8();
                c
            };
            text.value.push(c);
            text.at.extend(std::iter::repeat_n(start, c.len_utf8()));
        }
        text.at.push(self.at);
        self.at += 1;
        text
    }

    /// Read an escaped character, and move past it.
    fn escape(&mut self) -> char {
        let hex = |at: usize| self.json.get(at..at + 4).and_then(|h| u16::from_str_radix(h, 16).ok());
        let letter = self.json.as_bytes().get(self.at + 1);
        if letter != Some(&b'u') {
            self.at += 2;
            return match letter {
                Some(b'n') => '\n',
                Some(b't') => '\t',
                Some(b'r') => '\r',
                Some(b'b') => '\u{8}',
                Some(b'f') => '\u{c}',
                other => other.map_or('\\', |b| char::from(*b)),
            };
        }
        // Characters beyond the first 65,536 are written as two.
        let units = [hex(self.at + 2), hex(self.at + 8)].map(Option::unwrap_or_default);
        let pair = (0xD800..0xDC00).contains(&units[0]);
        self.at += if pair { 12 } else { 6 };
        let read = char::decode_utf16(units).next();
        read.and_then(Result::ok).unwrap_or(char::REPLACEMENT_CHARACTER)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finds_strings() {
        let json =
            r#" { "a" : [ 1, "x\"y", {"b\n":"é\u00e9😀\ud83d\ude00!", "c":[]} , -2.5e3], "d":null,"e" :"\\\\end" } "#;
        let found = strings(json);
        let value: serde_json::Value = serde_json::from_str(json).unwrap();
        assert_eq!(found.len(), 3);
        for (path, text) in &found {
            assert_eq!(value.pointer(&format!("/{}", path.join("/"))).unwrap(), text.value.as_str());
            assert_eq!(text.at.len(), text.value.len() + 1);
            assert_eq!(&json[text.place(text.value.len())..][..1], "\"");
        }
    }

    #[test]
    fn edits_only_what_changed() {
        let json = r#"{"a":"caf\u00e9 \"teh\" end"}"#;
        let text = &strings(json)[&vec!["a".to_owned()]];
        let start = text.value.find("teh").unwrap();
        let mut new = json.to_owned();
        assert!(text.edit(&Edit { start, end: start + 3, with: "a \"b\"".into() }).apply(&mut new));
        assert_eq!(new, r#"{"a":"caf\u00e9 \"a \"b\"\" end"}"#.replace(r#"a "b""#, r#"a \"b\""#));
    }
}
