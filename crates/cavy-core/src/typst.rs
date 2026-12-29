//! Generates the Typst source of a CV, laid out like the shared template.

use std::fmt::Write;

use crate::letter::Letter;
use crate::markup::{one_line, string, to_typst};
use crate::model::*;

/// The design, shared by every CV.
pub const DESIGN: &str = include_str!("../../../template/cv.typ");

/// The layout of cover letters, which builds on [`DESIGN`].
pub const LETTER_DESIGN: &str = include_str!("../../../template/letter.typ");

#[derive(Clone, Debug, PartialEq)]
pub struct File {
    pub path: String,
    pub text: String,
}

/// All the Typst files for a CV. The first is `main.typ`.
pub fn files(cv: &Cv) -> Vec<File> {
    let mut main = String::from("#import \"cv.typ\"\n\n#show: cv.conf.with(\n");
    details(&cv.name, &cv.contact, &mut main);
    if !blank(&cv.profile) {
        let _ = writeln!(main, "  profile: [{}],", to_typst(&cv.profile));
    }
    main.push_str(")\n");

    let mut out = vec![];
    let mut names: Vec<String> = vec![];
    for section in cv.sections.iter().filter(|s| !s.hidden) {
        let Some(body) = body(&section.body) else { continue };
        let path = format!("content/{}.typ", unique_slug(&section.title, &mut names));
        if section.page_break {
            main.push_str("\n#pagebreak(weak: true)\n");
        }
        // A blank title still needs no heading.
        if !blank(&section.title) {
            let _ = write!(main, "\n== {}\n", heading(&section.title));
        }
        let _ = write!(main, "\n#include \"{path}\"\n");
        out.push(File { path, text: body });
    }
    out.insert(0, File { path: "main.typ".into(), text: main });
    out.insert(1, File { path: "cv.typ".into(), text: DESIGN.into() });
    out
}

/// The name and contact arguments of either design.
fn details(name: &str, contact: &[String], out: &mut String) {
    let _ = writeln!(out, "  name: {},", string(name));
    let contact: Vec<String> = contact.iter().filter(|c| !blank(c)).cloned().collect();
    if !contact.is_empty() {
        let _ = writeln!(out, "  contact: {},", list(contact.into_iter()));
    }
}

/// A list of strings, on one line.
fn list(items: impl Iterator<Item = String>) -> String {
    // The trailing comma keeps a single item a list.
    let items: String = items.map(|i| string(&i) + ", ").collect();
    format!("({})", items.trim_end())
}

/// All the Typst files for a letter. The first is `main.typ`.
pub fn letter_files(letter: &Letter, today: &str) -> Vec<File> {
    let mut main = String::from("#import \"letter.typ\"\n\n#show: letter.conf.with(\n");
    details(&letter.name, &letter.contact, &mut main);
    let recipient = [letter.recipient.as_str(), &letter.company].into_iter().chain(letter.address.lines());
    let recipient = recipient.filter(|l| !blank(l)).map(str::to_owned);
    let date = if blank(&letter.date) { today } else { &letter.date };
    let _ = writeln!(main, "  recipient: {},", list(recipient));
    let _ = writeln!(main, "  date: {},", string(date));
    let _ = writeln!(main, "  subject: {},", string(&letter.subject()));
    let _ = writeln!(main, "  salutation: {},", string(&letter.greeting()));
    let _ = writeln!(main, "  closing: {},", string(&letter.closing()));
    let _ = write!(main, ")\n\n{}", paragraphs(&letter.filled_body()));
    let file = |path: &str, text: &str| File { path: path.into(), text: text.into() };
    vec![file("main.typ", &main), file("letter.typ", LETTER_DESIGN), file("cv.typ", DESIGN)]
}

/// Paragraphs separated by empty lines. Single line breaks are kept.
fn paragraphs(text: &str) -> String {
    let mut out = String::new();
    let mut lines: Vec<String> = vec![];
    for line in text.lines().chain([""]) {
        if !blank(line) {
            lines.push(to_typst(line));
        } else if !lines.is_empty() {
            if !out.is_empty() {
                out.push('\n');
            }
            let _ = writeln!(out, "{}", lines.join(" \\\n"));
            lines.clear();
        }
    }
    out
}

/// Titles are plain text, so any Markdown in them is shown as typed.
fn heading(title: &str) -> String {
    to_typst(&one_line(title).replace('*', "\\*").replace('[', "\\["))
}

fn blank(s: &str) -> bool {
    s.trim().is_empty()
}

/// The content file for a section, or nothing if it has nothing to show.
fn body(body: &Body) -> Option<String> {
    let mut out = String::new();
    match body {
        Body::Employment { employers } => {
            for e in employers.iter().filter(|e| !e.hidden) {
                employer(e, &mut out);
            }
        }
        Body::Entries { entries } => {
            for e in entries.iter().filter(|e| !e.hidden) {
                entry(e, &mut out);
            }
        }
        Body::Skills { skills, columns: count @ 1.. } => {
            for s in skills.iter().filter(|s| !blank(&s.label) || !blank(&s.items)) {
                let _ = write!(out, "  cv.skill({})[", string(&s.label));
                bullets(&split_items(&s.items), "    ", "\n  ", &mut out);
                out.push_str("],\n");
            }
            if !out.is_empty() {
                out = format!("#cv.skill-columns({count},\n{out})\n");
            }
        }
        Body::Skills { skills, columns: 0 } => {
            // One paragraph per category, not a grid, so that software reading
            // the PDF keeps each label with its skills.
            for s in skills.iter().filter(|s| !blank(&s.label) || !blank(&s.items)) {
                if !blank(&s.label) {
                    let _ = write!(out, "#strong[{}:] ", heading(&s.label));
                }
                let _ = write!(out, "{}\n\n", to_typst(&s.items));
            }
            if !out.is_empty() {
                out = format!("#show: cv.skills\n\n{}", out.trim_end());
                out.push('\n');
            }
        }
        Body::Text { text } => {
            out = paragraphs(text);
            return (!out.is_empty()).then_some(out);
        }
    }
    (!out.is_empty()).then(|| format!("#import \"../cv.typ\"\n\n{out}"))
}

fn employer(e: &Employer, out: &mut String) {
    let shown = |r: &&Role| !r.hidden && !(blank(&r.title) && blank(&r.from) && r.bullets.iter().all(|b| blank(b)));
    let roles: Vec<_> = e.roles.iter().filter(shown).collect();
    if roles.is_empty() {
        if !blank(&e.company) {
            let _ = write!(out, "#cv.employer({})\n\n", string(&e.company));
        }
        return;
    }
    let _ = writeln!(out, "#cv.employer({},", string(&e.company));
    for r in roles {
        let _ = write!(out, "  cv.role({}, {}", string(&r.title), date(&r.from));
        // Without `until`, the template shows "Present".
        if blank(&r.until) {
            out.push_str(", until: none");
        } else if r.until != PRESENT {
            let _ = write!(out, ", until: {}", date(&r.until));
        }
        out.push_str(")[");
        bullets(&r.bullets, "    ", "\n  ", out);
        out.push_str("],\n");
    }
    out.push_str(")\n\n");
}

fn entry(e: &Entry, out: &mut String) {
    let empty = [&e.title, &e.organisation, &e.from, &e.until, &e.note].iter().all(|s| blank(s));
    if empty && e.bullets.iter().all(|b| blank(b)) {
        return;
    }
    let _ = write!(out, "#cv.entry({}, {}, {}", string(&e.title), string(&e.organisation), date(&e.from));
    if e.until == PRESENT {
        out.push_str(", current: true");
    } else if !blank(&e.until) {
        let _ = write!(out, ", until: {}", date(&e.until));
    }
    if !blank(&e.note) {
        let _ = write!(out, ", date2: {}", string(&e.note));
    }
    if e.bullets.iter().any(|b| !blank(b)) {
        out.push_str(", desc: [");
        bullets(&e.bullets, "  ", "\n", out);
        out.push(']');
    }
    out.push_str(")\n\n");
}

fn bullets(items: &[String], indent: &str, end: &str, out: &mut String) {
    let mut any = false;
    for b in items.iter().filter(|b| !blank(b)) {
        let _ = write!(out, "\n{indent}- {}", to_typst(b));
        any = true;
    }
    if any {
        out.push_str(end);
    }
}

/// Split a list at its commas, except inside brackets: "C++, Go (chi, sqlc)".
fn split_items(items: &str) -> Vec<String> {
    let mut out = vec![String::new()];
    let mut depth = 0u32;
    for c in items.chars() {
        match c {
            '(' | '[' => depth += 1,
            ')' | ']' => depth = depth.saturating_sub(1),
            ',' if depth == 0 => {
                out.push(String::new());
                continue;
            }
            _ => {}
        }
        out.last_mut().expect("never empty").push(c);
    }
    out
}

fn date(s: &str) -> String {
    match parse_month(s.trim()) {
        Some((y, m)) => format!("cv.date({y}, {m})"),
        None => string(s),
    }
}

/// A short file name for a section title, different from those in `used`.
fn unique_slug(title: &str, used: &mut Vec<String>) -> String {
    let words: Vec<String> = title
        .to_lowercase()
        .split(|c: char| !c.is_ascii_alphanumeric())
        .filter(|w| !w.is_empty())
        .map(str::to_owned)
        .collect();
    let base: String = if words.is_empty() { "section".into() } else { words.join("-").chars().take(40).collect() };
    let mut slug = base.clone();
    let mut n = 2;
    while used.contains(&slug) {
        slug = format!("{base}-{n}");
        n += 1;
    }
    used.push(slug.clone());
    slug
}

#[cfg(test)]
mod tests {
    use super::*;

    fn text<'a>(files: &'a [File], path: &str) -> &'a str {
        &files.iter().find(|f| f.path == path).unwrap_or_else(|| panic!("no {path}")).text
    }

    #[test]
    fn example_reads_like_the_template() {
        let files = files(&Cv::example());
        let paths: Vec<_> = files.iter().map(|f| f.path.as_str()).collect();
        assert_eq!(
            paths,
            [
                "main.typ",
                "cv.typ",
                "content/employment.typ",
                "content/projects.typ",
                "content/publications-talks.typ",
                "content/education.typ",
                "content/skills.typ",
                "content/interests.typ"
            ]
        );
        assert!(text(&files, "content/employment.typ").contains(
            r#"  cv.role("Software Engineer", cv.date(2022, 1), until: cv.date(2024, 4))[
    - Built and operated Go microservices"#
        ));
        assert!(text(&files, "content/education.typ").contains(
            r#"#cv.entry("MSc Advanced Computer Science", "University of Exampleton", cv.date(2018, 9), until: cv.date(2019, 9), date2: "Distinction")"#
        ));
    }

    #[test]
    fn hides_and_breaks() {
        let mut cv = Cv::example();
        cv.sections[0].hidden = true;
        cv.sections[2].page_break = true;
        cv.sections[3].title = "Projects".into();
        let files = files(&cv);
        let main = text(&files, "main.typ");
        assert!(!main.contains("Employment"));
        assert!(main.contains("#pagebreak(weak: true)\n\n== Publications & Talks"));
        assert!(main.contains("content/projects-2.typ"));
    }

    #[test]
    fn skills_in_columns() {
        let skill = |label: &str, items: &str| Skill { label: label.into(), items: items.into() };
        let skills = vec![skill("Languages", "C#, Go (chi, sqlc),, Rust"), skill("", ""), skill("Other", "")];
        let section =
            Section { title: "Skills".into(), body: Body::Skills { skills, columns: 2 }, ..Default::default() };
        let files = files(&Cv { sections: vec![section], ..Cv::blank() });
        assert_eq!(
            text(&files, "content/skills.typ"),
            r##"#import "../cv.typ"

#cv.skill-columns(2,
  cv.skill("Languages")[
    - C\#
    - Go (chi, sqlc)
    - Rust
  ],
  cv.skill("Other")[],
)
"##
        );
    }

    #[test]
    fn blank_cv_has_no_sections() {
        assert_eq!(files(&Cv::blank()).len(), 2);
    }
}
