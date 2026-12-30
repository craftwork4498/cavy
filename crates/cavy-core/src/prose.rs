//! The parts of a document that are written in sentences, and changes to them, for
//! checking spelling and grammar. The checking itself is in `spell.rs`, which the page
//! leaves to a worker.

use serde::{Deserialize, Serialize};

use crate::letter::next_prompt;
use crate::markup;
use crate::model::{Body, Bullet, Cv, Doc};

/// Which part of a document a piece of text is.
#[derive(Clone, Debug, PartialEq)]
pub struct Spot {
    /// The field's id in the form.
    pub field: String,
    /// The keys and positions that lead to it in the saved file.
    pub path: Vec<String>,
    /// For people: "Employment, Acme, Engineer, bullet 2".
    pub place: String,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Passage {
    pub spot: Spot,
    pub text: String,
}

/// Something that looks wrong. Positions are in bytes, in the text as it was typed.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Problem {
    /// Harper's name for the rule, such as `SpellCheck`.
    pub rule: String,
    /// "spelling" or "grammar".
    pub kind: String,
    pub message: String,
    pub start: usize,
    pub end: usize,
    /// Changes that would each put it right, best first.
    pub fixes: Vec<Edit>,
    /// Whether the first of them is safe to make without asking.
    pub sure: bool,
}

impl Problem {
    /// What the marked part of `text` would become.
    pub fn after(&self, text: &str, fix: &Edit) -> String {
        [&text[self.start..fix.start], &fix.with, &text[fix.end..self.end]].concat()
    }
}

/// Replace part of a text.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Edit {
    pub start: usize,
    pub end: usize,
    pub with: String,
}

impl Edit {
    /// Returns whether it fitted.
    pub fn apply(&self, text: &mut String) -> bool {
        let fits = text.get(self.start..self.end).is_some();
        if fits {
            text.replace_range(self.start..self.end, &self.with);
        }
        fits
    }
}

pub fn passages(doc: &impl Doc) -> Vec<Passage> {
    let mut out = vec![];
    doc.clone().prose(&mut |spot, text| {
        if !text.trim().is_empty() {
            out.push(Passage { spot, text: text.clone() });
        }
    });
    out
}

/// Change the text of `field`, if it is still what was checked. Returns whether it was.
pub fn fix(doc: &mut impl Doc, field: &str, checked: &str, edit: &Edit) -> bool {
    let mut done = false;
    doc.prose(&mut |spot, text| {
        if spot.field == field && text == checked {
            done = edit.apply(text);
        }
    });
    done
}

type Visit<'a> = &'a mut dyn FnMut(Spot, &mut String);

fn show(visit: Visit, field: String, path: &str, place: &[&str], text: &mut String) {
    let place: Vec<&str> = place.iter().map(|p| p.trim()).filter(|p| !p.is_empty()).collect();
    let path = path.split('/').map(str::to_owned).collect();
    visit(Spot { field, path, place: place.join(", ") }, text);
}

fn list(visit: Visit, id: String, path: String, place: &[&str], bullets: &mut [Bullet]) {
    for (b, bullet) in bullets.iter_mut().enumerate().filter(|(_, b)| b.shown()) {
        let number = format!("bullet {}", b + 1);
        let place = [place, &[&number]].concat();
        show(visit, format!("{id}-b{b}"), &format!("{path}/bullets/{b}"), &place, &mut bullet.text);
    }
}

pub(crate) fn cv(cv: &mut Cv, visit: Visit) {
    show(visit, "profile".into(), "profile", &["Profile"], &mut cv.profile);
    for (i, section) in cv.sections.iter_mut().enumerate().filter(|(_, s)| !s.hidden) {
        let title = section.title.as_str();
        match &mut section.body {
            Body::Employment { employers } => {
                for (j, e) in employers.iter_mut().enumerate().filter(|(_, e)| !e.hidden) {
                    for (k, r) in e.roles.iter_mut().enumerate().filter(|(_, r)| !r.hidden) {
                        let path = format!("sections/{i}/employers/{j}/roles/{k}");
                        list(visit, format!("s{i}-e{j}-r{k}"), path, &[title, &e.company, &r.title], &mut r.bullets);
                    }
                }
            }
            Body::Entries { entries } => {
                for (j, e) in entries.iter_mut().enumerate().filter(|(_, e)| !e.hidden) {
                    let path = format!("sections/{i}/entries/{j}");
                    list(visit, format!("s{i}-e{j}"), path, &[title, &e.title], &mut e.bullets);
                }
            }
            Body::Text { text } => {
                show(visit, format!("s{i}-text"), &format!("sections/{i}/text"), &[title], text);
            }
            // Names of things, rather than sentences.
            Body::Skills { .. } => {}
        }
    }
}

/// What a checker should read: the text without its marks, and what to leave alone.
#[derive(Debug)]
pub struct Plain {
    chars: Vec<(usize, char)>,
    /// Ranges of `chars` with prompts still to replace, such as `[company]`.
    prompts: Vec<(usize, usize)>,
}

impl Plain {
    pub fn new(text: &str) -> Plain {
        let chars = markup::plain(text);
        let plain: String = chars.iter().map(|(_, c)| c).collect();
        let mut prompts = vec![];
        let (mut rest, mut from) = (plain.as_str(), 0);
        while let Some((before, prompt, after)) = next_prompt(rest) {
            let start = from + before.chars().count();
            from = start + prompt.chars().count();
            prompts.push((start, from));
            rest = after;
        }
        Plain { chars, prompts }
    }

    pub fn chars(&self) -> Vec<char> {
        self.chars.iter().map(|(_, c)| *c).collect()
    }

    pub fn in_prompt(&self, start: usize, end: usize) -> bool {
        // They are in order, so the first that ends after this starts is the only candidate.
        let next = self.prompts.partition_point(|(_, e)| *e <= start);
        self.prompts.get(next).is_some_and(|(s, _)| *s < end.max(start + 1))
    }

    /// Where these characters are in the text as typed.
    pub fn range(&self, start: usize, end: usize) -> (usize, usize) {
        let after = |i: usize| self.chars.get(i).map(|(at, c)| at + c.len_utf8());
        let from = match self.chars.get(start) {
            Some((at, _)) => *at,
            None => self.chars.last().map_or(0, |(at, c)| at + c.len_utf8()),
        };
        // Nothing but a place between two characters.
        if end <= start {
            let at = start.checked_sub(1).and_then(after).unwrap_or(from);
            return (at, at);
        }
        (from, after(end - 1).unwrap_or(from))
    }

    /// The smallest change that puts `with` in place of these characters. None if it
    /// would also replace a mark, such as the start of something bold.
    pub fn edit(&self, mut start: usize, mut end: usize, with: &[char]) -> Option<Edit> {
        let mut with = with;
        while start < end && with.first() == Some(&self.chars[start].1) {
            (start, with) = (start + 1, &with[1..]);
        }
        while start < end && with.last() == Some(&self.chars[end - 1].1) {
            (end, with) = (end - 1, &with[..with.len() - 1]);
        }
        let (from, to) = self.range(start, end);
        let whole = to - from == self.chars[start..end].iter().map(|(_, c)| c.len_utf8()).sum::<usize>();
        // These could become marks.
        let safe = !with.iter().any(|c| matches!(c, '*' | '[' | ']' | '\\'));
        (whole && safe).then(|| Edit { start: from, end: to, with: with.iter().collect() })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Content, Letter};

    #[test]
    fn finds_what_is_shown() {
        let mut cv = Cv::example();
        let all = passages(&cv).len();
        let Body::Employment { employers } = &mut cv.sections[0].body else { panic!() };
        employers[0].roles[0].bullets[1].hidden = true;
        employers[2].hidden = true;
        cv.sections[1].hidden = true;
        let left = passages(&cv);
        assert_eq!(left.len(), all - 1 - 2 - 2);
        let spot = &left[2].spot;
        assert_eq!(spot.field, "s0-e0-r0-b2");
        assert_eq!(spot.place, "Employment, Northwind Example Systems Ltd, Senior Software Engineer, bullet 3");
        assert!(left.iter().any(|p| p.spot.field == "profile") && left.iter().any(|p| p.spot.field == "s5-text"));
        assert_eq!(passages(&Letter::starter()).len(), 1);
    }

    #[test]
    fn paths_lead_to_the_text() {
        for doc in [Content::Cv(Cv::example()), Content::Letter(Letter::starter())] {
            let json: serde_json::Value = serde_json::from_str(&doc.to_json_pretty()).unwrap();
            for Passage { spot, text } in doc.passages() {
                let found = json.pointer(&format!("/{}", spot.path.join("/")));
                assert_eq!(found.and_then(|v| v.as_str()), Some(text.as_str()), "{spot:?}");
            }
        }
    }

    #[test]
    fn edits() {
        let chars = |s: &str| s.chars().collect::<Vec<_>>();
        for (text, wrong, right, want) in [
            ("I **recieved** it", "recieved", "received", Some("I **received** it")),
            ("é could **of** gone", "could of", "could have", Some("é could **have** gone")),
            ("the **the** end", "the the", "the", None),
            ("a [lnik](https://a.b)", "lnik", "link", Some("a [link](https://a.b)")),
            ("a\\*b cd", "cd", "ce", Some("a\\*b ce")),
            ("one two", "one", "one,", Some("one, two")),
            ("ab", "ab", "a*b", None),
        ] {
            let plain = Plain::new(text);
            let whole: String = plain.chars().iter().collect();
            let start = whole[..whole.find(wrong).unwrap()].chars().count();
            let edit = plain.edit(start, start + wrong.chars().count(), &chars(right));
            let done = edit.map(|e| {
                let mut text = text.to_owned();
                assert!(e.apply(&mut text));
                text
            });
            assert_eq!(done.as_deref(), want, "{text}");
        }
    }

    #[test]
    fn fixes_only_what_was_checked() {
        let mut cv = Cv::example();
        let text = cv.profile.clone();
        let edit = Edit { start: 0, end: 6, with: "Junior".into() };
        assert!(!fix(&mut cv, "profile", "something else", &edit));
        assert!(fix(&mut cv, "profile", &text, &edit));
        assert!(cv.profile.starts_with("Junior Software"));
        assert!(!Edit { start: 5, end: 900, with: String::new() }.apply(&mut "short".into()));
    }

    #[test]
    fn prompts_are_left_alone() {
        let plain = Plain::new("At **big** [company], [a](https://b.c) [d]");
        let text: String = plain.chars().iter().collect();
        assert_eq!(text, "At big [company], a [d]");
        assert!(plain.in_prompt(8, 10) && plain.in_prompt(20, 23));
        assert!(!plain.in_prompt(3, 6) && !plain.in_prompt(18, 19));
    }
}
