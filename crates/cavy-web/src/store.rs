//! The CV being edited, with undo and autosave.
//!
//! Typing changes [`Store::cv`] but leaves the form alone, so that inputs keep
//! their focus. Changes to the shape of the CV, such as adding a role, also
//! bump [`Store::shape`], which rebuilds the form from the data.

use std::sync::Arc;

use cavy_core::Cv;
use leptos::prelude::*;

use crate::browser::*;

const SAVED: &str = "cavy.cv";
const UNREADABLE: &str = "cavy.cv.unreadable";
const MAX_UNDO: usize = 200;

/// Finds part of a CV. It may be gone by the time an event arrives.
pub type At<T> = Arc<dyn Fn(&mut Cv) -> Option<&mut T> + Send + Sync>;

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

#[derive(Default)]
struct History {
    past: Vec<Cv>,
    future: Vec<Cv>,
    /// The field last typed in, and when, to undo a burst of typing at once.
    typing: Option<(String, f64)>,
}

#[derive(Clone, Copy)]
pub struct Store {
    pub cv: RwSignal<Cv>,
    pub shape: RwSignal<u32>,
    pub can_undo: RwSignal<bool>,
    pub can_redo: RwSignal<bool>,
    /// False once the browser refuses to store the CV.
    pub saved: RwSignal<bool>,
    history: StoredValue<History>,
    /// What is being dragged: a list's id and an index into it.
    pub dragged: StoredValue<Option<(String, usize)>>,
}

/// What was in this browser from last time.
pub enum Saved {
    Nothing,
    Cv(Cv),
    Unreadable,
}

pub fn saved_cv() -> Saved {
    let Some(json) = load(SAVED) else { return Saved::Nothing };
    match Cv::from_json(&json) {
        Ok(cv) => Saved::Cv(cv),
        Err(_) => {
            // Keep it, since the next edit would overwrite it.
            save(UNREADABLE, &json);
            Saved::Unreadable
        }
    }
}

/// Save a CV for the editor to find when it opens.
pub fn save_cv(cv: &Cv) -> bool {
    save(SAVED, &cv.to_json())
}

pub fn forget_cv() {
    forget(SAVED);
    forget(UNREADABLE);
}

impl Store {
    pub fn new(cv: Cv) -> Store {
        Store {
            cv: RwSignal::new(cv),
            shape: RwSignal::new(0),
            can_undo: RwSignal::new(false),
            can_redo: RwSignal::new(false),
            saved: RwSignal::new(true),
            history: StoredValue::new(History::default()),
            dragged: StoredValue::new(None),
        }
    }

    /// Change text the user is typing in the field called `field`.
    pub fn type_in(self, field: &str, f: impl FnOnce(&mut Cv)) {
        let now = now_ms();
        let same =
            self.history.with_value(|h| h.typing.as_ref().is_some_and(|(last, at)| last == field && now - at < 1500.0));
        if !same {
            self.remember();
        }
        self.history.update_value(|h| h.typing = Some((field.into(), now)));
        self.cv.update(f);
        self.autosave();
    }

    /// Change the shape of the CV, then focus something.
    pub fn change(self, focus: Option<Focus>, f: impl FnOnce(&mut Cv)) {
        self.remember();
        self.cv.update(f);
        self.autosave();
        self.rebuild(focus);
    }

    /// Fold or unfold: not worth saving or undoing.
    pub fn fold(self, focus: String, f: impl FnOnce(&mut Cv)) {
        self.cv.update_untracked(f);
        self.rebuild(Some(focus.into()));
    }

    pub fn undo(self) {
        self.step(|h| &mut h.past, |h| &mut h.future);
    }

    pub fn redo(self) {
        self.step(|h| &mut h.future, |h| &mut h.past);
    }

    fn step(self, from: fn(&mut History) -> &mut Vec<Cv>, to: fn(&mut History) -> &mut Vec<Cv>) {
        let current = self.cv.get_untracked();
        let mut target = None;
        self.history.update_value(|h| {
            if let Some(cv) = from(h).pop() {
                to(h).push(current);
                h.typing = None;
                target = Some(cv);
            }
        });
        if let Some(cv) = target {
            self.cv.set(cv);
            self.autosave();
            let focused = document().active_element().map(|e| e.id()).filter(|id| !id.is_empty());
            self.rebuild(focused.map(Focus::from));
        }
        self.update_buttons();
    }

    fn remember(self) {
        let cv = self.cv.get_untracked();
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

    fn autosave(self) {
        self.saved.set(self.cv.with_untracked(save_cv));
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
