//! What someone sees when they open a share link.

use cavy_core::Cv;
use cavy_core::share::ShareError;
use leptos::prelude::*;

use crate::browser::*;
use crate::dialogs::modal;
use crate::engine::Engine;
use crate::preview::{pdf_button, preview};
use crate::store::{Saved, save_cv, saved_cv};

fn home() -> String {
    document().base_uri().ok().flatten().unwrap_or_else(|| "./".into())
}

pub fn viewer(shared: Result<Cv, ShareError>) -> impl IntoView {
    match shared {
        Err(e) => view! {
            <main class="message">
                <img class="logo" src="assets/logo.svg" alt="" />
                <h1>"This CV can't be opened"</h1>
                <p>{e.to_string()}</p>
                <a class="button primary" href=home()>"Make your own CV"</a>
            </main>
        }
        .into_any(),
        Ok(cv) => shared_cv(cv).into_any(),
    }
}

fn shared_cv(cv: Cv) -> impl IntoView {
    let engine = Engine::start();
    engine.render(&cv);
    let title = if cv.name.trim().is_empty() { "Shared CV".into() } else { format!("{}: CV", cv.name.trim()) };
    document().set_title(&title);
    let cv = StoredValue::new(cv);
    let confirm = RwSignal::new(false);
    let copy = move || {
        if cv.with_value(save_cv) {
            let _ = window().location().assign(&home());
        }
    };
    view! {
        <header>
            <a class="brand" href=home()><img class="logo" src="assets/logo.svg" alt="" />"Cavy"</a>
            <h1 class="shared-title">{title}</h1>
            <span class="spacer"></span>
            <button type="button" class="subtle" on:click=move |_| match saved_cv() {
                Saved::Nothing => copy(),
                _ => confirm.set(true),
            }>"Edit a copy"</button>
            {pdf_button(engine, move || cv.get_value())}
        </header>
        <main class="viewer"><div class="preview">{preview(engine)}</div></main>
        {move || confirm.get().then(|| modal("Replace your own CV?", move || confirm.set(false), view! {
            <p>"This browser already has a CV you were working on. Editing a copy of this one replaces it."</p>
            <div class="row end">
                <button type="button" class="subtle" on:click=move |_| confirm.set(false)>"Cancel"</button>
                <button type="button" class="subtle" on:click=move |_| if let Saved::Cv(own) = saved_cv() {
                    download(&format!("{}.cavy.json", own.file_stem()), own.to_json_pretty().as_bytes(), "application/json");
                }>"Save mine as a file"</button>
                <button type="button" class="primary" on:click=move |_| copy()>"Replace it"</button>
            </div>
        }))}
    }
}
