//! A person's documents, as kept in the browser and in backup files.

use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::model::{Cv, Details, LoadError, VERSION};

const BACKUP_FORMAT: &str = "cavy-backup";

/// A document in the library: a CV and what we know about it.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Document {
    /// What its owner calls it. Not part of the CV, so it is never shared.
    pub title: String,
    /// Milliseconds since 1970.
    pub edited: f64,
    pub own_details: bool,
    pub cv: Cv,
}

#[derive(Deserialize)]
struct RawDocument {
    #[serde(default)]
    title: String,
    #[serde(default)]
    edited: f64,
    #[serde(default)]
    own_details: bool,
    cv: Value,
}

impl RawDocument {
    fn read(self) -> Result<Document, LoadError> {
        let mut cv = Cv::from_value(self.cv)?;
        cv.own_details = self.own_details;
        Ok(Document::new(self.title, self.edited, cv))
    }
}

impl Document {
    pub fn new(title: String, edited: f64, cv: Cv) -> Document {
        Document { title, edited, own_details: cv.own_details, cv }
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
        Document::new("Engineer CV".into(), 1.8e12, Cv { own_details, ..Cv::example() })
    }

    #[test]
    fn documents_round_trip() {
        for own in [true, false] {
            assert_eq!(Document::from_json(&document(own).to_json()), Ok(document(own)));
        }
        assert_eq!(Document::from_json("{}"), Err(LoadError::NotCavy));
        let newer = document(true).to_json().replace("\"version\":1", "\"version\":9");
        assert_eq!(Document::from_json(&newer), Err(LoadError::TooNew));
    }

    #[test]
    fn backups_round_trip() {
        let backup = Backup::new(Cv::example().details(), vec![document(true), document(false)]);
        let json = backup.to_json_pretty();
        assert_eq!(Backup::from_json(&json), Ok(backup));
        assert!(!Backup::is_backup(&Cv::example().to_json()));
        assert_eq!(Backup::from_json(&Cv::example().to_json()), Err(LoadError::NotCavy));
        assert_eq!(Backup::from_json(r#"{"format":"cavy-backup","version":9}"#), Err(LoadError::TooNew));
    }

    #[test]
    fn files_leave_out_what_belongs_to_the_library() {
        let json = document(true).cv.to_json();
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
