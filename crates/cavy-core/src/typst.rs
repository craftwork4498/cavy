//! Generates the Typst source of a CV, laid out like the shared template.

use std::fmt::Write;
use std::ops::Range;

use crate::letter::Letter;
use crate::markup::{one_line, string, to_typst};
use crate::model::*;

/// The design, shared by every CV.
pub const DESIGN: &str = include_str!("../template/cv.typ");

/// The layout of cover letters, which builds on [`DESIGN`].
pub const LETTER_DESIGN: &str = include_str!("../template/letter.typ");

#[derive(Clone, Debug, PartialEq)]
pub struct File {
    pub path: String,
    pub text: String,
    /// Which parts of the text came from which field of the form.
    pub fields: Vec<Field>,
}

/// A part of a file that came from a field, named by the field's id in the form.
/// Fields with paragraphs have one of these per line: `body:2` is the third.
#[derive(Clone, Debug, PartialEq)]
pub struct Field {
    pub range: Range<usize>,
    pub id: String,
}

// Fields are marked in the text as it is put together, and the marks taken out at
// the end. They can't be forged, as control characters never survive from the form.
const START: char = '\u{1}';
const TEXT: char = '\u{2}';
const END: char = '\u{3}';

fn mark(id: &str, text: &str) -> String {
    format!("{START}{id}{TEXT}{text}{END}")
}

impl File {
    fn new(path: &str, marked: &str) -> File {
        let mut text = String::with_capacity(marked.len());
        let mut fields = vec![];
        for (i, part) in marked.split(START).enumerate() {
            let Some((id, rest)) = part.split_once(TEXT).filter(|_| i > 0) else {
                text.push_str(part);
                continue;
            };
            let (inside, after) = rest.split_once(END).expect("marks are closed, and don't nest");
            fields.push(Field { range: text.len()..text.len() + inside.len(), id: id.into() });
            text.push_str(inside);
            text.push_str(after);
        }
        File { path: path.into(), text, fields }
    }
}

/// All the Typst files for a CV. The first is `main.typ`.
pub fn files(cv: &Cv) -> Vec<File> {
    let mut main = String::from("#import \"cv.typ\"\n\n#show: cv.conf.with(\n");
    details(&cv.name, &cv.contact, &mut main);
    cv.look.arguments(&mut main);
    if !blank(&cv.profile) {
        let _ = writeln!(main, "  profile: [{}],", mark("profile", &to_typst(&cv.profile)));
    }
    main.push_str(")\n");

    let mut out = vec![];
    let mut names: Vec<String> = vec![];
    for (i, section) in cv.sections.iter().enumerate().filter(|(_, s)| !s.hidden) {
        let id = format!("s{i}");
        let Some(body) = body(&section.body, &id) else { continue };
        let path = format!("content/{}.typ", unique_slug(&section.title, &mut names));
        if section.page_break {
            main.push_str("\n#pagebreak(weak: true)\n");
        }
        // A blank title still needs no heading.
        if !blank(&section.title) {
            let _ = write!(main, "\n== {}\n", mark(&format!("{id}-title"), &heading(&section.title)));
        }
        let _ = write!(main, "\n#include \"{path}\"\n");
        out.push(File::new(&path, &body));
    }
    out.insert(0, File::new("main.typ", &main));
    out.insert(1, File::new("cv.typ", DESIGN));
    out
}

/// The name and contact arguments of either design.
fn details(name: &str, contact: &[String], out: &mut String) {
    let _ = writeln!(out, "  name: {},", string(name));
    let contact = contact.iter().enumerate().map(|(i, c)| (format!("contact-{i}"), c.as_str()));
    let contact = list(contact);
    if contact != "()" {
        let _ = writeln!(out, "  contact: {contact},");
    }
}

/// A list of fields and their text on one line, without those left empty.
fn list<'a>(items: impl Iterator<Item = (String, &'a str)>) -> String {
    // The trailing comma keeps a single item a list.
    let items: String = items.filter(|(_, text)| !blank(text)).map(|(id, text)| content(&id, text) + ", ").collect();
    format!("({})", items.trim_end())
}

/// Plain text as an argument. It is content rather than a string, because Typst
/// then knows where it came from, which is how a click finds its field. The
/// design checks for `""` to see if something is missing.
fn content(id: &str, text: &str) -> String {
    let text = heading(text);
    if text.is_empty() { "\"\"".into() } else { format!("[{}]", mark(id, &text)) }
}

/// All the Typst files for a letter. The first is `main.typ`.
pub fn letter_files(letter: &Letter, today: &str) -> Vec<File> {
    let mut main = String::from("#import \"letter.typ\"\n\n#show: letter.conf.with(\n");
    details(&letter.name, &letter.contact, &mut main);
    letter.look.arguments(&mut main);
    let address = letter.address.lines().enumerate().map(|(i, line)| (format!("address:{i}"), line));
    let recipient = [("recipient".into(), letter.recipient.as_str()), ("company".into(), &letter.company)];
    let recipient = recipient.into_iter().chain(address);
    let date = if blank(&letter.date) { today } else { &letter.date };
    let _ = writeln!(main, "  recipient: {},", list(recipient));
    let _ = writeln!(main, "  date: {},", content("date", date));
    let _ = writeln!(main, "  subject: {},", content("job-title", &letter.subject()));
    let _ = writeln!(main, "  salutation: {},", content("greeting", &letter.greeting()));
    let _ = writeln!(main, "  closing: {},", content("closing", &letter.closing()));
    let _ = write!(main, ")\n\n{}", paragraphs("body", &letter.filled_body()));
    vec![File::new("main.typ", &main), File::new("letter.typ", LETTER_DESIGN), File::new("cv.typ", DESIGN)]
}

/// Paragraphs separated by empty lines. Single line breaks are kept.
fn paragraphs(id: &str, text: &str) -> String {
    let mut out = String::new();
    let mut lines: Vec<String> = vec![];
    for (i, line) in text.lines().chain([""]).enumerate() {
        if !blank(line) {
            lines.push(mark(&format!("{id}:{i}"), &to_typst(line)));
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
fn body(body: &Body, id: &str) -> Option<String> {
    let mut out = String::new();
    match body {
        Body::Employment { employers } => {
            for (j, e) in employers.iter().enumerate().filter(|(_, e)| !e.hidden) {
                employer(e, &format!("{id}-e{j}"), &mut out);
            }
        }
        Body::Entries { entries } => {
            for (j, e) in entries.iter().enumerate().filter(|(_, e)| e.shown()) {
                entry(e, &format!("{id}-e{j}"), &mut out);
            }
        }
        Body::Skills { skills, columns: count @ 1.. } => {
            for (j, s) in skills.iter().enumerate().filter(|(_, s)| !blank(&s.label) || !blank(&s.items)) {
                let _ = write!(out, "  cv.skill({})[", content(&format!("{id}-k{j}"), &s.label));
                bullets(
                    split_items(&s.items).iter().map(String::as_str).enumerate(),
                    |_| format!("{id}-k{j}-items"),
                    "    ",
                    "\n  ",
                    &mut out,
                );
                out.push_str("],\n");
            }
            if !out.is_empty() {
                out = format!("#cv.skill-columns({count},\n{out})\n");
            }
        }
        Body::Skills { skills, columns: 0 } => {
            // One paragraph per category, not a grid, so that software reading
            // the PDF keeps each label with its skills.
            for (j, s) in skills.iter().enumerate().filter(|(_, s)| !blank(&s.label) || !blank(&s.items)) {
                if !blank(&s.label) {
                    let _ = write!(out, "#strong[{}:] ", mark(&format!("{id}-k{j}"), &heading(&s.label)));
                }
                let _ = write!(out, "{}\n\n", mark(&format!("{id}-k{j}-items"), &to_typst(&s.items)));
            }
            if !out.is_empty() {
                out = format!("#show: cv.skills\n\n{}", out.trim_end());
                out.push('\n');
            }
        }
        Body::Text { text } => {
            out = paragraphs(&format!("{id}-text"), text);
            return (!out.is_empty()).then_some(out);
        }
    }
    (!out.is_empty()).then(|| format!("#import \"../cv.typ\"\n\n{out}"))
}

fn employer(e: &Employer, id: &str, out: &mut String) {
    let roles: Vec<_> = e.roles.iter().enumerate().filter(|(_, r)| r.shown()).collect();
    let company = content(&format!("{id}-company"), &e.company);
    if roles.is_empty() {
        if !blank(&e.company) {
            let _ = write!(out, "#cv.employer({company})\n\n");
        }
        return;
    }
    let _ = writeln!(out, "#cv.employer({company},");
    for (k, r) in roles {
        let id = format!("{id}-r{k}");
        let from = mark(&format!("{id}-from"), &date(&r.from));
        let _ = write!(out, "  cv.role({}, {}", content(&format!("{id}-title"), &r.title), from);
        // Without `until`, the template shows "Present".
        if blank(&r.until) {
            out.push_str(", until: none");
        } else if r.until != PRESENT {
            let _ = write!(out, ", until: {}", date(&r.until));
        }
        out.push_str(")[");
        bullets(shown(&r.bullets), |n| format!("{id}-b{n}"), "    ", "\n  ", out);
        out.push_str("],\n");
    }
    out.push_str(")\n\n");
}

fn entry(e: &Entry, id: &str, out: &mut String) {
    let title = content(&format!("{id}-title"), &e.title);
    let organisation = content(&format!("{id}-org"), &e.organisation);
    let from = mark(&format!("{id}-from"), &date(&e.from));
    let _ = write!(out, "#cv.entry({title}, {organisation}, {from}");
    if e.until == PRESENT {
        out.push_str(", current: true");
    } else if !blank(&e.until) {
        let _ = write!(out, ", until: {}", date(&e.until));
    }
    if !blank(&e.note) {
        let _ = write!(out, ", date2: {}", content(&format!("{id}-note"), &e.note));
    }
    if e.bullets.iter().any(Bullet::shown) {
        out.push_str(", desc: [");
        bullets(shown(&e.bullets), |n| format!("{id}-b{n}"), "  ", "\n", out);
        out.push(']');
    }
    out.push_str(")\n\n");
}

/// The bullets to show, with their positions in the form.
fn shown(bullets: &[Bullet]) -> impl Iterator<Item = (usize, &str)> {
    bullets.iter().enumerate().filter(|(_, b)| b.shown()).map(|(i, b)| (i, b.text.as_str()))
}

fn bullets<'a>(
    items: impl Iterator<Item = (usize, &'a str)>,
    id: impl Fn(usize) -> String,
    indent: &str,
    end: &str,
    out: &mut String,
) {
    let mut any = false;
    for (i, b) in items.filter(|(_, b)| !blank(b)) {
        let _ = write!(out, "\n{indent}- {}", mark(&id(i), &to_typst(b)));
        any = true;
    }
    if any {
        out.push_str(end);
    }
}

/// Split a list at its commas, except inside brackets: "C++, Go (chi, sqlc)".
pub(crate) fn split_items(items: &str) -> Vec<String> {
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
            r#"  cv.role([Software Engineer], cv.date(2022, 1), until: cv.date(2024, 4))[
    - Built and operated Go microservices"#
        ));
        assert!(text(&files, "content/education.typ").contains(
            r#"#cv.entry([MSc Advanced Computer Science], [University of Exampleton], cv.date(2018, 9), until: cv.date(2019, 9), date2: [Distinction])"#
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
  cv.skill([Languages])[
    - C\#
    - Go (chi, sqlc)
    - Rust
  ],
  cv.skill([Other])[],
)
"##
        );
    }

    #[test]
    fn blank_cv_has_no_sections() {
        assert_eq!(files(&Cv::blank()).len(), 2);
    }
}
