//! The documents kept in this browser.
//!
//! Each has its own localStorage entry, and there is no separate index to fall
//! out of step, or for two tabs to overwrite.

use std::collections::HashMap;

use cavy_core::copy::Piece;
use cavy_core::library::unique_title;
use cavy_core::links::{self, Forgotten};
use cavy_core::{Backup, Content, Cv, Details, Doc, Document};
use leptos::prelude::window;

use crate::browser::*;

const DOCUMENT: &str = "cavy.doc.";
pub const DETAILS: &str = "cavy.details";
const LAST: &str = "cavy.last";
/// Where the only CV was kept before there were several.
const OLD: &str = "cavy.cv";

pub struct Item {
    pub id: String,
    /// Missing if this version of the app can't read it.
    pub document: Option<Document>,
}

pub fn key(id: &str) -> String {
    format!("{DOCUMENT}{id}")
}

/// Every document, last edited first.
pub fn list() -> Vec<Item> {
    let mut items: Vec<Item> = keys(DOCUMENT)
        .into_iter()
        .filter_map(|key| {
            let document = Document::from_json(&load(&key)?).ok();
            Some(Item { id: key[DOCUMENT.len()..].to_owned(), document })
        })
        .collect();
    let edited = |i: &Item| i.document.as_ref().map_or(0.0, |d| d.edited);
    items.sort_by(|a, b| edited(b).total_cmp(&edited(a)));
    items
}

/// A document ready to edit or export, with the shared details filled in.
pub fn open(id: &str) -> Option<Document> {
    let mut document = Document::from_json(&load(&key(id))?).ok()?;
    if !document.content.own_details()
        && let Some(details) = details()
    {
        document.content.set_details(details);
    }
    Some(document)
}

#[derive(Clone)]
pub struct OtherCv {
    pub id: String,
    pub title: String,
    pub cv: Cv,
}

/// The CVs other than this one, last edited first.
pub fn other_cvs(id: &str) -> Vec<OtherCv> {
    let read = |i: Item| match i.document? {
        Document { title, content: Content::Cv(cv), .. } => Some(OtherCv { id: i.id, title, cv }),
        _ => None,
    };
    list().into_iter().filter(|i| i.id != id).filter_map(read).collect()
}

/// Change a CV that isn't open here. The date it was edited stays, because that
/// is about what its owner did to it. Returns false if there was no room.
fn edit_cv(id: &str, f: impl FnOnce(&mut Cv) -> bool) -> bool {
    let Some(mut d) = load(&key(id)).and_then(|raw| Document::from_json(&raw).ok()) else { return true };
    !d.content.as_cv().is_some_and(f) || put(id, &d)
}

/// Hidden parts to remember, by document and link.
pub type Memory = HashMap<(String, String), Forgotten>;

/// Carry an edit of a linked item to the other CVs that have it.
pub fn push(from: &str, link: &str, to: &Piece, memory: &mut Memory) -> bool {
    let has = |o: &OtherCv| links::linked(&o.cv).contains_key(link);
    other_cvs(from).iter().filter(|o| has(o)).fold(true, |saved, o| {
        let forgotten = memory.entry((o.id.clone(), link.to_owned())).or_default();
        edit_cv(&o.id, |cv| links::follow(cv, link, to, forgotten)) && saved
    })
}

/// Bring linked items up to date with the other CVs, after a time without them.
pub fn pull(id: &str, cv: &mut Cv, wanted: impl Fn(&str) -> bool) {
    let others = other_cvs(id);
    for link in links::linked(cv).into_keys().filter(|l| wanted(l)) {
        if let Some(piece) = others.iter().find_map(|o| links::linked(&o.cv).remove(&link)) {
            links::follow(cv, &link, &piece, &mut Forgotten::default());
        }
    }
}

/// Link an item in another CV, joining any items it was already linked with.
pub fn join(id: &str, piece: &Piece, link: &str) {
    edit_cv(id, |cv| {
        let Some((spot, _)) = links::find(cv, piece) else { return false };
        links::set_link(cv, spot, Some(link.to_owned()));
        true
    });
    if let Some(old) = piece.link().filter(|old| *old != link) {
        for other in list() {
            edit_cv(&other.id, |cv| links::rename(cv, old, link));
        }
    }
}

pub fn new_id() -> String {
    format!("{:x}{:04x}", now_ms() as u64, (js_sys::Math::random() * 65536.0) as u32)
}

pub fn put(id: &str, document: &Document) -> bool {
    save(&key(id), &document.to_json())
}

/// Add a document under a free title, and return its id.
pub fn add(title: &str, content: Content) -> Option<String> {
    let taken: Vec<String> = list().into_iter().filter_map(|i| Some(i.document?.title)).collect();
    let id = new_id();
    put(&id, &Document::new(unique_title(title, &taken), now_ms(), content)).then_some(id)
}

/// Remove a document, returning its stored form for [`restore`].
pub fn remove(id: &str) -> Option<String> {
    let raw = load(&key(id));
    forget(&key(id));
    raw
}

pub fn restore(id: &str, raw: &str) -> bool {
    save(&key(id), raw)
        && edit_cv(id, |cv| {
            pull(id, cv, |_| true);
            true
        })
}

/// The shared details, once someone has entered some.
pub fn details() -> Option<Details> {
    serde_json::from_str(&load(DETAILS)?).ok()
}

pub fn save_details(details: &Details) {
    if details.is_set() {
        save(DETAILS, &serde_json::to_string(details).expect("details serialise"));
    } else {
        forget(DETAILS);
    }
}

/// A new document that follows the shared details.
pub fn with_details<D: Doc>(mut doc: D) -> D {
    if let Some(details) = details() {
        doc.set_details(details);
    }
    doc
}

/// Add a document from a file. It keeps its own details if they differ from the
/// shared ones; the first file opened in a new browser provides them.
pub fn import(title: &str, mut content: Content) -> Option<String> {
    if let Some(cv) = content.as_cv() {
        links::unlink_all(cv);
    }
    match details() {
        Some(shared) => content.set_own_details(shared != content.details()),
        None => save_details(&content.details()),
    }
    add(title, content)
}

pub fn backup() -> Backup {
    let documents = list().into_iter().filter_map(|i| open(&i.id)).collect();
    Backup::new(details().unwrap_or_default(), documents)
}

/// Add everything in a backup that isn't already here. Returns how many were
/// added, or nothing if the browser ran out of space.
pub fn restore_backup(mut backup: Backup) -> Option<usize> {
    let mine: Vec<Document> = list().into_iter().filter_map(|i| open(&i.id)).collect();
    if details().is_none() {
        save_details(&backup.details);
    }
    let here: Vec<Cv> = other_cvs("").into_iter().map(|o| o.cv).collect();
    let mut cvs: Vec<&mut Cv> = backup.documents.iter_mut().filter_map(|d| d.content.as_cv()).collect();
    links::separate(&here, &mut cvs, new_id);
    let shared = details();
    let mut added = 0;
    for mut document in backup.documents {
        if mine
            .iter()
            .any(|m| m.title == document.title && m.content.to_json_pretty() == document.content.to_json_pretty())
        {
            continue;
        }
        if shared.as_ref().is_some_and(|s| *s != document.content.details()) {
            document.content.set_own_details(true);
        }
        add(&document.title, document.content)?;
        added += 1;
    }
    Some(added)
}

pub fn last_opened() -> Option<String> {
    load(LAST).filter(|id| load(&key(id)).is_some())
}

pub fn set_last_opened(id: &str) {
    save(LAST, id);
}

pub fn clear() {
    keys("cavy.").iter().for_each(|k| forget(k));
}

/// Move a CV from before there were several documents.
pub fn migrate() {
    let Some(json) = load(OLD) else { return };
    let moved = match Cv::from_json(&json) {
        Ok(cv) => {
            save_details(&cv.details());
            add("My CV", cv.into_content()).is_some()
        }
        // Keep it, in case a later version can read it.
        Err(_) => save("cavy.cv.unreadable", &json),
    };
    if moved {
        forget(OLD);
    }
}

fn keys(prefix: &str) -> Vec<String> {
    let Ok(Some(storage)) = window().local_storage() else { return vec![] };
    let count = storage.length().unwrap_or(0);
    (0..count).filter_map(|i| storage.key(i).ok()?).filter(|k| k.starts_with(prefix)).collect()
}
