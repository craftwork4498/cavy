//! Keeps the form and the preview together: a click on the page goes to its
//! field, and going to a field shows its place on the page.

use cavy_core::hints::Hint;
use cavy_core::places::Place;
use leptos::prelude::*;
use wasm_bindgen::JsCast;
use web_sys::{Element, HtmlElement, HtmlInputElement, HtmlTextAreaElement};

use crate::browser::*;

/// A field, and the line in it if it has paragraphs.
#[derive(Clone, Debug, PartialEq)]
pub struct Spot {
    pub field: String,
    pub line: Option<usize>,
}

impl Spot {
    pub fn has(&self, place: &Place) -> bool {
        self.field == place.field && (place.line.is_none() || self.line == place.line)
    }
}

impl From<&Place> for Spot {
    fn from(p: &Place) -> Spot {
        Spot { field: p.field.clone(), line: p.line }
    }
}

/// What the preview needs to take part.
#[derive(Clone, Copy)]
pub struct Follow {
    /// Where the user is in the form.
    pub at: RwSignal<Option<Spot>>,
    pub go: Callback<Spot>,
    /// Advice on writing, to list beside the page count.
    pub hints: Memo<Vec<Hint>>,
}

/// The spot for an element of the form that is in use. Buttons have none.
pub fn spot_of(target: &Element) -> Option<Spot> {
    // Several boxes make up one pair of dates.
    if let Ok(Some(dates)) = target.closest(".row")
        && target.closest(".date").ok().flatten().is_some()
    {
        let from = dates.query_selector(".date input[type=text]").ok()??;
        return Some(Spot { field: from.id(), line: None });
    }
    let line = match target.dyn_ref::<HtmlTextAreaElement>() {
        Some(area) => {
            let before = area.selection_start().ok().flatten().unwrap_or(0) as usize;
            Some(area.value().encode_utf16().take(before).filter(|&u| u == u16::from(b'\n')).count())
        }
        None => {
            target.dyn_ref::<HtmlInputElement>().filter(|i| i.type_() == "text")?;
            None
        }
    };
    // Both are in the subject of a letter.
    let field = if target.id() == "reference" { "job-title".into() } else { target.id() };
    Some(Spot { field, line })
}

/// Focus a field, put the cursor on its line and bring that into view.
pub fn focus(spot: &Spot) {
    let Some(el) = by_id::<HtmlElement>(&spot.field) else { return };
    let options = web_sys::FocusOptions::new();
    options.set_prevent_scroll(true);
    let _ = el.focus_with_options(&options);
    let mut part = 0.5;
    if let (Some(area), Some(line)) = (el.dyn_ref::<HtmlTextAreaElement>(), spot.line) {
        let text = area.value();
        let units = |s: &str| s.encode_utf16().count();
        let before: usize = text.split_inclusive('\n').take(line).map(units).sum();
        let _ = area.set_selection_range(before as u32, before as u32);
        // Text boxes don't say where a line is, but this is close.
        part = before as f64 / units(&text).max(1) as f64;
    }
    if let Some(form) = by_id::<Element>("form") {
        let (view, field) = (form.get_bounding_client_rect(), el.get_bounding_client_rect());
        let y = field.top() + part * field.height();
        form.set_scroll_top(form.scroll_top() + (y - view.top() - view.height() / 2.0) as i32);
    }
}

/// Scroll the preview to the marked place, unless some of it is in view. Returns
/// whether there was one.
pub fn show_marked() -> bool {
    let find = |s: &str| document().query_selector(s).ok().flatten();
    let (Some(preview), Some(mark)) = (find(".preview"), find(".preview .here")) else { return false };
    let (view, mark) = (preview.get_bounding_client_rect(), mark.get_bounding_client_rect());
    if view.height() == 0.0 {
        return false; // Hidden behind the form on a narrow screen.
    }
    // The page count covers the top.
    if mark.top() < view.top() + 40.0 || mark.bottom() > view.bottom() {
        preview.set_scroll_top(preview.scroll_top() + (mark.top() - view.top() - view.height() / 3.0) as i32);
    }
    true
}
