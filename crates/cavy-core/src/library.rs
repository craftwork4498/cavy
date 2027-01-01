//! A person's documents, as kept in the browser and in backup files.

use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::letter::{self, Letter};
use crate::model::{self, Cv, Details, Doc, LoadError, VERSION};

const BACKUP_FORMAT: &str = "cavy-backup";

/// Any kind of document. Its name here is also its key in stored documents.
#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Content {
    Cv(Cv),
    Letter(Letter),
}

/// Do the same to either kind.
macro_rules! either {
    ($content:expr, $doc:ident => $do:expr) => {
        match $content {
            Content::Cv($doc) => $do,
            Content::Letter($doc) => $do,
        }
    };
}

impl Content {
    /// Read a saved file of either kind.
    pub fn from_json(json: &str) -> Result<Content, LoadError> {
        Content::from_value(serde_json::from_str(json).map_err(|_| LoadError::NotCavy)?)
    }

    /// Read a file of either kind, or a CV from another tool in JSON Resume.
    pub fn open(json: &str) -> Result<Content, LoadError> {
        let json = serde_json::from_str(json).map_err(|_| LoadError::NotCavy)?;
        match crate::json_resume::read(&json) {
            Some(cv) => Ok(Content::Cv(cv)),
            None => Content::from_value(json),
        }
    }

    fn from_value(json: Value) -> Result<Content, LoadError> {
        let is_letter = json["format"] == letter::FORMAT;
        if !is_letter && json["format"] != model::FORMAT {
            return Err(LoadError::NotCavy);
        }
        if json["version"].as_u64().ok_or(LoadError::NotCavy)? > u64::from(VERSION) {
            return Err(LoadError::TooNew);
        }
        Ok(if is_letter { Content::Letter(Letter::from_value(json)?) } else { Content::Cv(Cv::from_value(json)?) })
    }

    pub fn details(&self) -> Details {
        either!(self, d => d.details())
    }

    pub fn set_details(&mut self, details: Details) {
        either!(self, d => d.set_details(details))
    }

    pub fn own_details(&self) -> bool {
        either!(self, d => d.own_details())
    }

    pub fn set_own_details(&mut self, own: bool) {
        either!(self, d => d.set_own_details(own))
    }

    /// This document, if it is a CV.
    pub fn as_cv(&mut self) -> Option<&mut Cv> {
        either!(self, d => d.as_cv())
    }

    /// The parts written in sentences.
    pub fn passages(&self) -> Vec<crate::prose::Passage> {
        either!(self, d => crate::prose::passages(d))
    }

    pub fn to_json_pretty(&self) -> String {
        either!(self, d => d.to_json_pretty())
    }
}

/// A document in the library: its content and what we know about it.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Document {
    /// What its owner calls it. Not part of the content, so it is never shared.
    pub title: String,
    /// Milliseconds since 1970.
    pub edited: f64,
    own_details: bool,
    #[serde(flatten)]
    pub content: Content,
}

#[derive(Deserialize)]
struct RawDocument {
    #[serde(default)]
    title: String,
    #[serde(default)]
    edited: f64,
    #[serde(default)]
    own_details: bool,
    #[serde(alias = "letter")]
    cv: Value,
}

impl RawDocument {
    fn read(self) -> Result<Document, LoadError> {
        let mut content = Content::from_value(self.cv)?;
        content.set_own_details(self.own_details);
        Ok(Document::new(self.title, self.edited, content))
    }
}

impl Document {
    pub fn new(title: String, edited: f64, content: Content) -> Document {
        Document { title, edited, own_details: content.own_details(), content }
    }

    pub fn from_json(json: &str) -> Result<Document, LoadError> {
        serde_json::from_str::<RawDocument>(json).map_err(|_| LoadError::NotCavy)?.read()
    }

    pub fn to_json(&self) -> String {
        serde_json::to_string(self).expect("a document always serialises")
    }
}

/// Everything someone has made, in one file.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Backup {
    pub format: String,
    pub version: u32,
    pub details: Details,
    pub documents: Vec<Document>,
}

impl Backup {
    pub fn new(details: Details, documents: Vec<Document>) -> Backup {
        Backup { format: BACKUP_FORMAT.into(), version: VERSION, details, documents }
    }

    /// Whether a file is meant to be a backup, rather than a single CV.
    pub fn is_backup(json: &str) -> bool {
        serde_json::from_str::<Value>(json).is_ok_and(|v| v["format"] == BACKUP_FORMAT)
    }

    pub fn from_json(json: &str) -> Result<Backup, LoadError> {
        #[derive(Deserialize)]
        struct Header {
            version: u32,
        }
        #[derive(Deserialize)]
        struct Raw {
            #[serde(default)]
            details: Details,
            documents: Vec<RawDocument>,
        }
        let damaged = |e: serde_json::Error| LoadError::Damaged(e.to_string());
        if !Backup::is_backup(json) {
            return Err(LoadError::NotCavy);
        }
        if serde_json::from_str::<Header>(json).map_err(damaged)?.version > VERSION {
            return Err(LoadError::TooNew);
        }
        let raw: Raw = serde_json::from_str(json).map_err(damaged)?;
        let documents = raw.documents.into_iter().map(RawDocument::read).collect::<Result<_, _>>()?;
        Ok(Backup::new(raw.details, documents))
    }

    pub fn to_json_pretty(&self) -> String {
        serde_json::to_string_pretty(self).expect("a backup always serialises") + "\n"
    }
}

/// `title`, or `title 2` and so on if it is taken.
pub fn unique_title(title: &str, taken: &[String]) -> String {
    let mut out = title.to_owned();
    let mut n = 2;
    while taken.contains(&out) {
        out = format!("{title} {n}");
        n += 1;
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn document(own_details: bool) -> Document {
        Document::new("Engineer CV".into(), 1.8e12, Cv { own_details, ..Cv::example() }.into_content())
    }

    fn letter() -> Document {
        Document::new("Acme".into(), 1.8e12, Letter { own_details: true, ..Letter::starter() }.into_content())
    }

    #[test]
    fn documents_round_trip() {
        for own in [true, false] {
            assert_eq!(Document::from_json(&document(own).to_json()), Ok(document(own)));
        }
        assert_eq!(Document::from_json(&letter().to_json()), Ok(letter()));
        assert_eq!(Document::from_json("{}"), Err(LoadError::NotCavy));
        let newer = document(true).to_json().replace("\"version\":1", "\"version\":9");
        assert_eq!(Document::from_json(&newer), Err(LoadError::TooNew));
    }

    #[test]
    fn backups_round_trip() {
        let backup = Backup::new(Cv::example().details(), vec![document(true), letter(), document(false)]);
        let json = backup.to_json_pretty();
        assert_eq!(Backup::from_json(&json), Ok(backup));
        assert!(!Backup::is_backup(&Cv::example().to_json()));
        assert_eq!(Backup::from_json(&Cv::example().to_json()), Err(LoadError::NotCavy));
        assert_eq!(Backup::from_json(r#"{"format":"cavy-backup","version":9}"#), Err(LoadError::TooNew));
    }

    #[test]
    fn files_of_either_kind_open() {
        for content in [Cv::example().into_content(), Letter::starter().into_content()] {
            assert_eq!(Content::from_json(&content.to_json_pretty()), Ok(content));
        }
        assert_eq!(Content::from_json(r#"{"format":"cavy-letter","version":9}"#), Err(LoadError::TooNew));
        assert_eq!(Content::from_json(r#"{"format":"other","version":1}"#), Err(LoadError::NotCavy));
    }

    #[test]
    fn files_leave_out_what_belongs_to_the_library() {
        let json = document(true).content.to_json_pretty();
        assert!(!json.contains("own_details") && !json.contains("Engineer CV"));
    }

    #[test]
    fn details_are_set_once_they_are_real() {
        assert!(!Cv::example().details().is_set());
        assert!(!Cv::blank().details().is_set());
        assert!(Details { name: "Ada".into(), contact: vec![] }.is_set());
    }

    #[test]
    fn titles() {
        let taken = ["CV".to_owned(), "CV 2".to_owned()];
        assert_eq!(unique_title("CV", &taken), "CV 3");
        assert_eq!(unique_title("Other", &taken), "Other");
    }
}
