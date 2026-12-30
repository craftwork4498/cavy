//! The document being edited, with undo and autosave.
//!
//! Typing changes [`Store::doc`] but leaves the form alone, so that inputs keep
//! their focus. Changes to the shape of the CV, such as adding a role, also
//! bump [`Store::shape`], which rebuilds the form from the data.

use std::sync::Arc;

use cavy_core::{Cv, Details, Doc, Document};
use leptos::prelude::*;

use crate::browser::*;
use crate::library;

const MAX_UNDO: usize = 200;

/// Finds part of a document. It may be gone by the time an event arrives.
pub type At<T, D = Cv> = Arc<dyn Fn(&mut D) -> Option<&mut T> + Send + Sync>;

#[derive(Clone, Debug)]
pub struct Focus {
    pub id: String,
    pub caret: Option<u32>,
}

impl From<String> for Focus {
    fn from(id: String) -> Focus {
        Focus { id, caret: None }
    }
}

struct History<D> {
    past: Vec<D>,
    future: Vec<D>,
    /// The field last typed in, and when, to undo a burst of typing at once.
    typing: Option<(String, f64)>,
}

pub struct Store<D: Doc = Cv> {
    pub doc: RwSignal<D>,
    pub shape: RwSignal<u32>,
    pub can_undo: RwSignal<bool>,
    pub can_redo: RwSignal<bool>,
    /// False once the browser refuses to store the CV.
    pub saved: RwSignal<bool>,
    history: StoredValue<History<D>>,
    pub title: RwSignal<String>,
    target: StoredValue<Target>,
    /// The shared details as last seen here, to save them only when changed.
    shared: StoredValue<Details>,
    /// What is being dragged: a list's id and an index into it.
    pub dragged: StoredValue<Option<(String, usize)>>,
}

/// What a store edits, and so where it saves.
#[derive(Clone, PartialEq)]
pub enum Target {
    Document(String),
    /// Only the shared name and contact details.
    Details,
}

// Derived versions would need `D` to be `Copy`, which only its signals are.
impl<D: Doc> Clone for Store<D> {
    fn clone(&self) -> Self {
        *self
    }
}

impl<D: Doc> Copy for Store<D> {}

impl<D: Doc> Store<D> {
    pub fn new(target: Target, title: String, doc: D) -> Store<D> {
        Store {
            doc: RwSignal::new(doc),
            shape: RwSignal::new(0),
            can_undo: RwSignal::new(false),
            can_redo: RwSignal::new(false),
            saved: RwSignal::new(true),
            history: StoredValue::new(History { past: vec![], future: vec![], typing: None }),
            title: RwSignal::new(title),
            target: StoredValue::new(target),
            shared: StoredValue::new(library::details().unwrap_or_default()),
            dragged: StoredValue::new(None),
        }
    }

    /// The other CVs in this browser, by title.
    pub fn other_cvs(self) -> Vec<(String, Cv)> {
        match self.target.get_value() {
            Target::Document(id) => library::other_cvs(&id),
            Target::Details => vec![],
        }
    }

    /// Change text the user is typing in the field called `field`.
    pub fn type_in(self, field: &str, f: impl FnOnce(&mut D)) {
        let now = now_ms();
        let same =
            self.history.with_value(|h| h.typing.as_ref().is_some_and(|(last, at)| last == field && now - at < 1500.0));
        if !same {
            self.remember();
        }
        self.history.update_value(|h| h.typing = Some((field.into(), now)));
        self.doc.update(f);
        self.autosave();
    }

    /// Change the shape of the CV, then focus something.
    pub fn change(self, focus: Option<Focus>, f: impl FnOnce(&mut D)) {
        self.remember();
        self.doc.update(f);
        self.autosave();
        self.rebuild(focus);
    }

    /// Fold or unfold: not worth saving or undoing.
    pub fn fold(self, focus: String, f: impl FnOnce(&mut D)) {
        self.doc.update_untracked(f);
        self.rebuild(Some(focus.into()));
    }

    pub fn undo(self) {
        self.step(|h| &mut h.past, |h| &mut h.future);
    }

    pub fn redo(self) {
        self.step(|h| &mut h.future, |h| &mut h.past);
    }

    fn step(self, from: fn(&mut History<D>) -> &mut Vec<D>, to: fn(&mut History<D>) -> &mut Vec<D>) {
        let current = self.doc.get_untracked();
        let mut target = None;
        self.history.update_value(|h| {
            if let Some(cv) = from(h).pop() {
                to(h).push(current);
                h.typing = None;
                target = Some(cv);
            }
        });
        if let Some(cv) = target {
            self.doc.set(cv);
            self.autosave();
            let focused = document().active_element().map(|e| e.id()).filter(|id| !id.is_empty());
            self.rebuild(focused.map(Focus::from));
        }
        self.update_buttons();
    }

    fn remember(self) {
        let cv = self.doc.get_untracked();
        self.history.update_value(|h| {
            h.past.push(cv);
            if h.past.len() > MAX_UNDO {
                h.past.remove(0);
            }
            h.future.clear();
            h.typing = None;
        });
        self.update_buttons();
    }

    fn update_buttons(self) {
        self.history.with_value(|h| {
            self.can_undo.set(!h.past.is_empty());
            self.can_redo.set(!h.future.is_empty());
        });
    }

    pub fn autosave(self) {
        let doc = self.doc.get_untracked();
        if !doc.own_details() {
            let details = doc.details();
            if self.shared.with_value(|s| *s != details) {
                library::save_details(&details);
                self.shared.set_value(details);
            }
        }
        if let Target::Document(id) = self.target.get_value() {
            let document = Document::new(self.title.get_untracked(), now_ms(), doc.into_content());
            self.saved.set(library::put(&id, &document));
        }
    }

    /// Follow a change to the shared details made in another tab.
    pub fn details_changed_elsewhere(self) {
        let Some(details) = library::details() else { return };
        self.shared.set_value(details.clone());
        if !self.doc.with_untracked(|cv| cv.own_details() || cv.details() == details) {
            self.doc.update(|cv| cv.set_details(details));
            let focused = document().active_element().map(|e| e.id()).filter(|id| !id.is_empty());
            self.rebuild(focused.map(Focus::from));
        }
    }

    fn rebuild(self, focus: Option<Focus>) {
        let scroll = |f: &dyn Fn(&web_sys::Element)| {
            if let Some(el) = document().get_element_by_id("form") {
                f(&el);
            }
        };
        let mut top = 0;
        if let Some(el) = document().get_element_by_id("form") {
            top = el.scroll_top();
        }
        self.shape.update(|n| *n += 1);
        after_layout(move || {
            fit_all();
            scroll(&|el| el.set_scroll_top(top));
            if let Some(Focus { id, caret }) = focus
                && let Some(el) = by_id::<web_sys::HtmlElement>(&id)
            {
                let _ = el.focus();
                if let (Some(at), Some(text)) = (caret, by_id::<web_sys::HtmlTextAreaElement>(&id)) {
                    let _ = text.set_selection_range(at, at);
                }
            }
        });
    }
}
