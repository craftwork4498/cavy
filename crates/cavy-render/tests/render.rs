//! End-to-end checks from CV data to a laid-out document.

use cavy_core::markup::{Inline, parse};
use cavy_core::model::*;
use cavy_core::typst::{DESIGN, files};
use cavy_render::{PagedDocument, Renderer, pdf, svg_pages};
use typst::layout::{Frame, FrameItem};

macro_rules! original {
    ($($path:literal),*) => { [$(($path, include_str!(concat!("original/", $path)))),*] };
}

fn renderer() -> Renderer {
    let dir = concat!(env!("CARGO_MANIFEST_DIR"), "/../../template/fonts/");
    Renderer::new(cavy_core::project::FONTS.map(|f| std::fs::read(format!("{dir}{f}")).unwrap()))
}

fn render(r: &mut Renderer, cv: &Cv) -> PagedDocument {
    let files = files(cv);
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
fn incomplete_cvs_compile() {
    let mut r = renderer();
    render(&mut r, &Cv::blank());

    // Every combination of filled and empty fields.
    let pick = |bits: u32, i: u32, s: &str| if bits >> i & 1 == 1 { s.to_owned() } else { String::new() };
    let mut entries = vec![];
    let mut employers = vec![];
    for b in 0..64 {
        let bullets = vec![pick(b, 5, "Bullet")];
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
            Body::Entries { entries: vec![Entry { title: "T".into(), bullets: texts.clone(), ..Default::default() }] },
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
    let entries = vec![Entry { title: "T".into(), bullets, ..Default::default() }];
    let cv = Cv { sections: vec![Section { body: Body::Entries { entries }, ..Default::default() }], ..Cv::blank() };
    assert_eq!(text(&render(&mut r, &cv)).replace('•', ""), format!("T{}", squash(&want)));
}
