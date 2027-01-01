//! Advice on writing, from simple rules. Each is about something that readers of CVs
//! commonly complain of, and is easy to check without guessing. They are only ever
//! suggestions, so a rule that is often wrong doesn't belong here.

use std::collections::BTreeMap;

use crate::markup::plain;
use crate::model::{Body, Cv, Doc};
use crate::prose::passages;
use crate::{Letter, Role};

/// About two and a half lines at the usual size.
const LONG_BULLET: usize = 260;
const LONG_PROFILE: usize = 600;
const MANY_BULLETS: usize = 8;
const LONG_LETTER: usize = 450;

#[derive(Clone, Debug, PartialEq)]
pub struct Hint {
    /// The id in the form of the field it is about, unless it is about everything.
    pub field: Option<String>,
    /// For people: "Employment, Acme, Engineer, bullet 2".
    pub place: String,
    pub text: String,
}

fn about(field: String, place: String, text: impl Into<String>) -> Hint {
    Hint { field: Some(field), place, text: text.into() }
}

fn overall(text: impl Into<String>) -> Hint {
    Hint { field: None, place: String::new(), text: text.into() }
}

/// `pages` is how many it takes up, or 0 if that isn't known yet.
pub(crate) fn cv(cv: &Cv, pages: usize) -> Vec<Hint> {
    let mut out = vec![];
    if pages > 2 {
        out.push(overall(format!(
            "This is {pages} pages. Most readers expect one or two, so consider hiding older or less relevant items."
        )));
    }
    let contact: Vec<&String> = cv.contact.iter().filter(|c| !c.trim().is_empty()).collect();
    if !contact.is_empty() && !contact.iter().any(|c| c.contains('@')) {
        out.push(about("contact-0".into(), "Contact details".into(), "There is no email address."));
    }

    let (mut stopped, mut open) = (vec![], vec![]);
    for passage in passages(cv) {
        let (field, place) = (passage.spot.field, passage.spot.place);
        let text: String = plain(&passage.text).into_iter().map(|(_, c)| c).collect();
        let text = text.trim();
        let length = text.chars().count();
        if field == "profile" && length > LONG_PROFILE {
            out.push(about(field, place, "This is long for a profile. Two or three sentences are easier to take in."));
            continue;
        }
        if !field.rsplit('-').next().is_some_and(|last| last.starts_with('b')) {
            continue;
        }
        // A full stop after an address could be taken for part of it.
        let address = text.split_whitespace().last().is_some_and(|w| w.contains('/'));
        let sentence = text.split_whitespace().count() > 3 && !address;
        if sentence {
            let ends = if text.ends_with(['.', '!', '?']) { &mut stopped } else { &mut open };
            ends.push((field.clone(), place.clone()));
        }
        if length > LONG_BULLET {
            out.push(about(field, place, "This is long for a bullet. Could it be two, or lose some detail?"));
        } else if let Some(text) = weak_start(text) {
            out.push(about(field, place, text));
        }
    }
    // Either way is fine, but both together look like a slip.
    let (few, many) = if open.len() <= stopped.len() { (&open, &stopped) } else { (&stopped, &open) };
    if let Some((field, place)) = few.first().filter(|_| !many.is_empty()) {
        let (this, others) = if few == &open { ("doesn't end", "do") } else { ("ends", "don't") };
        out.push(about(
            field.clone(),
            place.clone(),
            format!("This {this} with a full stop, but most of your bullets {others}."),
        ));
    }

    for (i, section) in cv.sections.iter().enumerate().filter(|(_, s)| !s.hidden) {
        let Body::Employment { employers } = &section.body else { continue };
        for (j, e) in employers.iter().enumerate().filter(|(_, e)| !e.hidden) {
            for (k, r) in e.roles.iter().enumerate().filter(|(_, r)| r.shown()) {
                let place: Vec<&str> = [&section.title, &e.company, &r.title]
                    .into_iter()
                    .map(|p| p.trim())
                    .filter(|p| !p.is_empty())
                    .collect();
                role(r, &format!("s{i}-e{j}-r{k}"), place.join(", "), &mut out);
            }
        }
    }
    out
}

fn role(r: &Role, id: &str, place: String, out: &mut Vec<Hint>) {
    let count = r.bullets.iter().filter(|b| b.shown()).count();
    if count > MANY_BULLETS {
        let text = format!("This has {count} bullets. Your best five or six will stand out more.");
        out.push(about(format!("{id}-b0"), place, text));
    } else if r.from.trim().is_empty() && !r.title.trim().is_empty() {
        out.push(about(format!("{id}-from"), place, "This has no start date."));
    }
}

fn weak_start(text: &str) -> Option<&'static str> {
    let start: String = text.chars().take(20).collect::<String>().to_lowercase();
    if ["responsible for ", "duties included "].iter().any(|w| start.starts_with(w)) {
        return Some("Start with what you did, such as “Led” or “Built”, rather than what you were responsible for.");
    }
    if ["i ", "i'm ", "i’m ", "my "].iter().any(|w| start.starts_with(w)) {
        return Some("CVs usually leave out “I” and “my”, as it is clear who did it.");
    }
    None
}

pub(crate) fn letter(letter: &Letter, pages: usize) -> Vec<Hint> {
    let words = letter.filled_body().split_whitespace().count();
    let mut out = vec![];
    if pages > 1 {
        out.push(overall(format!("This is {pages} pages. A cover letter should fit on one.")));
    } else if words > LONG_LETTER {
        out.push(about(
            "body".into(),
            "Letter".into(),
            format!("This is {words} words. Around 300 is easier to read."),
        ));
    }
    out
}

/// Group the same advice, as someone who writes long bullets has many of them.
pub fn grouped(hints: Vec<Hint>) -> Vec<(String, Vec<Hint>)> {
    let mut order: BTreeMap<String, usize> = BTreeMap::new();
    let mut out: Vec<(String, Vec<Hint>)> = vec![];
    for hint in hints {
        let at = *order.entry(hint.text.clone()).or_insert(out.len());
        if at == out.len() {
            out.push((hint.text.clone(), vec![]));
        }
        out[at].1.push(hint);
    }
    out
}

/// See [`Hint`].
pub fn hints(doc: &impl Doc, pages: usize) -> Vec<Hint> {
    doc.hints(pages)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn with(bullets: &[&str]) -> Vec<(String, String)> {
        let mut cv = Cv::example();
        cv.sections.truncate(1);
        let Body::Employment { employers } = &mut cv.sections[0].body else { panic!() };
        employers.truncate(1);
        employers[0].roles.truncate(1);
        employers[0].roles[0].bullets = bullets.iter().copied().collect();
        hints(&cv, 1).into_iter().map(|h| (h.field.unwrap(), h.text)).collect()
    }

    #[test]
    fn has_nothing_to_say_about_the_starting_points() {
        assert_eq!(hints(&Cv::example(), 1), []);
        assert_eq!(hints(&Cv::blank(), 1), []);
        assert_eq!(hints(&Letter::starter(), 1), []);
    }

    #[test]
    fn notices_habits() {
        let long = format!("Built {}", "a thing ".repeat(40));
        let found = with(&[
            "Responsible for the whole build.",
            "I made the other thing.",
            &long,
            "Interesting work, done well.",
        ]);
        let fields: Vec<&str> = found.iter().map(|(f, _)| f.as_str()).collect();
        // The long one is also the only one without a full stop.
        assert_eq!(fields, ["s0-e0-r0-b0", "s0-e0-r0-b1", "s0-e0-r0-b2", "s0-e0-r0-b2"]);
        assert!(found[3].1.contains("doesn't end"), "{found:?}");
        assert!(
            with(&["One two three four", "One two three four.", "Five six seven eight"])[0].1.contains("ends with")
        );
        // Formatting doesn't count, nor do short ones.
        assert_eq!(with(&["Led the **whole team.**", "Python", "Made [a site.](https://a.b)"]), []);
        assert!(with(&["Led a team of nine."; 9])[0].1.contains("9 bullets"));
    }

    #[test]
    fn notices_length_and_gaps() {
        assert!(hints(&Cv::example(), 3)[0].text.contains("3 pages"));
        assert!(hints(&Letter::starter(), 2)[0].text.contains("2 pages"));
        let mut cv = Cv::example();
        cv.contact.remove(0);
        let Body::Employment { employers } = &mut cv.sections[0].body else { panic!() };
        employers[1].roles[0].from.clear();
        let fields: Vec<_> = hints(&cv, 1).into_iter().filter_map(|h| h.field).collect();
        assert_eq!(fields, ["contact-0", "s0-e1-r0-from"]);
        // Nothing hidden counts.
        cv.sections[0].hidden = true;
        assert_eq!(hints(&cv, 1).len(), 1);
    }
}
