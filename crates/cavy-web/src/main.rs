//! Cavy: make a CV in the browser. See docs/design.md.

mod browser;
mod dialogs;
mod editor;
mod engine;
mod fields;
mod form;
mod preview;
mod store;
mod viewer;

use cavy_core::share;
use leptos::prelude::*;

fn main() {
    console_error_panic_hook::set_once();
    editor::apply_theme();
    // The page is the same at `/` and `/share/`; only the address matters.
    let fragment = window().location().hash().unwrap_or_default();
    let fragment = fragment.trim_start_matches('#').to_owned();
    if share::is_share(&fragment) {
        mount_to_body(move || viewer::viewer(share::decode(&fragment)));
    } else {
        mount_to_body(editor::editor);
    }
    // Following another share link in the same tab only changes the fragment.
    window_event_listener(leptos::ev::hashchange, |_| {
        let hash = window().location().hash().unwrap_or_default();
        if share::is_share(hash.trim_start_matches('#')) {
            let _ = window().location().reload();
        }
    });
}
