//! The document being edited, with undo and autosave.
//!
//! Typing changes [`Store::doc`] but leaves the form alone, so that inputs keep
//! their focus. Changes to the shape of the CV, such as adding a role, also
//! bump [`Store::shape`], which rebuilds the form from the data.

use std::collections::{BTreeMap, HashMap};
use std::sync::Arc;

use cavy_core::copy::{Piece, Place};
use cavy_core::links::{self, Forgotten};
use cavy_core::{Content, Cv, Details, Doc, Document};
use leptos::prelude::*;

use crate::browser::*;
use crate::library::{self, OtherCv};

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
    /// Each with the value of `now` when it was current.
    past: Vec<(D, u32)>,
    future: Vec<(D, u32)>,
    /// Counts changes from other tabs.
    now: u32,
    /// When each linked item was last changed by another tab. Steps from before
    /// that must not bring its old text back.
    elsewhere: BTreeMap<String, u32>,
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
    /// Linked items as last saved here, to carry only changes to other CVs.
    linked: StoredValue<BTreeMap<String, Piece>>,
    memory: StoredValue<library::Memory>,
    /// Whether the design card is open, which rebuilding the form would forget.
    pub design_open: RwSignal<bool>,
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
    pub fn new(target: Target, title: String, mut doc: D) -> Store<D> {
        Store {
            linked: StoredValue::new(doc.as_cv().map(|cv| links::linked(cv)).unwrap_or_default()),
            memory: StoredValue::new(HashMap::new()),
            doc: RwSignal::new(doc),
            shape: RwSignal::new(0),
            can_undo: RwSignal::new(false),
            can_redo: RwSignal::new(false),
            saved: RwSignal::new(true),
            history: StoredValue::new(History {
                past: vec![],
                future: vec![],
                now: 0,
                elsewhere: BTreeMap::new(),
                typing: None,
            }),
            title: RwSignal::new(title),
            target: StoredValue::new(target),
            shared: StoredValue::new(library::details().unwrap_or_default()),
            design_open: RwSignal::new(false),
            dragged: StoredValue::new(None),
        }
    }

    /// The other CVs in this browser.
    pub fn other_cvs(self) -> Vec<OtherCv> {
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

    fn step(self, from: fn(&mut History<D>) -> &mut Vec<(D, u32)>, to: fn(&mut History<D>) -> &mut Vec<(D, u32)>) {
        let current = self.doc.get_untracked();
        let mut target = None;
        self.history.update_value(|h| {
            if let Some((mut doc, when)) = from(h).pop() {
                if let Some(cv) = doc.as_cv() {
                    self.linked.with_value(|now| {
                        for (link, piece) in now.iter().filter(|(l, _)| h.elsewhere.get(*l).is_some_and(|w| *w > when))
                        {
                            links::follow(cv, link, piece, &mut Forgotten::default());
                        }
                    });
                }
                let now = h.now;
                to(h).push((current, now));
                h.typing = None;
                target = Some(doc);
            }
        });
        if let Some(mut doc) = target {
            // An item that comes back may have been edited elsewhere meanwhile.
            if let (Some(cv), Target::Document(id)) = (doc.as_cv(), self.target.get_value()) {
                self.linked.with_value(|now| library::pull(&id, cv, |link| !now.contains_key(link)));
            }
            self.doc.set(doc);
            self.autosave();
            let focused = document().active_element().map(|e| e.id()).filter(|id| !id.is_empty());
            self.rebuild(focused.map(Focus::from));
        }
        self.update_buttons();
    }

    fn remember(self) {
        let cv = self.doc.get_untracked();
        self.history.update_value(|h| {
            let now = h.now;
            h.past.push((cv, now));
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
        let mut doc = self.doc.get_untracked();
        if !doc.own_details() {
            let details = doc.details();
            if self.shared.with_value(|s| *s != details) {
                library::save_details(&details);
                self.shared.set_value(details);
            }
        }
        if let Target::Document(id) = self.target.get_value() {
            let linked = doc.as_cv().map(|cv| links::linked(cv)).unwrap_or_default();
            let document = Document::new(self.title.get_untracked(), now_ms(), doc.into_content());
            let mut saved = library::put(&id, &document);
            let before = self.linked.with_value(Clone::clone);
            for (link, piece) in linked.iter().filter(|(l, p)| before.get(*l).is_some_and(|old| old != *p)) {
                self.memory.update_value(|m| saved &= library::push(&id, link, piece, m));
            }
            self.linked.set_value(linked);
            self.saved.set(saved);
        }
    }

    /// Add items to a place in this CV, or find them here, and keep them the same
    /// as in the CVs they come from. Returns where the first one is.
    pub fn link(self, place: Place, items: Vec<(String, Piece)>) {
        let mut doc = self.doc.get_untracked();
        let Some(cv) = doc.as_cv() else { return };
        let mut first = None;
        for (from, piece) in items {
            let mine = links::find(cv, &piece).and_then(|(_, link)| link);
            let link = mine.or_else(|| piece.link().map(str::to_owned)).unwrap_or_else(library::new_id);
            library::join(&from, &piece, &link);
            let spot = links::join(cv, place, piece, &link);
            first = first.or(spot);
        }
        let focus = first.and_then(|(i, j)| Some(cv.sections.get(i)?.body.field(i, j).into()));
        self.change(focus, |d| *d = doc);
    }

    /// Follow a change to this document made in another tab, if all it did was
    /// edit or link items that both tabs have.
    pub fn linked_items_changed_elsewhere(self) -> bool {
        let Target::Document(id) = self.target.get_value() else { return false };
        let Some(Document { title, content: Content::Cv(theirs), .. }) = library::open(&id) else { return false };
        let mut doc = self.doc.get_untracked();
        let Some(cv) = doc.as_cv() else { return false };
        let linked = links::linked(&theirs);
        links::take_items(cv, &theirs);
        // Files leave out links, which may be all that changed.
        if title != self.title.get_untracked() || cv.to_json_pretty() != theirs.to_json_pretty() {
            return false;
        }
        links::take_links(cv, &theirs);
        // Otherwise undoing something here would undo it there too.
        self.history.update_value(|h| {
            h.now += 1;
            let before = self.linked.with_value(Clone::clone);
            let changed = linked.iter().filter(|(l, p)| before.get(*l) != Some(p));
            h.elsewhere.extend(changed.map(|(l, _)| (l.clone(), h.now)));
        });
        self.linked.set_value(linked);
        self.doc.set(doc);
        let focused = document().active_element().map(|e| e.id()).filter(|id| !id.is_empty());
        self.rebuild(focused.map(Focus::from));
        true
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
