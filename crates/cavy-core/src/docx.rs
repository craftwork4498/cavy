//! Word export, for people who must send an editable file.
//!
//! This is a separate, simpler layout: Typst can't write Word files. It uses real
//! headings, lists and tab stops and no tables, so that it is easy to edit and
//! software that reads CVs can follow it.

use std::fmt::Write as _;
use std::io::{Cursor, Write as _};

use zip::{CompressionMethod, ZipWriter, write::SimpleFileOptions};

use crate::letter::Letter;
use crate::look::{Layout, Look, hex};
use crate::markup::{Inline, one_line, parse};
use crate::model::*;

const CONTENT_TYPES: &str = r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types"><Default Extension="rels" ContentType="application/vnd.openxmlformats-package.relationships+xml"/><Default Extension="xml" ContentType="application/xml"/><Override PartName="/word/document.xml" ContentType="application/vnd.openxmlformats-officedocument.wordprocessingml.document.main+xml"/><Override PartName="/word/styles.xml" ContentType="application/vnd.openxmlformats-officedocument.wordprocessingml.styles+xml"/><Override PartName="/word/numbering.xml" ContentType="application/vnd.openxmlformats-officedocument.wordprocessingml.numbering+xml"/><Override PartName="/docProps/core.xml" ContentType="application/vnd.openxmlformats-package.core-properties+xml"/></Types>"#;

const RELS: &str = r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/officeDocument" Target="word/document.xml"/><Relationship Id="rId2" Type="http://schemas.openxmlformats.org/package/2006/relationships/metadata/core-properties" Target="docProps/core.xml"/></Relationships>"#;

const STYLES: &str = include_str!("docx/styles.xml");
const NUMBERING: &str = include_str!("docx/numbering.xml");

/// A4, in twentieths of a point.
const PAGE_WIDTH: u32 = 11906;

fn page(look: &Look) -> String {
    let m = twentieths(look.margin);
    format!(
        r#"<w:sectPr><w:pgSz w:w="{PAGE_WIDTH}" w:h="16838"/><w:pgMar w:top="{m}" w:right="{m}" w:bottom="{m}" w:left="{m}" w:header="567" w:footer="567" w:gutter="0"/></w:sectPr>"#
    )
}

fn twentieths(mm: u8) -> u32 {
    u32::from(mm) * 1440 * 10 / 254
}

/// The size of the main text in `styles.xml`, in points.
const STYLES_SIZE: f64 = 10.0;

/// `styles.xml` is for the usual look apart from the size, so put in what differs. A band of colour would need
/// a table or a picture, so there the name is only coloured.
fn styles(look: &Look) -> String {
    let scale = |half_points: u32| (f64::from(half_points) * look.size / STYLES_SIZE).round();
    let mut out = String::with_capacity(STYLES.len() + 200);
    for (i, part) in STYLES.split(r#"w:val=""#).enumerate() {
        let sized = out.ends_with("<w:sz ") || out.ends_with("<w:szCs ");
        if i > 0 {
            out.push_str(r#"w:val=""#);
        }
        match part.split_once('"').and_then(|(n, rest)| Some((n.parse().ok()?, rest))) {
            Some((n, rest)) if sized => {
                let _ = write!(out, "{}\"{rest}", scale(n));
            }
            _ => out.push_str(part),
        }
    }
    // Each heading's dates end at the right margin.
    let right = PAGE_WIDTH - 2 * twentieths(look.margin);
    out = out.replace(r#"w:pos="9866""#, &format!(r#"w:pos="{right}""#)).replace("Calibri", look.font.in_word());
    for style in ["Title", "Heading1"] {
        let Some(at) = out.find(&format!(r#"w:styleId="{style}""#)) else { continue };
        if let (Some(ink), Some(size)) = (look.ink(), out[at..].find("<w:sz ")) {
            out.insert_str(at + size, &format!(r#"<w:color w:val="{}"/>"#, &hex(ink)[1..]));
        }
    }
    if look.layout == Layout::Centred {
        for style in ["Title", "Subtitle"] {
            let Some(at) = out.find(&format!(r#"w:styleId="{style}""#)) else { continue };
            if let Some(end) = out[at..].find("</w:pPr>") {
                out.insert_str(at + end, r#"<w:jc w:val="center"/>"#);
            }
        }
    }
    out
}

pub fn cv(cv: &Cv) -> Vec<u8> {
    let mut out = Body::default();
    out.header(&cv.name, &cv.contact);
    if !blank(&cv.profile) {
        out.paragraph("Profile", |p| p.rich(&cv.profile));
    }
    for section in cv.sections.iter().filter(|s| !s.hidden) {
        // As in the Typst version, a section with nothing to show has no heading.
        let mut body = Body { links: std::mem::take(&mut out.links), ..Body::default() };
        section_body(&section.body, &mut body);
        out.links = std::mem::take(&mut body.links);
        if body.xml.is_empty() {
            continue;
        }
        out.new_page = section.page_break;
        if blank(&section.title) {
            if out.new_page {
                out.paragraph("Normal", |_| {});
            }
        } else {
            out.paragraph("Heading1", |p| p.text(&section.title, ""));
        }
        out.xml.push_str(&body.xml);
    }
    out.finish(&cv.name, "CV", &cv.look)
}

pub fn letter(letter: &Letter, today: &str) -> Vec<u8> {
    let mut out = Body::default();
    out.header(&letter.name, &letter.contact);
    out.paragraph("Date", |p| p.text(if blank(&letter.date) { today } else { &letter.date }, ""));
    let recipient = [letter.recipient.as_str(), &letter.company].into_iter().chain(letter.address.lines());
    let recipient: Vec<&str> = recipient.filter(|l| !blank(l)).collect();
    if !recipient.is_empty() {
        out.paragraph("Normal", |p| p.lines(&recipient, |p, line| p.text(line, "")));
    }
    let subject = letter.subject();
    if !blank(&subject) {
        out.paragraph("Normal", |p| p.text(&subject, "<w:b/>"));
    }
    out.paragraph("Normal", |p| p.text(&letter.greeting(), ""));
    out.paragraphs(&letter.filled_body());
    out.paragraph("Closing", |p| p.text(&letter.closing(), ""));
    out.paragraph("Signature", |p| p.text(&letter.name, "<w:b/>"));
    out.finish(&letter.name, "Cover Letter", &letter.look)
}

fn section_body(body: &crate::model::Body, out: &mut Body) {
    use crate::model::Body as B;
    match body {
        B::Employment { employers } => employers.iter().filter(|e| !e.hidden).for_each(|e| employer(e, out)),
        B::Entries { entries } => entries.iter().filter(|e| e.shown()).for_each(|e| {
            let dates = joined(&[&dates(&e.from, &e.until), &e.note], ", ");
            out.alone = !e.bullets.iter().any(Bullet::shown);
            out.title_row("Heading2", &e.title, &e.organisation, &dates);
            out.bullets(&e.bullets);
        }),
        // Always a line each, whatever the CV's own layout: columns would need a
        // table, which software that reads CVs can mix up.
        B::Skills { skills, .. } => {
            for s in skills.iter().filter(|s| !blank(&s.label) || !blank(&s.items)) {
                out.paragraph("Skills", |p| {
                    if !blank(&s.label) {
                        p.text(&format!("{}:", one_line(&s.label)), "<w:b/>");
                        p.text(" ", "");
                    }
                    p.rich(&s.items);
                });
            }
        }
        B::Text { text } => out.paragraphs(text),
    }
}

fn employer(e: &Employer, out: &mut Body) {
    let roles: Vec<&Role> = e.roles.iter().filter(|r| r.shown()).collect();
    match roles[..] {
        [] if blank(&e.company) => {}
        [] => {
            out.alone = true;
            out.title_row("Heading2", "", &e.company, "");
        }
        [r] => {
            out.alone = !r.bullets.iter().any(Bullet::shown);
            out.title_row("Heading2", &r.title, &e.company, &dates(&r.from, &r.until));
            out.bullets(&r.bullets);
        }
        [first, .., last] => {
            out.title_row("Heading2", "", &e.company, &dates(&last.from, &first.until));
            for r in roles {
                out.alone = !r.bullets.iter().any(Bullet::shown);
                out.title_row("Heading3", &r.title, "", &dates(&r.from, &r.until));
                out.bullets(&r.bullets);
            }
        }
    }
}

pub(crate) fn dates(from: &str, until: &str) -> String {
    joined(&[&date(from), &date(until)], " – ")
}

fn date(s: &str) -> String {
    const MONTHS: [&str; 12] = ["Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec"];
    match parse_month(s.trim()) {
        Some((year, month)) => format!("{} {year}", MONTHS[usize::from(month) - 1]),
        None if s == PRESENT => "Present".into(),
        None => one_line(s),
    }
}

fn joined(parts: &[&str], with: &str) -> String {
    parts.iter().filter(|p| !blank(p)).copied().collect::<Vec<_>>().join(with)
}

/// The document as it is written: paragraphs, and the links they refer to.
#[derive(Default)]
struct Body {
    xml: String,
    links: Vec<String>,
    /// The next paragraph starts a page.
    new_page: bool,
    /// The next paragraph is a heading with nothing under it. Headings stay on the
    /// page of what follows, which would tie a list of these to the next section.
    alone: bool,
}

impl Body {
    fn paragraph(&mut self, style: &str, content: impl FnOnce(&mut Self)) {
        let _ = write!(self.xml, r#"<w:p><w:pPr><w:pStyle w:val="{style}"/>"#);
        if std::mem::take(&mut self.alone) {
            self.xml.push_str(r#"<w:keepNext w:val="0"/>"#);
        }
        if std::mem::take(&mut self.new_page) {
            self.xml.push_str("<w:pageBreakBefore/>");
        }
        self.xml.push_str("</w:pPr>");
        content(self);
        self.xml.push_str("</w:p>\n");
    }

    /// Literal text. `format` is what goes in its run properties.
    fn text(&mut self, text: &str, format: &str) {
        let text = if text == " " { text.into() } else { one_line(text) };
        self.run(&text, format);
    }

    fn run(&mut self, text: &str, format: &str) {
        self.xml.push_str("<w:r>");
        if !format.is_empty() {
            let _ = write!(self.xml, "<w:rPr>{format}</w:rPr>");
        }
        let _ = write!(self.xml, r#"<w:t xml:space="preserve">{}</w:t></w:r>"#, escape(text));
    }

    /// Text that may have bold, italic and links.
    fn rich(&mut self, text: &str) {
        self.inlines(&parse(&one_line(text)), "", false, false);
    }

    fn inlines(&mut self, nodes: &[Inline], style: &str, bold: bool, italic: bool) {
        for node in nodes {
            match node {
                Inline::Text(t) => {
                    let format = [style, if bold { "<w:b/>" } else { "" }, if italic { "<w:i/>" } else { "" }];
                    self.run(t, &format.concat());
                }
                Inline::Strong(inner) => self.inlines(inner, style, true, italic),
                Inline::Emph(inner) => self.inlines(inner, style, bold, true),
                Inline::Link(url, inner) => {
                    self.links.push(link_target(url));
                    let _ = write!(self.xml, r#"<w:hyperlink r:id="link{}">"#, self.links.len());
                    self.inlines(inner, r#"<w:rStyle w:val="Hyperlink"/>"#, bold, italic);
                    self.xml.push_str("</w:hyperlink>");
                }
            }
        }
    }

    fn lines(&mut self, lines: &[&str], each: impl Fn(&mut Self, &str)) {
        for (i, line) in lines.iter().enumerate() {
            if i > 0 {
                self.xml.push_str("<w:r><w:br/></w:r>");
            }
            each(self, line);
        }
    }

    /// Paragraphs separated by empty lines. Single line breaks are kept.
    fn paragraphs(&mut self, text: &str) {
        let lines: Vec<&str> = text.lines().collect();
        for lines in lines.split(|l| blank(l)).filter(|p| !p.is_empty()) {
            self.paragraph("Normal", |p| p.lines(lines, |p, line| p.rich(line)));
        }
    }

    fn header(&mut self, name: &str, contact: &[String]) {
        self.paragraph("Title", |p| p.text(name, ""));
        let contact: Vec<String> = contact.iter().map(|c| one_line(c)).filter(|c| !c.is_empty()).collect();
        if !contact.is_empty() {
            self.paragraph("Subtitle", |p| p.text(&contact.join(" / "), ""));
        }
    }

    /// A bold title and plain organisation, or a bold organisation alone, with the
    /// dates at the right margin.
    fn title_row(&mut self, style: &str, title: &str, organisation: &str, dates: &str) {
        const PLAIN: &str = r#"<w:b w:val="0"/>"#;
        self.paragraph(style, |p| {
            match (blank(title), blank(organisation)) {
                (true, true) => {}
                (true, false) => p.text(organisation, ""),
                (false, true) => p.text(title, ""),
                (false, false) => {
                    p.text(title, "");
                    p.text(&format!(", {}", one_line(organisation)), PLAIN);
                }
            }
            if !blank(dates) {
                p.xml.push_str("<w:r><w:tab/></w:r>");
                p.text(dates, &format!("{PLAIN}<w:i/>"));
            }
        });
    }

    fn bullets(&mut self, items: &[Bullet]) {
        for b in items.iter().filter(|b| b.shown()) {
            self.paragraph("ListBullet", |p| p.rich(&b.text));
        }
    }

    fn finish(self, name: &str, kind: &str, look: &Look) -> Vec<u8> {
        let document = format!(
            r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<w:document xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships"><w:body>
{}{}</w:body></w:document>"#,
            self.xml,
            page(look)
        );
        let mut rels = String::from(
            r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/styles" Target="styles.xml"/><Relationship Id="rId2" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/numbering" Target="numbering.xml"/>"#,
        );
        for (i, url) in self.links.iter().enumerate() {
            let _ = write!(
                rels,
                r#"<Relationship Id="link{}" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/hyperlink" Target="{}" TargetMode="External"/>"#,
                i + 1,
                escape(url)
            );
        }
        rels.push_str("</Relationships>");
        let name = escape(&one_line(name));
        let title = if name.is_empty() { kind.to_owned() } else { format!("{name} – {kind}") };
        let core = format!(
            r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<cp:coreProperties xmlns:cp="http://schemas.openxmlformats.org/package/2006/metadata/core-properties" xmlns:dc="http://purl.org/dc/elements/1.1/"><dc:title>{title}</dc:title><dc:creator>{name}</dc:creator></cp:coreProperties>"#
        );
        let mut zip = ZipWriter::new(Cursor::new(Vec::new()));
        for (path, text) in [
            // First, as some programs use it to recognise the file.
            ("[Content_Types].xml", CONTENT_TYPES),
            ("_rels/.rels", RELS),
            ("docProps/core.xml", &core),
            ("word/document.xml", &document),
            ("word/styles.xml", &styles(look)),
            ("word/numbering.xml", NUMBERING),
            ("word/_rels/document.xml.rels", &rels),
        ] {
            let options = SimpleFileOptions::default().compression_method(CompressionMethod::Stored);
            zip.start_file(path, options).expect("paths are short and unique");
            zip.write_all(text.as_bytes()).expect("writing to memory");
        }
        zip.finish().expect("writing to memory").into_inner()
    }
}

fn escape(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for c in text.chars() {
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            // XML has no way to write these.
            '\u{fffe}' | '\u{ffff}' => {}
            c if c.is_control() => {}
            c => out.push(c),
        }
    }
    out
}

/// A link that Word will accept: it calls the whole file damaged if one has
/// characters that don't belong in a URL.
fn link_target(url: &str) -> String {
    let mut out = String::with_capacity(url.len());
    let bytes = url.as_bytes();
    for (i, &b) in bytes.iter().enumerate() {
        let escaped = b == b'%' && bytes.get(i + 1..i + 3).is_some_and(|h| h.iter().all(u8::is_ascii_hexdigit));
        if b.is_ascii_alphanumeric() || b"-._~:/?#@!$&'()*+,;=".contains(&b) || escaped {
            out.push(b.into());
        } else {
            let _ = write!(out, "%{b:02X}");
        }
    }
    out
}

fn blank(s: &str) -> bool {
    s.trim().is_empty()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Read;

    fn part(docx: &[u8], path: &str) -> String {
        let mut zip = zip::ZipArchive::new(Cursor::new(docx)).unwrap();
        let mut text = String::new();
        zip.by_name(path).unwrap().read_to_string(&mut text).unwrap();
        text
    }

    /// Each paragraph as its style and text, with tabs and line breaks.
    fn read(docx: &[u8]) -> Vec<(String, String)> {
        let xml = part(docx, "word/document.xml");
        let doc = roxmltree::Document::parse(&xml).unwrap();
        roxmltree::Document::parse(&part(docx, "word/_rels/document.xml.rels")).unwrap();
        roxmltree::Document::parse(&part(docx, "docProps/core.xml")).unwrap();
        let paragraphs = doc.descendants().filter(|n| n.has_tag_name((W, "p")));
        let text = |n: roxmltree::Node| match n.tag_name().name() {
            "t" => n.text().unwrap_or_default().to_owned(),
            "tab" => "\t".into(),
            "br" => "\n".into(),
            _ => String::new(),
        };
        paragraphs
            .map(|p| {
                let style = p.descendants().find(|n| n.has_tag_name((W, "pStyle"))).unwrap();
                (style.attribute((W, "val")).unwrap().to_owned(), p.descendants().map(text).collect())
            })
            .collect()
    }

    const W: &str = "http://schemas.openxmlformats.org/wordprocessingml/2006/main";

    #[test]
    fn cv_has_everything_in_order() {
        let mut example = Cv::example();
        example.sections[1].hidden = true;
        example.sections[2].page_break = true;
        let crate::model::Body::Employment { employers } = &mut example.sections[0].body else { panic!() };
        employers[0].roles[0].bullets[0].hidden = true;
        let docx = cv(&example);
        let got = read(&docx);
        let has = |style: &str, text: &str| {
            assert!(got.iter().any(|(s, t)| s == style && t == text), "no {style} {text:?} in {got:#?}");
        };
        assert_eq!(got[0], ("Title".into(), "Sam Taylor".into()));
        assert!(!got.iter().any(|(_, t)| t.starts_with("Lead a team")));
        assert_eq!(got[1].1, "sam.taylor@example.com / +44 7700 900123 / Exampleton, England");
        has("Heading2", "Northwind Example Systems Ltd\tJan 2022 – Present");
        has("Heading3", "Senior Software Engineer\tApr 2024 – Present");
        has("Heading2", "Research Software Engineer, University of Exampleton\tOct 2019 – Dec 2021");
        has("Heading2", "MSc Advanced Computer Science, University of Exampleton\tSep 2018 – Sep 2019, Distinction");
        has("ListBullet", "J. Doe and S. Taylor. Best paper award.");
        has("Skills", "Languages: Rust, Go, Python, C++, TypeScript, SQL");
        let headings: Vec<_> = got.iter().filter(|(s, _)| s == "Heading1").map(|(_, t)| t.as_str()).collect();
        assert_eq!(headings, ["Employment", "Publications & Talks", "Education", "Skills", "Interests"]);
        let xml = part(&docx, "word/document.xml");
        assert_eq!(xml.matches("pageBreakBefore").count(), 1);
        // The two degrees have no bullets.
        assert_eq!(xml.matches(r#"<w:keepNext w:val="0"/>"#).count(), 2);
    }

    #[test]
    fn letters() {
        let l = Letter {
            name: "Ada Example".into(),
            company: "Acme & Co".into(),
            job_title: "Engineer".into(),
            recipient: "Ms Jane Smith".into(),
            address: "1 Road\n\nTown".into(),
            body: "The [job title] role.\n\nTwo,\n*three*.".into(),
            ..Letter::starter()
        };
        let got: Vec<String> = read(&letter(&l, "29 December 2026")).into_iter().map(|(_, t)| t).collect();
        let want = [
            "Ada Example",
            "29 December 2026",
            "Ms Jane Smith\nAcme & Co\n1 Road\nTown",
            "Application for Engineer",
            "Dear Ms Smith,",
            "The Engineer role.",
            "Two,\nthree.",
            "Yours sincerely,",
            "Ada Example",
        ];
        assert_eq!(got, want);
    }

    #[test]
    fn odd_text_and_links_make_valid_files() {
        let odd = "<w:p> & \"q\" 'a' ]]> \u{0}\u{1}\u{b}\u{fffe}\u{ffff} é 🙂 \u{85}x";
        let link = "[a](https://e.com/<é>?a=1&b=\"2\"|{x}%zz%20[y])";
        let entry = Entry { title: odd.into(), bullets: [odd, link].into_iter().collect(), ..Default::default() };
        let section = Section {
            title: odd.into(),
            body: crate::model::Body::Entries { entries: vec![entry] },
            ..Default::default()
        };
        let docx = cv(&Cv { name: odd.into(), contact: vec![odd.into()], sections: vec![section], ..Cv::blank() });
        let got = read(&docx);
        // The spaces around the words that were dropped are still there.
        assert_eq!(got[0].1, "<w:p> & \"q\" 'a' ]]>   é 🙂 x");
        assert_eq!(got.last().unwrap().1, "a");
        let rels = part(&docx, "word/_rels/document.xml.rels");
        assert!(
            rels.contains(r#"Target="https://e.com/%3C%C3%A9%3E?a=1&amp;b=%222%22%7C%7Bx%7D%25zz%20%5By%5D""#),
            "{rels}"
        );
        for empty in [Cv::blank(), Cv { sections: vec![], ..Cv::blank() }] {
            read(&cv(&empty));
        }
        read(&letter(&Letter { body: String::new(), ..Letter::starter() }, ""));
    }

    #[test]
    fn follows_the_look() {
        let usual = part(&cv(&Cv::example()), "word/styles.xml");
        assert!(usual.contains(r#"<w:sz w:val="21"/>"#) && usual.contains("Calibri"));
        assert_eq!(styles(&Look { size: STYLES_SIZE, ..Look::default() }), STYLES);
        let look = Look {
            layout: Layout::Centred,
            font: crate::look::Font::Libertinus,
            size: 11.0,
            margin: 13,
            accent: Some([0x1f, 0x4e, 0x79]),
        };
        let docx = cv(&Cv { look, ..Cv::example() });
        let styles = part(&docx, "word/styles.xml");
        roxmltree::Document::parse(&styles).unwrap();
        for has in [r#"w:ascii="Cambria""#, r#"<w:sz w:val="22"/>"#, r#"w:pos="10432""#, r#"w:jc w:val="center""#] {
            assert!(styles.contains(has), "{has}");
        }
        assert_eq!(styles.matches(r#"<w:color w:val="1f4e79"/>"#).count(), 2);
        assert!(part(&docx, "word/document.xml").contains(r#"w:left="737""#));
    }
}
