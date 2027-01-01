//! End-to-end checks from CV data to a laid-out document.

use cavy_core::letter::Letter;
use cavy_core::markup::{Inline, parse};
use cavy_core::model::*;
use cavy_core::typst::{DESIGN, LETTER_DESIGN};
use cavy_render::{PagedDocument, Renderer, pdf, svg_pages};
use typst::layout::{Frame, FrameItem};

macro_rules! original {
    ($($path:literal),*) => { [$(($path, include_str!(concat!("original/", $path)))),*] };
}

fn renderer() -> Renderer {
    Renderer::new(cavy_core::project::fonts(&cavy_core::look::Font::ALL).into_iter().map(|(_, data)| data))
}

fn render(r: &mut Renderer, doc: &impl Doc) -> PagedDocument {
    let files = doc.typst_files("29 December 2026");
    r.compile(files.iter().map(|f| (f.path.as_str(), f.text.as_str()))).unwrap_or_else(|e| panic!("{e}\n{files:#?}"))
}

/// All text in reading order, without spaces, since line breaks drop them.
fn text(doc: &PagedDocument) -> String {
    fn walk(frame: &Frame, out: &mut String) {
        for (_, item) in frame.items() {
            match item {
                FrameItem::Group(g) => walk(&g.frame, out),
                FrameItem::Text(t) => out.push_str(&t.text),
                _ => {}
            }
        }
    }
    let mut out = String::new();
    doc.pages().iter().for_each(|p| walk(&p.frame, &mut out));
    squash(&out)
}

/// Undo the differences we allow: spacing and curly quotes.
fn squash(s: &str) -> String {
    s.chars()
        .filter(|c| !c.is_whitespace())
        .map(|c| match c {
            '‘' | '’' | '′' => '\'',
            '“' | '”' | '″' => '"',
            c => c,
        })
        .collect()
}

#[test]
fn example_matches_the_hand_written_template() {
    let mut r = renderer();
    let ours = render(&mut r, &Cv::example());
    let mut original = original![
        "main.typ",
        "content/employment.typ",
        "content/projects.typ",
        "content/publications.typ",
        "content/education.typ",
        "content/skills.typ"
    ]
    .to_vec();
    original.push(("cv.typ", DESIGN));
    let theirs = r.compile(original).unwrap();
    assert_eq!(text(&ours), text(&theirs));
    assert_eq!(svg_pages(&ours).len(), 1);
    assert!(pdf(&ours).unwrap().starts_with(b"%PDF"));
}

#[test]
fn letter_matches_the_hand_written_template() {
    let source = include_str!("original/cover-letter.typ")
        .replace("// date: ", "date: ")
        .replace(",  // defaults to today", ",");
    assert!(source.contains("\n  date: \"15 January 2030\",\n"));
    let body: Vec<&str> = source.rsplit_once("\n)\n").unwrap().1.lines().filter(|l| !l.starts_with("//")).collect();
    let ours = Letter {
        name: "Sam Taylor".into(),
        contact: Cv::example().contact,
        company: "[Company Name]".into(),
        job_title: "[Job Title]".into(),
        reference: "[Reference Number]".into(),
        recipient: "[Hiring Manager Name]".into(),
        address: "[Address Line]\n[Town, Postcode]".into(),
        date: "15 January 2030".into(),
        greeting: "Dear [Hiring Manager Name / Hiring Manager],".into(),
        closing: "Yours sincerely,".into(),
        body: body.join("\n"),
        ..Letter::starter()
    };
    let mut r = renderer();
    let ours = text(&render(&mut r, &ours));
    let theirs = r.compile([("main.typ", source.as_str()), ("letter.typ", LETTER_DESIGN), ("cv.typ", DESIGN)]).unwrap();
    assert_eq!(ours, text(&theirs));
}

#[test]
fn incomplete_letters_compile() {
    let mut r = renderer();
    let starter = render(&mut r, &Letter::starter());
    assert_eq!(starter.pages().len(), 1);
    assert!(text(&starter).contains("29December2026") && text(&starter).contains("DearHiringManager,"));
    render(&mut r, &Letter { body: String::new(), ..Letter::starter() });
    let fields = "#x \"y\" \\ [z] *b*";
    let odd = Letter {
        company: fields.into(),
        job_title: fields.into(),
        reference: fields.into(),
        recipient: fields.into(),
        address: format!("{fields}\n\n{fields}"),
        body: format!("[company] [job title]\n{fields}\n\n\n\n- {fields}"),
        ..Letter::starter()
    };
    let got = text(&render(&mut r, &odd));
    // Four in the address, two in the subject, one in the greeting and two filled
    // into the text, exactly as typed. In the text itself, *b* is italic.
    assert_eq!(got.matches(&squash(fields)).count(), 9, "{got}");
}

#[test]
fn incomplete_cvs_compile() {
    let mut r = renderer();
    render(&mut r, &Cv::blank());

    // Every combination of filled and empty fields.
    let pick = |bits: u32, i: u32, s: &str| if bits >> i & 1 == 1 { s.to_owned() } else { String::new() };
    let mut entries = vec![];
    let mut employers = vec![];
    for b in 0..64 {
        let bullets: Bullets = [pick(b, 5, "Bullet")].into_iter().collect();
        entries.push(Entry {
            title: pick(b, 0, "Title"),
            organisation: pick(b, 1, "Org"),
            from: pick(b, 2, "2020-01"),
            until: pick(b, 3, "present"),
            note: pick(b, 4, "Note"),
            bullets: bullets.clone(),
            ..Default::default()
        });
        let role = Role {
            title: pick(b, 0, "Title"),
            from: pick(b, 2, "Summer 2020"),
            until: pick(b, 3, "2021-02"),
            bullets,
            ..Default::default()
        };
        let roles = if b & 16 == 0 { vec![role] } else { vec![role.clone(), role] };
        employers.push(Employer { company: pick(b, 1, "Company"), roles, ..Default::default() });
    }
    let section = |body| Section { body, ..Default::default() };
    // Different numbers of columns, with and without labels and items.
    let skills = |n: u32, columns: u8| {
        let skill = |i| Skill { label: pick(i, 0, "Label"), items: pick(i, 1, "One, two (a, b)") };
        section(Body::Skills { skills: (1..=n).map(skill).collect(), columns })
    };
    let cv = Cv {
        contact: vec!["one".into()],
        sections: vec![
            section(Body::Entries { entries }),
            section(Body::Employment { employers }),
            skills(0, 2),
            skills(1, 2),
            skills(3, 3),
            skills(4, 2),
            skills(4, 3),
        ],
        ..Cv::blank()
    };
    render(&mut r, &cv);
}

/// What a reader should see once formatting marks are taken out.
fn visible(text: &str) -> String {
    fn walk(nodes: &[Inline], out: &mut String) {
        for node in nodes {
            match node {
                Inline::Text(t) => out.push_str(t),
                Inline::Strong(n) | Inline::Emph(n) | Inline::Link(_, n) => walk(n, out),
            }
        }
    }
    let mut out = String::new();
    walk(&parse(text), &mut out);
    out
}

/// Whatever is typed must compile, and come out as typed.
#[test]
fn any_text_survives() {
    // A small deterministic generator, weighted towards characters and
    // fragments that mean something to Typst.
    let mut seed = 0x2545_f491_4f6c_dd1du64;
    let mut random = |n: usize| {
        seed ^= seed << 13;
        seed ^= seed >> 7;
        seed ^= seed << 17;
        (seed >> 33) as usize % n
    };
    let pieces = [
        "#",
        "$",
        "_",
        "`",
        "<",
        ">",
        "@",
        "]",
        "~",
        "/",
        "//",
        "/*",
        "*/",
        "-",
        "--",
        "---",
        "-?",
        "=",
        "== ",
        "+",
        "+ ",
        ".",
        "..",
        "...",
        "1.",
        "2) ",
        ":",
        "::",
        ";",
        ",",
        "(",
        ")",
        "{",
        "}",
        "|",
        "&",
        "%",
        "^",
        "!",
        "?",
        "a",
        "b1",
        "2",
        "19",
        "x",
        " ",
        " ",
        " ",
        "é",
        "£",
        "https://a.b",
        "<a>",
        "@x",
        "#let x",
        "#(",
        "```",
        "u{41}",
        "\\u",
        "\\ ",
        "\\#",
        "- ",
        "/ a: b",
        "set",
        "'",
        "\"",
        "\\",
    ];
    let mut r = renderer();
    for round in 0..60 {
        let texts: Vec<String> = (0..60)
            .map(|_| (0..1 + random(9)).map(|_| pieces[random(pieces.len())]).collect::<String>())
            .filter(|t| !t.trim().is_empty())
            .collect();
        for body in [
            Body::Entries {
                entries: vec![Entry {
                    title: "T".into(),
                    bullets: texts.iter().map(String::as_str).collect(),
                    ..Default::default()
                }],
            },
            Body::Text { text: texts.join("\n\n") },
            Body::Entries { entries: texts.iter().map(|t| Entry { title: t.clone(), ..Default::default() }).collect() },
        ] {
            let single = |t: &str| Cv {
                name: String::new(),
                contact: vec![],
                sections: vec![Section { title: t.into(), body: body.clone(), ..Default::default() }],
                ..Cv::blank()
            };
            let got = text(&render(&mut r, &single(&texts[0]))).replace('•', "");
            // Section and entry titles are literal; descriptions allow formatting.
            let mut want = texts[0].clone();
            match &body {
                Body::Entries { entries } if entries.len() > 1 => want.extend(texts.iter().map(String::as_str)),
                Body::Entries { .. } => {
                    want.push('T');
                    want.extend(texts.iter().map(|t| visible(t)));
                }
                _ => want.extend(texts.iter().map(|t| visible(t))),
            }
            assert_eq!(got, squash(&want), "round {round}: {texts:#?}");
        }
    }
}

#[test]
fn formatting_compiles_in_any_position() {
    let mut r = renderer();
    let marks = ["**b**", "*i*", "[l](https://e.com)", "***bi***", "**[l](https://e.com)**", "[**b**](https://e.com)"];
    let mut bullets = vec![];
    for a in marks {
        for between in ["", "x", " ", ".", "(", "[", ";", ".x"] {
            for b in marks {
                bullets.push(format!("{between}{a}{between}{b}{between}"));
            }
        }
    }
    let want: String = bullets.iter().map(|b| visible(b)).collect();
    let entries = vec![Entry { title: "T".into(), bullets: bullets.into_iter().collect(), ..Default::default() }];
    let cv = Cv { sections: vec![Section { body: Body::Entries { entries }, ..Default::default() }], ..Cv::blank() };
    assert_eq!(text(&render(&mut r, &cv)).replace('•', ""), format!("T{}", squash(&want)));
}

fn places(r: &mut Renderer, doc: &impl Doc) -> Vec<cavy_core::places::Place> {
    use cavy_core::places::{Area, Mark, places};
    let page = render(r, doc);
    let mark = |m: cavy_render::Mark| {
        let [x, y, w, h] = m.area;
        Mark { page: m.page, path: m.path, start: m.range.start, end: m.range.end, area: Area { x, y, w, h } }
    };
    places(&doc.typst_files("29 December 2026"), r.marks(&page).into_iter().map(mark).collect())
}

/// Every field with something in it has a place, in the order of the page.
#[test]
fn fields_are_found_on_the_page() {
    let mut r = renderer();
    let mut cv = Cv::example();
    cv.sections[1].hidden = true;
    let found = places(&mut r, &cv);
    let fields = |from: &str| -> Vec<&str> {
        let mut ids: Vec<_> = found.iter().map(|p| p.field.as_str()).filter(|f| f.starts_with(from)).collect();
        ids.dedup();
        ids
    };
    assert_eq!(fields("")[..5], ["name", "contact-0", "contact-1", "contact-2", "profile"]);
    // Two roles share a company, which shows the dates of both.
    assert_eq!(
        fields("s0-e0")[..6],
        ["s0-e0-company", "s0-e0-r0-from", "s0-e0-r0-title", "s0-e0-r0-from", "s0-e0-r0-b0", "s0-e0-r0-b1"]
    );
    assert_eq!(fields("s0-e2")[..4], ["s0-e2-r0-title", "s0-e2-company", "s0-e2-r0-from", "s0-e2-r0-b0"]);
    assert_eq!(fields("s1"), [""; 0]);
    assert_eq!(fields("s3-e0"), ["s3-e0-title", "s3-e0-org", "s3-e0-from", "s3-e0-note"]);
    assert_eq!(fields("s4-k0"), ["s4-k0", "s4-k0-items"]);
    assert!(found.iter().all(|p| p.page == 0 && p.area.x > 0.05 && p.area.x + p.area.w < 0.95 && p.area.h < 0.04));

    let Body::Skills { columns, .. } = &mut cv.sections[4].body else { panic!("skills") };
    *columns = 2;
    let found = places(&mut r, &cv);
    assert_eq!(found.iter().filter(|p| p.field == "s4-k0-items").count(), 6);
}

#[test]
fn letter_fields_are_found_on_the_page() {
    let letter = Letter {
        name: "Ada".into(),
        contact: vec![String::new(), "a@example.com".into()],
        company: "Acme".into(),
        job_title: "Engineer".into(),
        address: "\n1 Road".into(),
        body: "One [company].\n\nTwo.\nThree.".into(),
        ..Letter::starter()
    };
    let found: Vec<_> = places(&mut renderer(), &letter).into_iter().map(|p| (p.field, p.line)).collect();
    let want = [
        ("name", None),
        ("contact-1", None),
        ("company", None),
        ("address", Some(1)),
        ("date", None),
        ("job-title", None),
        ("greeting", None),
        ("body", Some(0)),
        ("body", Some(2)),
        ("body", Some(3)),
        ("closing", None),
        ("name", None),
    ];
    assert_eq!(found, want.map(|(f, l)| (f.to_owned(), l)));
}

#[test]
fn every_look_has_the_same_text_and_its_own_font() {
    use cavy_core::look::{Font, Layout, Look};
    fn fonts(frame: &Frame, out: &mut std::collections::BTreeSet<String>) {
        for (_, item) in frame.items() {
            match item {
                FrameItem::Group(g) => fonts(&g.frame, out),
                FrameItem::Text(t) => drop(out.insert(t.font.info().family.clone())),
                _ => {}
            }
        }
    }
    let mut r = renderer();
    let usual = text(&render(&mut r, &Cv::example()));
    for layout in Layout::ALL {
        for font in Font::ALL {
            let look = Look { layout, font, size: 9.5, margin: 13, accent: Some([255, 255, 0]) };
            let doc = render(&mut r, &Cv { look: look.clone(), ..Cv::example() });
            assert_eq!(text(&doc), usual, "{look:?}");
            let mut used = Default::default();
            doc.pages().iter().for_each(|p| fonts(&p.frame, &mut used));
            assert!(used.contains(font.family()), "{look:?} used {used:?}");
            render(&mut r, &Cv { look: look.clone(), ..Cv::blank() });
            render(&mut r, &Letter { look, ..Letter::starter() });
        }
    }
}
