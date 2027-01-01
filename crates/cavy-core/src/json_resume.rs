//! Reading and writing JSON Resume (<https://jsonresume.org>), which other CV tools use.
//!
//! The two formats don't match exactly. JSON Resume has fixed sections, and Cavy's are
//! whatever their titles say. So this is for moving between tools, not for keeping a CV.

use serde_json::{Map, Value, json};

use crate::markup::{one_line, plain};
use crate::model::*;
use crate::typst::split_items;

const SCHEMA: &str = "https://raw.githubusercontent.com/jsonresume/resume-schema/v1.0.0/schema.json";

/// Read a CV, if this looks like one in JSON Resume. Every part of that format is optional,
/// so what is missing or odd is left out.
pub fn read(json: &Value) -> Option<Cv> {
    let known = ["basics", "work", "education", "skills"];
    let parts = json.as_object().filter(|o| !o.contains_key("format"))?;
    if !known.iter().any(|k| parts.get(*k).is_some_and(|v| v.is_object() || v.is_array())) {
        return None;
    }
    let basics = &json["basics"];
    let summary = text(basics, "summary");
    let profile = if blank(&summary) { text(basics, "label") } else { paragraph(&summary) };

    let mut sections = vec![];
    let mut add = |title: &str, body: Body| {
        let section = Section { title: title.into(), body, ..Default::default() };
        if !section.is_empty() {
            sections.push(section);
        }
    };
    add("Employment", Body::Employment { employers: employers(list(json, "work")) });
    let entries = |key: &str, read: fn(&Value) -> Entry| Body::Entries { entries: list(json, key).map(read).collect() };
    add(
        "Projects",
        entries("projects", |v| Entry {
            title: text(v, "name"),
            organisation: text(v, "entity"),
            bullets: bullets(v, &["description"], &["highlights"], "keywords"),
            ..dated(v, "startDate", "endDate")
        }),
    );
    add(
        "Education",
        entries("education", |v| Entry {
            title: joined(&[text(v, "studyType"), text(v, "area")], " "),
            organisation: text(v, "institution"),
            note: text(v, "score"),
            bullets: bullets(v, &[], &["courses"], ""),
            ..dated(v, "startDate", "endDate")
        }),
    );
    add(
        "Certificates",
        entries("certificates", |v| Entry {
            title: text(v, "name"),
            organisation: text(v, "issuer"),
            bullets: bullets(v, &[], &[], ""),
            ..dated(v, "date", "")
        }),
    );
    add(
        "Awards",
        entries("awards", |v| Entry {
            title: text(v, "title"),
            organisation: text(v, "awarder"),
            bullets: bullets(v, &["summary"], &[], ""),
            ..dated(v, "date", "")
        }),
    );
    add(
        "Publications",
        entries("publications", |v| Entry {
            title: text(v, "name"),
            organisation: text(v, "publisher"),
            bullets: bullets(v, &["summary"], &[], ""),
            ..dated(v, "releaseDate", "")
        }),
    );
    add(
        "Volunteering",
        entries("volunteer", |v| Entry {
            title: text(v, "position"),
            organisation: text(v, "organization"),
            bullets: bullets(v, &["summary"], &["highlights"], ""),
            ..dated(v, "startDate", "endDate")
        }),
    );
    let skills =
        |key: &str, read: fn(&Value) -> Skill| Body::Skills { skills: list(json, key).map(read).collect(), columns: 0 };
    add(
        "Skills",
        skills("skills", |v| {
            let items = strings(v, "keywords").join(", ");
            let level = text(v, "level");
            match (blank(&items), blank(&level)) {
                (true, _) => Skill { label: text(v, "name"), items: level },
                (_, true) => Skill { label: text(v, "name"), items },
                _ => Skill { label: format!("{} ({level})", text(v, "name")), items },
            }
        }),
    );
    add("Languages", skills("languages", |v| Skill { label: text(v, "language"), items: text(v, "fluency") }));
    let interests = list(json, "interests").map(|v| match strings(v, "keywords").join(", ") {
        k if k.is_empty() => text(v, "name"),
        k => format!("{} ({k})", text(v, "name")),
    });
    add("Interests", Body::Text { text: interests.filter(|i| !blank(i)).collect::<Vec<_>>().join(", ") });
    let references = list(json, "references")
        .map(|v| joined(&[paragraph(&text(v, "reference")), text(v, "name")], "\n"))
        .filter(|r| !blank(r));
    add("References", Body::Text { text: references.collect::<Vec<_>>().join("\n\n") });

    Some(Cv { name: text(basics, "name"), contact: contact(basics), profile, sections, ..Cv::blank() })
}

/// Older files call some of these by other names.
fn text(v: &Value, key: &str) -> String {
    let old = match key {
        "name" => "company",
        "url" => "website",
        _ => key,
    };
    match v.get(key).or_else(|| v.get(old)) {
        Some(Value::String(s)) => s.trim().into(),
        Some(Value::Number(n)) => n.to_string(),
        _ => String::new(),
    }
}

fn list<'a>(v: &'a Value, key: &str) -> impl Iterator<Item = &'a Value> + use<'a> {
    v.get(key).and_then(Value::as_array).into_iter().flatten()
}

fn strings(v: &Value, key: &str) -> Vec<String> {
    list(v, key).filter_map(Value::as_str).map(one_line).filter(|s| !s.is_empty()).collect()
}

fn blank(s: &str) -> bool {
    s.trim().is_empty()
}

fn joined(parts: &[String], with: &str) -> String {
    parts.iter().filter(|p| !blank(p)).map(String::as_str).collect::<Vec<_>>().join(with)
}

/// Without line breaks, which are only there to wrap it.
fn paragraph(s: &str) -> String {
    one_line(s)
}

/// Cavy has no days, so `2024-04-29` becomes April.
fn month(date: &str) -> String {
    match date.get(..7).filter(|_| date.len() == 10) {
        Some(month) if parse_month(month).is_some() => month.into(),
        _ => date.into(),
    }
}

fn dated(v: &Value, from: &str, until: &str) -> Entry {
    Entry { from: month(&text(v, from)), until: month(&text(v, until)), ..Default::default() }
}

/// The sentences under an item, then its keywords and its address.
fn bullets(v: &Value, one: &[&str], many: &[&str], keywords: &str) -> Bullets {
    let mut all = sentences(v, one, many, keywords);
    let url = text(v, "url");
    if url.starts_with("https://") || url.starts_with("http://") {
        // Brackets would end the link early.
        let target = url.replace('(', "%28").replace(')', "%29").replace(' ', "%20");
        all.push(format!("[{}]({target})", short(&url).replace(['[', ']'], "")));
    }
    all.into_iter().collect()
}

fn sentences(v: &Value, one: &[&str], many: &[&str], keywords: &str) -> Vec<String> {
    let mut all: Vec<String> = one.iter().map(|k| paragraph(&text(v, k))).collect();
    all.extend(many.iter().flat_map(|k| strings(v, k)));
    all.push(strings(v, keywords).join(", "));
    all.retain(|b| !blank(b));
    all
}

/// An address as people write it.
fn short(url: &str) -> &str {
    let url = url.strip_prefix("https://").or_else(|| url.strip_prefix("http://")).unwrap_or(url);
    url.trim_end_matches('/')
}

/// Jobs in a row at one place become roles there.
fn employers<'a>(work: impl Iterator<Item = &'a Value>) -> Vec<Employer> {
    let mut out: Vec<Employer> = vec![];
    for v in work {
        let until = month(&text(v, "endDate"));
        let role = Role {
            title: text(v, "position"),
            from: month(&text(v, "startDate")),
            // No end date means that it hasn't ended.
            until: if until.is_empty() { PRESENT.into() } else { until },
            hidden: false,
            bullets: sentences(v, &["summary"], &["highlights"], "").into_iter().collect(),
        };
        let company = text(v, "name");
        match out.last_mut().filter(|e| !company.is_empty() && e.company == company) {
            Some(same) => same.roles.push(role),
            None => out.push(Employer { company, roles: vec![role], ..Default::default() }),
        }
    }
    out
}

fn contact(basics: &Value) -> Vec<String> {
    let place = &basics["location"];
    let town = joined(&["city", "region", "countryCode"].map(|k| text(place, k)), ", ");
    let mut out = vec![
        text(basics, "email"),
        text(basics, "phone"),
        if town.is_empty() { one_line(&text(place, "address")) } else { town },
        short(&text(basics, "url")).to_owned(),
    ];
    out.extend(list(basics, "profiles").map(|p| match text(p, "url") {
        url if !url.is_empty() => short(&url).to_owned(),
        _ => joined(&[text(p, "network"), text(p, "username")], ": "),
    }));
    out.retain(|c| !blank(c));
    out
}

/// A CV as JSON Resume, without what is hidden, and the titles of any sections that it has
/// no place for.
pub fn write(cv: &Cv) -> (String, Vec<String>) {
    let cv = cv.for_sharing(true);
    let mut out = Map::new();
    let mut left_out = vec![];
    out.insert("$schema".into(), SCHEMA.into());
    out.insert("basics".into(), basics(&cv));
    for section in cv.sections.iter().filter(|s| !s.is_empty()) {
        let (key, items): (&str, Vec<Value>) = match &section.body {
            Body::Employment { employers } => (
                "work",
                employers.iter().flat_map(|e| e.roles.iter().filter(|r| r.shown()).map(move |r| work(e, r))).collect(),
            ),
            Body::Entries { entries } => {
                let kind = kind(&section.title);
                (kind, entries.iter().filter(|e| e.shown()).map(|e| entry(kind, &section.title, e)).collect())
            }
            Body::Skills { skills, .. } if title_has(&section.title, &["language"]) => {
                let language = |s: &Skill| fields(&[("language", one_line(&s.label)), ("fluency", flat(&s.items))]);
                ("languages", skills.iter().filter(|s| !s.is_empty()).map(language).collect())
            }
            Body::Skills { skills, .. } => {
                let skill = |s: &Skill| {
                    let label = if blank(&s.label) { &section.title } else { &s.label };
                    let mut skill = fields(&[("name", one_line(label))]);
                    skill["keywords"] = split_items(&s.items).iter().map(|i| flat(i)).filter(|i| !blank(i)).collect();
                    skill
                };
                ("skills", skills.iter().filter(|s| !s.is_empty()).map(skill).collect())
            }
            Body::Text { text } if title_has(&section.title, &["interest", "hobbies"]) => {
                ("interests", split_items(text).iter().map(|i| fields(&[("name", flat(i))])).collect())
            }
            Body::Text { text } if title_has(&section.title, &["reference"]) => {
                ("references", vec![fields(&[("reference", flat(text))])])
            }
            Body::Text { .. } => {
                left_out.push(one_line(&section.title));
                continue;
            }
        };
        // Two sections can be of the same kind.
        if let Some(all) = out.entry(key).or_insert_with(|| json!([])).as_array_mut() {
            all.extend(items);
        }
    }
    (serde_json::to_string_pretty(&out).expect("values serialise") + "\n", left_out)
}

fn title_has(title: &str, words: &[&str]) -> bool {
    let title = title.to_lowercase();
    words.iter().any(|w| title.contains(w))
}

/// The JSON Resume section for dated items. Anything can be a project.
fn kind(title: &str) -> &'static str {
    let kinds: [(&str, &[&str]); 5] = [
        ("education", &["education", "qualification", "degree", "training"]),
        ("volunteer", &["volunteer"]),
        ("certificates", &["certif", "licen"]),
        ("awards", &["award", "honour", "honor", "prize"]),
        ("publications", &["publication", "paper", "talk"]),
    ];
    kinds.into_iter().find(|(_, words)| title_has(title, words)).map_or("projects", |(kind, _)| kind)
}

/// As it reads, without the marks for bold and so on.
fn flat(s: &str) -> String {
    plain(&one_line(s)).into_iter().map(|(_, c)| c).collect::<String>().trim().into()
}

/// An object with whichever of these aren't empty.
fn fields(all: &[(&str, String)]) -> Value {
    all.iter().filter(|(_, v)| !blank(v)).map(|(k, v)| ((*k).to_owned(), Value::from(v.as_str()))).collect()
}

/// The format only allows years and months. Other words would make the file invalid.
fn iso(date: &str) -> String {
    let date = date.trim();
    let year = date.len() == 4 && date.bytes().all(|b| b.is_ascii_digit()) && date.starts_with(['1', '2']);
    if year || parse_month(date).is_some_and(|(y, _)| (1000..3000).contains(&y)) { date.into() } else { String::new() }
}

fn highlights(mut item: Value, bullets: &Bullets) -> Value {
    let shown: Vec<String> = bullets.iter().filter(|b| b.shown()).map(|b| flat(&b.text)).collect();
    if !shown.is_empty() {
        item["highlights"] = shown.into();
    }
    item
}

fn work(e: &Employer, r: &Role) -> Value {
    let item = fields(&[
        ("name", one_line(&e.company)),
        ("position", one_line(&r.title)),
        ("startDate", iso(&r.from)),
        ("endDate", iso(&r.until)),
    ]);
    highlights(item, &r.bullets)
}

fn entry(kind: &str, section: &str, e: &Entry) -> Value {
    let (title, organisation, note) = (one_line(&e.title), one_line(&e.organisation), one_line(&e.note));
    let (from, until) = (iso(&e.from), iso(&e.until));
    let bullets: Vec<String> = e.bullets.iter().filter(|b| b.shown()).map(|b| flat(&b.text)).collect();
    // For kinds that have one date and one text.
    let date = if until.is_empty() { from.clone() } else { until.clone() };
    let summary = joined(&[vec![note.clone()], bullets.clone()].concat(), " ");
    match kind {
        "education" => {
            let mut item = fields(&[
                ("institution", organisation),
                ("area", title),
                ("startDate", from),
                ("endDate", until),
                ("score", note),
            ]);
            if !bullets.is_empty() {
                item["courses"] = bullets.into();
            }
            item
        }
        "volunteer" => highlights(
            fields(&[
                ("organization", organisation),
                ("position", title),
                ("startDate", from),
                ("endDate", until),
                ("summary", note),
            ]),
            &e.bullets,
        ),
        "certificates" => fields(&[("name", title), ("issuer", organisation), ("date", date), ("summary", summary)]),
        "awards" => fields(&[("title", title), ("awarder", organisation), ("date", date), ("summary", summary)]),
        "publications" => {
            fields(&[("name", title), ("publisher", organisation), ("releaseDate", date), ("summary", summary)])
        }
        _ => highlights(
            fields(&[
                ("name", title),
                ("entity", organisation),
                ("startDate", from),
                ("endDate", until),
                ("description", note),
                ("type", one_line(section)),
            ]),
            &e.bullets,
        ),
    }
}

fn basics(cv: &Cv) -> Value {
    let (mut email, mut phone, mut place) = (String::new(), String::new(), String::new());
    let mut urls = vec![];
    for c in cv.contact.iter().map(|c| one_line(c)).filter(|c| !c.is_empty()) {
        let web = c.contains("://") || (c.contains('.') && !c.contains([' ', '@']));
        let slot = if web {
            urls.push(if c.contains("://") { c } else { format!("https://{c}") });
            continue;
        } else if c.contains('@') {
            &mut email
        } else if is_private_contact(&c) {
            &mut phone
        } else {
            &mut place
        };
        // A second one of a kind goes with the first, which beats losing it.
        *slot = joined(&[std::mem::take(slot), c], ", ");
    }
    let mut urls = urls.into_iter();
    let mut out = fields(&[
        ("name", one_line(&cv.name)),
        ("email", email),
        ("phone", phone),
        ("url", urls.next().unwrap_or_default()),
        ("summary", flat(&cv.profile)),
    ]);
    if !place.is_empty() {
        out["location"] = fields(&[("address", place)]);
    }
    let profiles: Vec<Value> = urls
        .map(|url| {
            let network = short(&url).split('/').next().unwrap_or_default().trim_start_matches("www.").to_owned();
            fields(&[("network", network), ("url", url)])
        })
        .collect();
    if !profiles.is_empty() {
        out["profiles"] = profiles.into();
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn value(cv: &Cv) -> Value {
        serde_json::from_str(&write(cv).0).unwrap()
    }

    #[test]
    fn the_example_survives_the_trip() {
        let mut want = Cv::example();
        want.contact.extend(["sam.example.com".into(), "github.com/samtaylor".into()]);
        let (json, left_out) = write(&want);
        assert!(left_out.is_empty());
        let got = read(&serde_json::from_str(&json).unwrap()).unwrap();
        assert_eq!((&got.name, &got.contact, &got.profile), (&want.name, &want.contact, &want.profile));
        assert_eq!(got.sections[0], want.sections[0]);
        let find = |cv: &Cv, title: &str| cv.sections.iter().find(|s| s.title.starts_with(title)).unwrap().body.clone();
        for same in ["Education", "Skills", "Interests"] {
            assert_eq!(find(&got, same), find(&want, same), "{same}");
        }
        assert_eq!(read(&value(&got)).unwrap(), got);
    }

    #[test]
    fn reads_what_others_write() {
        let json = json!({
            "basics": {"name": "Ada", "label": "Engineer", "email": "a@b.c", "url": "https://ada.example/",
                "location": {"address": "1 Secret St", "city": "Exampleton", "countryCode": "GB"},
                "profiles": [{"network": "Mastodon", "username": "@ada"}]},
            "work": [
                {"name": "Acme", "position": "Lead", "startDate": "2021-03-15", "url": "https://acme.example"},
                {"name": "Acme", "position": "Engineer", "startDate": "2019", "endDate": "2021-03-14",
                 "summary": "Built\nthings.", "highlights": ["One", 7, ""]},
                {"company": "Old Ltd", "position": "Intern", "endDate": "2018-12"}],
            "projects": [{"name": "P", "keywords": ["a", "b"], "url": "https://p.example/x_(y)"}],
            "skills": [{"name": "Rust", "level": "Expert"}, {"name": "Web", "level": "Good", "keywords": ["CSS"]}],
            "languages": [{"language": "Welsh", "fluency": "Native"}],
            "awards": "none", "education": [null, 3], "interests": [{"name": "Chess", "keywords": ["blitz"]}],
            "references": [{"name": "Bo", "reference": "Great."}]
        });
        let cv = read(&json).unwrap();
        assert_eq!(cv.contact, ["a@b.c", "Exampleton, GB", "ada.example", "Mastodon: @ada"]);
        assert_eq!(cv.profile, "Engineer");
        let titles: Vec<_> = cv.sections.iter().map(|s| s.title.as_str()).collect();
        assert_eq!(titles, ["Employment", "Projects", "Skills", "Languages", "Interests", "References"]);
        let Body::Employment { employers } = &cv.sections[0].body else { panic!() };
        assert_eq!(employers.len(), 2);
        assert_eq!((employers[0].roles[0].from.as_str(), employers[0].roles[0].until.as_str()), ("2021-03", PRESENT));
        assert_eq!(employers[0].roles[1].bullets, ["Built things.", "One"].into_iter().collect());
        assert_eq!(employers[1].company, "Old Ltd");
        let Body::Entries { entries } = &cv.sections[1].body else { panic!() };
        assert_eq!(entries[0].bullets[1].text, "[p.example/x_(y)](https://p.example/x_%28y%29)");
    }

    #[test]
    fn refuses_other_files() {
        for other in [json!({}), json!([1]), json!("work"), json!({"work": 3}), json!({"format": "cavy", "work": []})] {
            assert_eq!(read(&other), None, "{other}");
        }
    }

    #[test]
    fn writes_only_what_is_shown_and_allowed() {
        let mut cv = Cv::example();
        cv.sections[0].hidden = true;
        cv.sections[2].title = "My **talks**".into();
        let Body::Entries { entries } = &mut cv.sections[1].body else { panic!() };
        entries[0].from = "last spring".into();
        entries[0].bullets = ["Uses **bold** and [a link](https://a.b)"].into_iter().collect();
        cv.sections.push(Section {
            title: "Notes".into(),
            body: Body::Text { text: "x".into() },
            ..Default::default()
        });
        let (json, left_out) = write(&cv);
        assert_eq!(left_out, ["Notes"]);
        assert!(!json.contains("Northwind") && !json.contains("last spring"));
        let json = value(&cv);
        assert_eq!(json["projects"][0]["highlights"][0], "Uses bold and a link");
        assert_eq!(json["publications"].as_array().unwrap().len(), 3);
        assert_eq!(json.get("work"), None);
    }
}
