//! Cavy: make a CV in the browser. See docs/design.md.

mod app;
mod browser;
mod crypto;
mod dialogs;
mod documents;
mod editor;
mod engine;
mod fields;
mod follow;
mod form;
mod letter;
mod library;
mod look;
mod preview;
mod spelling;
mod store;
mod viewer;

use cavy_core::share;
use leptos::prelude::*;

fn main() {
    console_error_panic_hook::set_once();
    app::apply_theme();
    // The page is the same at `/` and `/share/`; only the address matters.
    let fragment = app::fragment();
    if share::is_share(&fragment) {
        mount_to_body(move || viewer::viewer(share::decode(&fragment)));
        // Following another share link in the same tab changes only the fragment.
        window_event_listener(leptos::ev::hashchange, |_| {
            let _ = window().location().reload();
        });
    } else {
        mount_to_body(app::app);
    }
}
