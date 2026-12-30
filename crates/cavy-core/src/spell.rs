//! Finds spelling and grammar mistakes with [Harper](https://writewithharper.com),
//! leaving out most of what it gets wrong about CVs.

use std::collections::HashSet;

use harper_core::linting::{Lint, LintGroup, LintKind, Suggestion};
use harper_core::parsers::PlainEnglish;
use harper_core::spell::FstDictionary;
use harper_core::{Dialect, Document};

use crate::prose::{Edit, Plain, Problem};

/// Matters of taste, or wrong too often in CVs.
const FUSSY: [&str; 5] = ["DisjointPrefixes", "NoFrenchSpaces", "OrthographicConsistency", "OxfordComma", "SplitWords"];

/// Ordinary words in CVs that Harper doesn't know, in lower case.
const KNOWN: [&str; 36] = [
    "autoscaling",
    "bikepacking",
    "birdwatching",
    "bouldering",
    "cannulation",
    "cofounded",
    "config",
    "configs",
    "copyediting",
    "copywriting",
    "crossfit",
    "dockerised",
    "fullstack",
    "futsal",
    "geospatial",
    "kanban",
    "kitesurfing",
    "longboarding",
    "mixology",
    "multithreaded",
    "paddleboarding",
    "parkrun",
    "pilates",
    "powerlifting",
    "proteomics",
    "prototyped",
    "roadmapping",
    "sommelier",
    "transdisciplinary",
    "triaging",
    "upselling",
    "wakeboarding",
    "wireframed",
    "wireframes",
    "wireframing",
    "woodturning",
];

const MAX_FIXES: usize = 3;

/// The kinds of English, by name.
pub const ENGLISH: [&str; 5] = ["british", "american", "australian", "canadian", "indian"];

fn dialect(name: &str) -> Dialect {
    match name {
        "american" => Dialect::American,
        "australian" => Dialect::Australian,
        "canadian" => Dialect::Canadian,
        "indian" => Dialect::Indian,
        _ => Dialect::British,
    }
}

/// Slow to make, so keep it for as long as there is text to check.
pub struct Checker {
    rules: LintGroup,
}

impl Checker {
    /// `english` is one of [`ENGLISH`], and otherwise British.
    pub fn new(english: &str) -> Checker {
        let mut rules = LintGroup::new_curated(FstDictionary::curated(), dialect(english));
        // Those that expand short forms would have "configuration" for every "config".
        let expand: Vec<String> = rules.iter_keys().filter(|r| r.starts_with("Expand")).map(str::to_owned).collect();
        for rule in FUSSY.iter().map(|r| r.to_string()).chain(expand) {
            rules.config.set_rule_enabled(rule, false);
        }
        Checker { rules }
    }

    /// Whether there is a rule with this name.
    pub fn has_rule(&self, name: &str) -> bool {
        self.rules.contains_key(name)
    }

    /// The problems in one passage, in order and not overlapping. `words` are ones to
    /// accept, in lower case.
    pub fn check(&mut self, text: &str, words: &HashSet<String>) -> Vec<Problem> {
        let plain = Plain::new(text);
        let chars = plain.chars();
        let document = Document::new_from_chars(chars.clone().into(), &PlainEnglish, &*FstDictionary::curated());
        let found = self.rules.organized_lints(&document).into_iter();
        let mut found: Vec<(String, Lint)> = found
            .flat_map(|(rule, lints)| lints.into_iter().map(move |lint| (rule.clone(), lint)))
            .filter(|(_, lint)| lint.span.end <= chars.len() && !plain.in_prompt(lint.span.start, lint.span.end))
            .filter(|(_, lint)| !is_address(&chars, lint.span.start))
            .filter(|(_, lint)| !lint.lint_kind.is_spelling() || is_word(&chars, lint, words))
            .collect();
        found.sort_by_key(|(_, l)| (l.span.start, l.priority, l.span.end));
        let mut end = 0;
        found.retain(|(_, l)| {
            let clear = l.span.start >= end;
            if clear {
                end = l.span.end;
            }
            clear
        });
        found.into_iter().map(|(rule, lint)| problem(&plain, &chars, rule, lint)).collect()
    }
}

fn problem(plain: &Plain, chars: &[char], rule: String, lint: Lint) -> Problem {
    let (from, to) = (lint.span.start, lint.span.end);
    let wrong = &chars[from..to];
    let spelling = lint.lint_kind == LintKind::Spelling;
    let mut right: Vec<Vec<char>> = vec![];
    for suggestion in lint.suggestions {
        let new = match suggestion {
            Suggestion::ReplaceWith(new) => new,
            Suggestion::InsertAfter(new) => [wrong, &new].concat(),
            Suggestion::Remove => vec![],
        };
        if new != wrong && !right.contains(&new) {
            right.push(new);
        }
    }
    let kind = match lint.lint_kind {
        LintKind::Spelling => "spelling",
        LintKind::Enhancement
        | LintKind::Formatting
        | LintKind::Readability
        | LintKind::Redundancy
        | LintKind::Regionalism
        | LintKind::Style => "style",
        _ => "grammar",
    };
    let mut sure = right.len() == 1 && kind == "grammar";
    if spelling {
        right.sort_by_key(|r| distance(wrong, r));
        let mut close = right.iter().map(|r| distance(wrong, r));
        // A likely slip, with nothing else as close.
        sure = match (close.next(), close.next()) {
            (Some(best), next) => best <= SLIP && next.is_none_or(|n| n > best) && wrong.len() > 3,
            _ => false,
        };
    }
    let fixes: Vec<Option<Edit>> = right.iter().take(MAX_FIXES).map(|r| plain.edit(from, to, r)).collect();
    let (start, end) = plain.range(from, to);
    Problem {
        kind: kind.into(),
        message: if rule == "SpellCheck" { "Not in the dictionary".into() } else { lint.message },
        rule,
        start,
        end,
        sure: sure && matches!(fixes.first(), Some(Some(_))),
        fixes: fixes.into_iter().flatten().collect(),
    }
}

/// Whether this is part of a web or email address, or a file name.
fn is_address(chars: &[char], at: usize) -> bool {
    // Far enough, without reading a long text again for every problem in it.
    const NEAR: usize = 200;
    let before = chars[..at].iter().rev().take(NEAR).take_while(|c| !c.is_whitespace()).count();
    let after = chars[at..].iter().take(NEAR).take_while(|c| !c.is_whitespace()).count();
    let (start, end) = (at - before, at + after);
    let inside = |c: &char| matches!(c, '@' | '.' | '_');
    chars[start..end]
        .windows(3)
        .any(|w| (inside(&w[1]) && w[0].is_alphanumeric() && w[2].is_alphanumeric()) || *w == [':', '/', '/'])
}

/// Whether a word that Harper doesn't know is an ordinary one. CVs are full of names,
/// acronyms and products, and it knows few of them.
fn is_word(chars: &[char], lint: &Lint, words: &HashSet<String>) -> bool {
    let word = &chars[lint.span.start..lint.span.end];
    let lower = word.iter().collect::<String>().to_lowercase().replace('’', "'");
    let known = |w: &str| words.contains(w) || KNOWN.binary_search(&w).is_ok();
    if known(&lower) || lower.strip_suffix("'s").is_some_and(known) {
        return false;
    }
    let word = word.strip_suffix(&['.']).unwrap_or(word);
    let mixed = word.iter().skip(1).any(|c| c.is_uppercase());
    let name = word.first().is_some_and(|c| c.is_uppercase()) && !starts_sentence(&chars[..lint.span.start]);
    !(mixed || name || word.len() < 2 || word.iter().any(|c| c.is_numeric()))
}

fn starts_sentence(before: &[char]) -> bool {
    let last = before.iter().rev().find(|c| !c.is_whitespace() && !matches!(c, '"' | '“' | '\'' | '‘' | '('));
    let new_line = before.iter().rev().take_while(|c| c.is_whitespace()).any(|c| *c == '\n');
    new_line || last.is_none_or(|c| matches!(c, '.' | '!' | '?'))
}

/// The most that [`distance`] can be for a slip of the finger.
const SLIP: usize = 2;

/// How different two spellings are. The usual slips count for less: letters swapped, or
/// doubled when they shouldn't be or the other way round, or in the wrong case.
fn distance(a: &[char], b: &[char]) -> usize {
    const OTHER: usize = 3;
    // The rows for one and two letters before.
    let mut rows = vec![vec![0; b.len() + 1]; a.len() + 1];
    for i in 0..=a.len() {
        for j in 0..=b.len() {
            let doubled = |s: &[char], i: usize| if i > 1 && s[i - 1] == s[i - 2] { 1 } else { OTHER };
            let mut best = if i + j == 0 { 0 } else { usize::MAX };
            if i > 0 {
                best = best.min(rows[i - 1][j] + doubled(a, i));
            }
            if j > 0 {
                best = best.min(rows[i][j - 1] + doubled(b, j));
            }
            if i > 0 && j > 0 {
                let (x, y) = (a[i - 1], b[j - 1]);
                let change = if x == y {
                    0
                } else if x.to_lowercase().eq(y.to_lowercase()) {
                    1
                } else {
                    OTHER
                };
                best = best.min(rows[i - 1][j - 1] + change);
            }
            if i > 1 && j > 1 && a[i - 1] == b[j - 2] && a[i - 2] == b[j - 1] {
                best = best.min(rows[i - 2][j - 2] + 1);
            }
            rows[i][j] = best;
        }
    }
    rows[a.len()][b.len()]
}

#[cfg(test)]
mod tests {
    use super::*;

    /// What is wrong, and the text with the sure changes made.
    fn check(text: &str, words: &[&str]) -> (Vec<String>, String) {
        thread_local!(static CHECKER: std::cell::RefCell<Checker> = Checker::new("british").into());
        let words = words.iter().map(|w| w.to_string()).collect();
        let problems = CHECKER.with_borrow_mut(|c| c.check(text, &words));
        let mut fixed = text.to_owned();
        for p in problems.iter().rev().filter(|p| p.sure) {
            assert!(p.fixes[0].apply(&mut fixed));
        }
        (problems.iter().map(|p| text[p.start..p.end].to_owned()).collect(), fixed)
    }

    #[test]
    fn fixes_clear_mistakes() {
        for (text, want) in [
            ("Recieved an award.", "Received an award."),
            ("I am **writting** to apply.", "I am **writing** to apply."),
            ("Responsible for the the release.", "Responsible for the release."),
            ("Improved it's performance by 20%.", "Improved its performance by 20%."),
            ("I could of done better.", "I could have done better."),
            ("Developed an unique approach.", "Developed a unique approach."),
            ("Ran a kubernetes cluster.", "Ran a Kubernetes cluster."),
            ("Worked in the city center.", "Worked in the city centre."),
        ] {
            assert_eq!(check(text, &[]).1, want);
        }
    }

    #[test]
    fn leaves_guesses_to_people() {
        for (text, wrong) in [
            ("Set up keycloak for them.", "keycloak"),
            ("Set up wireshark for them.", "wireshark"),
            ("Improved the enviroment.", "enviroment"),
            ("Their was a large backlog.", "Their"),
        ] {
            assert_eq!(check(text, &[]), (vec![wrong.to_owned()], text.to_owned()));
        }
    }

    #[test]
    fn accepts_names_and_jargon() {
        for text in [
            "Moved the site from Exampleton to AWS EKS, with gRPC and k8s.",
            "J. Doe and **S. Taylor**. Best paper award.",
            "See [example.com/tidepol](https://example.com/tidepol) or mail sam@exmaple.org.",
            "Read docs/desgin.md and run pyhton.exe.",
            "Used Rust, Go and Python.",
        ] {
            assert_eq!(check(text, &[]).0, [""; 0], "{text}");
        }
        assert_eq!(check("Set up wireshark. Wireshark's logs helped.", &["wireshark"]).0, [""; 0]);
    }

    #[test]
    fn leaves_prompts_alone() {
        let body = crate::Letter::starter().body;
        assert_eq!(check(&body, &[]).0, [""; 0]);
        assert_eq!(check("I recieved [teh thing] today.", &[]).0, ["recieved"]);
    }

    #[test]
    fn the_example_is_clean() {
        let mut found = vec![];
        for passage in crate::prose::passages(&crate::Cv::example()) {
            found.extend(check(&passage.text, &[]).0);
        }
        assert_eq!(found, [""; 0]);
    }

    #[test]
    fn known_words() {
        assert!(KNOWN.is_sorted());
        assert_eq!(check("Prototyped a config for the dev repo.", &[]).0, [""; 0]);
    }

    #[test]
    fn other_kinds_of_english() {
        let none = HashSet::new();
        assert!(Checker::new("american").check("The city center.", &none).is_empty());
        assert_eq!(Checker::new("american").check("The city centre.", &none).len(), 1);
    }

    #[test]
    fn hostile_input_is_fast() {
        for unit in ["teh ", "[a] teh ", "a", "*", "a.", "\n", "the ", "é\u{301}", "\"", "1"] {
            check(&unit.repeat(2_000), &[]);
        }
    }
}
