//! What someone sees when they open a share link.

use cavy_core::share::ShareError;
use cavy_core::{Cv, Doc};
use leptos::prelude::*;

use crate::engine::Engine;
use crate::library;
use crate::preview::{pdf_button, preview};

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
    let failed = RwSignal::new(false);
    // Someone else's CV, or an old copy of the reader's, so leave their own
    // shared details alone.
    let copy = move |_| {
        library::migrate();
        let mut cv = cv.get_value();
        cv.own_details = library::details().as_ref() != Some(&cv.details());
        let title =
            if cv.name.trim().is_empty() { "Shared CV".into() } else { format!("Copy of {}'s CV", cv.name.trim()) };
        match library::add(&title, cv.into_content()) {
            Some(id) => {
                let _ = window().location().assign(&format!("{}#edit-{id}", home()));
            }
            None => failed.set(true),
        }
    };
    view! {
        <header>
            <a class="brand" href=home()><img class="logo" src="assets/logo.svg" alt="" />"Cavy"</a>
            <h1 class="shared-title">{title}</h1>
            <span class="spacer"></span>
            <button type="button" class="subtle" on:click=copy>"Edit a copy"</button>
            {pdf_button(engine, move || cv.with_value(|cv| engine.download_pdf(cv)))}
        </header>
        {move || failed.get().then(|| view! {
            <p class="problem" role="alert">"This browser couldn't save a copy. Its storage may be full or turned off."</p>
        })}
        <main class="viewer"><div class="preview">{preview(engine)}</div></main>
    }
}
