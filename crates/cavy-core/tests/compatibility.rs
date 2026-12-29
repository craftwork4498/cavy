//! Files and links in every format we have used must keep opening, with nothing
//! lost. See `fixtures/v1/README.md`.

use cavy_core::share::{self, Shared};
use cavy_core::{Backup, Content, Cv, Document};
use serde_json::Value;

macro_rules! v1 {
    ($name:literal) => {
        include_str!(concat!("fixtures/v1/", $name))
    };
}

/// The same data, so that a field we no longer know shows up as missing.
fn assert_same(ours: &str, fixture: &str) {
    let read = |json| serde_json::from_str::<Value>(json).unwrap();
    assert_eq!(read(ours), read(fixture));
}

#[test]
fn files() {
    for fixture in [v1!("cv.json"), v1!("cv-minimal.json"), v1!("letter.json")] {
        assert_same(&Content::from_json(fixture).unwrap().to_json_pretty(), fixture);
    }
}

#[test]
fn stored_documents_and_backups() {
    for fixture in [v1!("stored-cv.json"), v1!("stored-letter.json")] {
        assert_same(&Document::from_json(fixture).unwrap().to_json(), fixture);
    }
    assert_same(&Backup::from_json(v1!("backup.json")).unwrap().to_json_pretty(), v1!("backup.json"));
}

#[test]
fn share_links() {
    let cv = Cv::from_json(v1!("cv.json")).unwrap();
    assert_eq!(share::decode(v1!("link.txt").trim()), Ok(Shared::Open(cv)));
    // Only a browser can decrypt this one, so e2e/run.mjs opens it.
    let locked = v1!("link-with-password.txt").trim();
    let Ok(Shared::Locked(parts)) = share::decode(locked) else { panic!("should be locked") };
    assert_eq!(parts.encode(), locked);
}
