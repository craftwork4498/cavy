//! The CV data model, which is also the saved JSON format.
//!
//! After the first release, any change that old files would not survive needs a
//! new [`VERSION`], a migration in [`Cv::from_json`] and a fixture.

use serde::{Deserialize, Serialize};

use crate::hints::Hint;
use crate::library::Content;
use crate::look::Look;
use crate::prose::Spot;
use crate::typst::File;

pub const FORMAT: &str = "cavy";
pub const VERSION: u32 = 1;

/// A date value meaning "still going".
pub const PRESENT: &str = "present";

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Cv {
    pub format: String,
    pub version: u32,
    #[serde(default)]
    pub name: String,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub contact: Vec<String>,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub profile: String,
    #[serde(default)]
    pub sections: Vec<Section>,
    /// How it looks, if that was changed.
    #[serde(default, skip_serializing_if = "Look::is_default")]
    pub look: Look,
    /// Whether the name and contact details belong to this CV alone, rather than
    /// following [`Details`]. Saved beside the CV in the browser, not in files.
    #[serde(skip)]
    pub own_details: bool,
}

/// A person's name and contact details, shared by their documents.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Details {
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub contact: Vec<String>,
}

impl Details {
    /// Whether these are someone's real details: neither empty nor the example's.
    pub fn is_set(&self) -> bool {
        let filled = !self.name.trim().is_empty() || self.contact.iter().any(|c| !c.trim().is_empty());
        filled && *self != Cv::example().details()
    }
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Section {
    #[serde(default)]
    pub title: String,
    /// Kept in the data but left out of the CV.
    #[serde(default, skip_serializing_if = "is_false")]
    pub hidden: bool,
    /// Start this section on a new page.
    #[serde(default, skip_serializing_if = "is_false")]
    pub page_break: bool,
    #[serde(flatten)]
    pub body: Body,
    /// Folded away in the editor. Never saved.
    #[serde(skip)]
    pub collapsed: bool,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "lowercase")]
pub enum Body {
    Employment {
        #[serde(default)]
        employers: Vec<Employer>,
    },
    Entries {
        #[serde(default)]
        entries: Vec<Entry>,
    },
    Skills {
        #[serde(default)]
        skills: Vec<Skill>,
        /// How many categories to put side by side, with a bullet per skill: 2
        /// or 3. Zero gives a line per category instead.
        #[serde(default, skip_serializing_if = "is_zero", deserialize_with = "read_columns")]
        columns: u8,
    },
    Text {
        #[serde(default)]
        text: String,
    },
}

impl Default for Body {
    fn default() -> Self {
        Body::Text { text: String::new() }
    }
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Employer {
    #[serde(default)]
    pub company: String,
    #[serde(default, skip_serializing_if = "is_false")]
    pub hidden: bool,
    /// Newest first.
    #[serde(default)]
    pub roles: Vec<Role>,
    /// The same as in other CVs that have this item too. Never leaves the browser,
    /// except in a backup. See `links.rs`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub link: Option<String>,
    #[serde(skip)]
    pub collapsed: bool,
}

/// One line of a list, which a CV can leave out without losing it.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Bullet {
    pub text: String,
    pub hidden: bool,
}

impl Bullet {
    /// Whether it appears in the CV.
    pub fn shown(&self) -> bool {
        !self.hidden && !self.text.trim().is_empty()
    }
}

impl<T: Into<String>> From<T> for Bullet {
    fn from(text: T) -> Bullet {
        Bullet { text: text.into(), hidden: false }
    }
}

/// Saved as their texts, with the positions of any hidden ones beside them, so
/// that files from before bullets could be hidden read the same.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(from = "SavedBullets", into = "SavedBullets")]
pub struct Bullets(pub Vec<Bullet>);

#[derive(Serialize, Deserialize)]
struct SavedBullets {
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    bullets: Vec<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    hidden_bullets: Vec<usize>,
}

impl From<SavedBullets> for Bullets {
    fn from(saved: SavedBullets) -> Bullets {
        let mut bullets: Bullets = saved.bullets.into_iter().collect();
        for i in saved.hidden_bullets {
            if let Some(b) = bullets.get_mut(i) {
                b.hidden = true;
            }
        }
        bullets
    }
}

impl From<Bullets> for SavedBullets {
    fn from(bullets: Bullets) -> SavedBullets {
        SavedBullets {
            hidden_bullets: bullets.iter().enumerate().filter(|(_, b)| b.hidden).map(|(i, _)| i).collect(),
            bullets: bullets.0.into_iter().map(|b| b.text).collect(),
        }
    }
}

impl<T: Into<Bullet>> FromIterator<T> for Bullets {
    fn from_iter<I: IntoIterator<Item = T>>(items: I) -> Bullets {
        Bullets(items.into_iter().map(Into::into).collect())
    }
}

impl std::ops::Deref for Bullets {
    type Target = Vec<Bullet>;
    fn deref(&self) -> &Vec<Bullet> {
        &self.0
    }
}

impl std::ops::DerefMut for Bullets {
    fn deref_mut(&mut self) -> &mut Vec<Bullet> {
        &mut self.0
    }
}

/// Dates are `2024-04`, a year, `present`, or any other text.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Role {
    #[serde(default)]
    pub title: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub from: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub until: String,
    #[serde(default, skip_serializing_if = "is_false")]
    pub hidden: bool,
    #[serde(flatten)]
    pub bullets: Bullets,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Entry {
    #[serde(default)]
    pub title: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub organisation: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub from: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub until: String,
    /// Shown after the dates, such as "Distinction".
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub note: String,
    #[serde(default, skip_serializing_if = "is_false")]
    pub hidden: bool,
    #[serde(flatten)]
    pub bullets: Bullets,
    /// As for employers.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub link: Option<String>,
    #[serde(skip)]
    pub collapsed: bool,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Skill {
    #[serde(default)]
    pub label: String,
    #[serde(default)]
    pub items: String,
}

fn is_false(b: &bool) -> bool {
    !b
}

fn is_zero(n: &u8) -> bool {
    *n == 0
}

/// Early test versions saved `true` for three columns.
fn read_columns<'de, D: serde::Deserializer<'de>>(d: D) -> Result<u8, D::Error> {
    #[derive(Deserialize)]
    #[serde(untagged)]
    enum Columns {
        On(bool),
        Count(u8),
    }
    Ok(match Columns::deserialize(d)? {
        Columns::On(false) | Columns::Count(0 | 1) => 0,
        Columns::Count(2) => 2,
        Columns::On(true) | Columns::Count(_) => 3,
    })
}

#[derive(Debug, PartialEq)]
pub enum LoadError {
    /// Not JSON, or not a Cavy file.
    NotCavy,
    /// Written by a newer version of the app.
    TooNew,
    /// A Cavy file with something wrong inside.
    Damaged(String),
}

impl std::fmt::Display for LoadError {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        match self {
            LoadError::NotCavy => write!(f, "This isn't a Cavy CV file."),
            LoadError::TooNew => {
                write!(f, "This CV was made with a newer version of Cavy. Reload the page to update, then try again.")
            }
            LoadError::Damaged(e) => write!(f, "This CV file is damaged ({e})."),
        }
    }
}

impl Cv {
    /// The fictional example people start from.
    pub fn example() -> Cv {
        Cv::from_json(include_str!("example.json")).expect("the example is valid")
    }

    /// Headings and empty boxes for someone starting from nothing.
    pub fn blank() -> Cv {
        let section = |title: &str, body| Section { title: title.into(), body, ..Default::default() };
        Cv {
            format: FORMAT.into(),
            version: VERSION,
            name: String::new(),
            contact: vec![String::new(); 3],
            profile: String::new(),
            sections: vec![
                section("Employment", Body::Employment { employers: vec![Employer::blank()] }),
                section("Education", Body::Entries { entries: vec![Entry::default()] }),
                section("Skills", Body::Skills { skills: vec![Skill::default()], columns: 0 }),
                section("Interests", Body::default()),
            ],
            look: Look::default(),
            own_details: false,
        }
    }

    pub fn from_json(json: &str) -> Result<Cv, LoadError> {
        Cv::from_value(serde_json::from_str(json).map_err(|_| LoadError::NotCavy)?)
    }

    pub fn from_value(json: serde_json::Value) -> Result<Cv, LoadError> {
        #[derive(Deserialize)]
        struct Header {
            format: String,
            version: u32,
        }
        let header = Header::deserialize(&json).map_err(|_| LoadError::NotCavy)?;
        if header.format != FORMAT {
            return Err(LoadError::NotCavy);
        }
        if header.version > VERSION {
            return Err(LoadError::TooNew);
        }
        serde_json::from_value(json).map_err(|e| LoadError::Damaged(e.to_string()))
    }

    pub fn to_json(&self) -> String {
        serde_json::to_string(self).expect("a CV always serialises")
    }

    /// A copy to give away: without anything hidden and, if asked, without
    /// email addresses and phone numbers.
    pub fn for_sharing(&self, private_contact: bool) -> Cv {
        let mut cv = self.clone();
        crate::links::unlink_all(&mut cv);
        cv.contact.retain(|c| private_contact || !is_private_contact(c));
        cv.sections.retain(|s| !s.hidden);
        for section in &mut cv.sections {
            match &mut section.body {
                Body::Employment { employers } => {
                    employers.retain(|e| !e.hidden);
                    for e in employers {
                        e.roles.retain(|r| !r.hidden);
                        e.roles.iter_mut().for_each(|r| r.bullets.retain(|b| !b.hidden));
                    }
                }
                Body::Entries { entries } => {
                    entries.retain(|e| !e.hidden);
                    entries.iter_mut().for_each(|e| e.bullets.retain(|b| !b.hidden));
                }
                Body::Skills { .. } | Body::Text { .. } => {}
            }
        }
        cv
    }
}

/// What CVs and letters have in common.
pub trait Doc: Clone + PartialEq + Serialize + Send + Sync + 'static {
    fn name(&mut self) -> &mut String;
    fn contact(&mut self) -> &mut Vec<String>;
    fn details(&self) -> Details;
    fn look(&self) -> &Look;
    fn look_mut(&mut self) -> &mut Look;
    fn own_details(&self) -> bool;
    fn set_own_details(&mut self, own: bool);
    fn into_content(self) -> Content;

    /// This document, if it is a CV.
    fn as_cv(&mut self) -> Option<&mut Cv> {
        None
    }

    /// Go through the parts written in sentences, leaving out what is hidden.
    fn prose(&mut self, visit: &mut dyn FnMut(Spot, &mut String));

    /// Advice on writing. See `hints.rs`.
    fn hints(&self, pages: usize) -> Vec<Hint>;

    /// The Typst project. `today` is the date to put on a letter without one.
    fn typst_files(&self, today: &str) -> Vec<File>;

    /// An editable copy for Word, laid out more simply than the PDF.
    fn docx(&self, today: &str) -> Vec<u8>;

    /// What to call its PDF, without the extension.
    fn export_name(&self) -> String;

    fn set_details(&mut self, details: Details) {
        *self.name() = details.name;
        *self.contact() = details.contact;
    }

    /// For files, which people may read or edit.
    fn to_json_pretty(&self) -> String {
        serde_json::to_string_pretty(self).expect("a document always serialises") + "\n"
    }
}

impl Doc for Cv {
    fn name(&mut self) -> &mut String {
        &mut self.name
    }

    fn contact(&mut self) -> &mut Vec<String> {
        &mut self.contact
    }

    fn details(&self) -> Details {
        Details { name: self.name.clone(), contact: self.contact.clone() }
    }

    fn look(&self) -> &Look {
        &self.look
    }

    fn look_mut(&mut self) -> &mut Look {
        &mut self.look
    }

    fn own_details(&self) -> bool {
        self.own_details
    }

    fn set_own_details(&mut self, own: bool) {
        self.own_details = own;
    }

    fn into_content(self) -> Content {
        Content::Cv(self)
    }

    fn as_cv(&mut self) -> Option<&mut Cv> {
        Some(self)
    }

    fn to_json_pretty(&self) -> String {
        let mut cv = self.clone();
        crate::links::unlink_all(&mut cv);
        serde_json::to_string_pretty(&cv).expect("a document always serialises") + "\n"
    }

    fn prose(&mut self, visit: &mut dyn FnMut(Spot, &mut String)) {
        crate::prose::cv(self, visit);
    }

    fn hints(&self, pages: usize) -> Vec<Hint> {
        crate::hints::cv(self, pages)
    }

    fn typst_files(&self, _: &str) -> Vec<File> {
        crate::typst::files(self)
    }

    fn docx(&self, _: &str) -> Vec<u8> {
        crate::docx::cv(self)
    }

    fn export_name(&self) -> String {
        format!("{}-CV", file_stem(&self.name, "My"))
    }
}

impl Employer {
    pub fn blank() -> Employer {
        Employer { roles: vec![Role::blank()], ..Default::default() }
    }
}

impl Bullets {
    fn plain(&self) -> Bullets {
        self.iter().map(|b| b.text.as_str()).collect()
    }
}

impl Role {
    /// What it says, whatever is hidden.
    pub(crate) fn plain(&self) -> Role {
        Role { hidden: false, bullets: self.bullets.plain(), ..self.clone() }
    }

    pub fn blank() -> Role {
        Role { until: PRESENT.into(), bullets: Bullets(vec![Bullet::default()]), ..Default::default() }
    }

    /// Whether nothing has been entered. The end date alone doesn't count, as new
    /// roles have one.
    pub(crate) fn is_empty(&self) -> bool {
        let fields = [&self.title, &self.from].into_iter();
        fields.chain(self.bullets.iter().map(|b| &b.text)).all(|s| s.trim().is_empty())
    }

    /// Whether any of it appears in the CV.
    pub(crate) fn shown(&self) -> bool {
        let fields = [&self.title, &self.from];
        !self.hidden && (fields.iter().any(|s| !s.trim().is_empty()) || self.bullets.iter().any(Bullet::shown))
    }
}

impl Employer {
    pub(crate) fn plain(&self) -> Employer {
        Employer {
            company: self.company.clone(),
            roles: self.roles.iter().map(Role::plain).collect(),
            ..Default::default()
        }
    }

    pub(crate) fn is_empty(&self) -> bool {
        self.company.trim().is_empty() && self.roles.iter().all(Role::is_empty)
    }
}

impl Skill {
    pub(crate) fn is_empty(&self) -> bool {
        self.label.trim().is_empty() && self.items.trim().is_empty()
    }
}

impl Body {
    /// The id in the form of the first field of item `j`, in section `i`.
    pub fn field(&self, i: usize, j: usize) -> String {
        match self {
            Body::Employment { .. } => format!("s{i}-e{j}-company"),
            Body::Entries { .. } => format!("s{i}-e{j}-title"),
            Body::Skills { .. } => format!("s{i}-k{j}"),
            Body::Text { .. } => format!("s{i}-text"),
        }
    }
}

impl Section {
    /// Whether there is nothing under its title.
    pub(crate) fn is_empty(&self) -> bool {
        match &self.body {
            Body::Employment { employers } => employers.iter().all(Employer::is_empty),
            Body::Entries { entries } => entries.iter().all(Entry::is_empty),
            Body::Skills { skills, .. } => skills.iter().all(Skill::is_empty),
            Body::Text { text } => text.trim().is_empty(),
        }
    }

    /// Whether it has the same title and kind of contents.
    pub(crate) fn is_like(&self, other: &Section) -> bool {
        self.title.trim().to_lowercase() == other.title.trim().to_lowercase()
            && std::mem::discriminant(&self.body) == std::mem::discriminant(&other.body)
    }

    /// Fold or unfold it and everything in it.
    pub fn fold(&mut self, collapsed: bool) {
        self.collapsed = collapsed;
        match &mut self.body {
            Body::Employment { employers } => employers.iter_mut().for_each(|e| e.collapsed = collapsed),
            Body::Entries { entries } => entries.iter_mut().for_each(|e| e.collapsed = collapsed),
            Body::Skills { .. } | Body::Text { .. } => {}
        }
    }
}

impl Entry {
    pub(crate) fn plain(&self) -> Entry {
        Entry { hidden: false, collapsed: false, link: None, bullets: self.bullets.plain(), ..self.clone() }
    }

    fn fields(&self) -> [&String; 5] {
        [&self.title, &self.organisation, &self.from, &self.until, &self.note]
    }

    /// Whether nothing has been entered.
    pub(crate) fn is_empty(&self) -> bool {
        self.fields().into_iter().chain(self.bullets.iter().map(|b| &b.text)).all(|s| s.trim().is_empty())
    }

    /// Whether any of it appears in the CV.
    pub(crate) fn shown(&self) -> bool {
        !self.hidden && (self.fields().iter().any(|s| !s.trim().is_empty()) || self.bullets.iter().any(Bullet::shown))
    }
}

/// Text made safe to use in a file name.
pub fn file_stem(text: &str, fallback: &str) -> String {
    let words: Vec<&str> = text.split(|c: char| !c.is_alphanumeric()).filter(|w| !w.is_empty()).collect();
    if words.is_empty() { fallback.into() } else { words.join("-").chars().take(60).collect() }
}

/// Whether a contact item looks like an email address or phone number.
pub(crate) fn is_private_contact(s: &str) -> bool {
    let digits = s.chars().filter(char::is_ascii_digit).count();
    let letters = s.chars().filter(|c| c.is_alphabetic()).count();
    let web = s.contains("://");
    (s.contains('@') && !web) || (digits >= 7 && letters <= 6 && !web)
}

/// Read `2024-04` as a year and month.
pub fn parse_month(s: &str) -> Option<(u16, u8)> {
    let (y, m) = s.split_once('-')?;
    let digits = |s: &str| s.bytes().all(|b| b.is_ascii_digit());
    if y.len() != 4 || m.len() != 2 || !digits(y) || !digits(m) {
        return None;
    }
    let m: u8 = m.parse().ok()?;
    (1..=12).contains(&m).then_some((y.parse().ok()?, m))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn json_round_trips() {
        for cv in [Cv::example(), Cv::blank()] {
            assert_eq!(Cv::from_json(&cv.to_json()), Ok(cv.clone()));
            assert_eq!(Cv::from_json(&cv.to_json_pretty()), Ok(cv));
        }
    }

    #[test]
    fn explains_files_it_cannot_open() {
        assert_eq!(Cv::from_json("hello"), Err(LoadError::NotCavy));
        assert_eq!(Cv::from_json("{}"), Err(LoadError::NotCavy));
        assert_eq!(Cv::from_json(r#"{"format":"other","version":1}"#), Err(LoadError::NotCavy));
        assert_eq!(Cv::from_json(r#"{"format":"cavy","version":99,"new":[]}"#), Err(LoadError::TooNew));
        assert!(matches!(
            Cv::from_json(r#"{"format":"cavy","version":1,"sections":[{"kind":"nope"}]}"#),
            Err(LoadError::Damaged(_))
        ));
    }

    #[test]
    fn hidden_bullets() {
        let json = r#"{"title":"T","bullets":["a","b","c"],"hidden_bullets":[1]}"#;
        let role: Role = serde_json::from_str(json).unwrap();
        assert_eq!(role.bullets.iter().map(Bullet::shown).collect::<Vec<_>>(), [true, false, true]);
        assert_eq!(serde_json::to_string(&role).unwrap(), json);
        // Positions that don't exist are ignored.
        let odd: Entry = serde_json::from_str(r#"{"bullets":["a"],"hidden_bullets":[7,0,0]}"#).unwrap();
        assert_eq!(odd.bullets, Bullets(vec![Bullet { text: "a".into(), hidden: true }]));

        let mut cv = Cv::example();
        let Body::Employment { employers } = &mut cv.sections[0].body else { panic!() };
        employers[0].roles[0].bullets[1].hidden = true;
        assert_eq!(Cv::from_json(&cv.to_json()), Ok(cv.clone()));
        assert!(cv.to_json().contains("Cut infrastructure"));
        assert!(!cv.for_sharing(true).to_json().contains("Cut infrastructure"));
    }

    #[test]
    fn skill_columns() {
        for (json, want) in [("true", 3), ("false", 0), ("0", 0), ("1", 0), ("2", 2), ("3", 3), ("200", 3)] {
            let json = format!(r#"{{"format":"cavy","version":1,"sections":[{{"kind":"skills","columns":{json}}}]}}"#);
            let cv = Cv::from_json(&json).unwrap();
            assert_eq!(cv.sections[0].body, Body::Skills { skills: vec![], columns: want }, "{json}");
            assert_eq!(Cv::from_json(&cv.to_json()), Ok(cv));
        }
    }

    #[test]
    fn months() {
        assert_eq!(parse_month("2024-04"), Some((2024, 4)));
        for bad in ["2024", "2024-13", "2024-00", "2024-4", "+024-04", "present", "", "2024-04-01"] {
            assert_eq!(parse_month(bad), None, "{bad}");
        }
    }

    #[test]
    fn sharing_leaves_out_private_contact() {
        let mut cv = Cv::blank();
        cv.contact = ["sam@example.com", "+44 7700 900123", "Exampleton, England", "https://example.com/@sam/12345678"]
            .map(String::from)
            .to_vec();
        assert_eq!(cv.for_sharing(false).contact, ["Exampleton, England", "https://example.com/@sam/12345678"]);
    }

    #[test]
    fn sharing_leaves_out_hidden_items() {
        let mut cv = Cv::example();
        assert_eq!(cv.for_sharing(true), cv);
        cv.sections[1].hidden = true;
        let Body::Employment { employers } = &mut cv.sections[0].body else { panic!() };
        employers[0].roles[0].hidden = true;
        employers[1].hidden = true;
        let Body::Entries { entries } = &mut cv.sections[2].body else { panic!() };
        entries[0].hidden = true;
        let json = cv.for_sharing(true).to_json();
        for gone in ["Tidepool", "Lead a team", "Research Software Engineer", "Partial Failure", "hidden"] {
            assert!(!json.contains(gone), "{gone}");
        }
    }

    #[test]
    fn file_stems() {
        let mut cv = Cv::blank();
        assert_eq!(cv.export_name(), "My-CV");
        cv.name = " Zoë O'Neil / ../x ".into();
        assert_eq!(cv.export_name(), "Zoë-O-Neil-x-CV");
    }
}
