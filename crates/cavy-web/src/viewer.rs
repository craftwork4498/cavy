//! What someone sees when they open a share link.

use cavy_core::share::{Locked, ShareError, Shared};
use cavy_core::{Cv, Doc};
use leptos::prelude::*;
use wasm_bindgen_futures::spawn_local;

use crate::browser::focus_heading;
use crate::crypto;
use crate::engine::Engine;
use crate::library;
use crate::preview::{pdf_button, preview};

fn home() -> String {
    document().base_uri().ok().flatten().unwrap_or_else(|| "./".into())
}

pub fn viewer(shared: Result<Shared, ShareError>) -> impl IntoView {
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
        Ok(Shared::Open(cv)) => shared_cv(Engine::start(), cv).into_any(),
        Ok(Shared::Locked(locked)) => locked_cv(locked).into_any(),
    }
}

/// Ask for the password, then show the CV.
fn locked_cv(locked: Locked) -> impl IntoView {
    // Starts downloading while they type.
    let engine = Engine::start();
    let locked = StoredValue::new(locked);
    let opened = RwSignal::new(None::<Cv>);
    let password = RwSignal::new(String::new());
    let busy = RwSignal::new(false);
    let problem = RwSignal::new(None::<String>);
    let submit = move |e: web_sys::SubmitEvent| {
        e.prevent_default();
        if busy.get_untracked() || password.with_untracked(|p| p.trim().is_empty()) {
            return;
        }
        busy.set(true);
        problem.set(None);
        spawn_local(async move {
            match crypto::unlock(&locked.get_value(), &password.get_untracked()).await {
                Ok(cv) => {
                    opened.set(Some(cv));
                    focus_heading();
                }
                Err(e) => problem.set(Some(e.to_string())),
            }
            busy.set(false);
        });
    };
    move || {
        match opened.get() {
        Some(cv) => shared_cv(engine, cv).into_any(),
        None => view! {
            <main class="message">
                <img class="logo" src="assets/logo.svg" alt="" />
                <h1>"This CV needs a password"</h1>
                <p>"Whoever sent you the link can tell you what it is."</p>
                <form class="unlock" on:submit=submit>
                    <div class="field">
                        <label for="password">"Password"</label>
                        // Shown as typed: it is a one-off code, often read from another message.
                        <input id="password" type="text" autocomplete="off" autocapitalize="none" spellcheck="false"
                            aria-describedby="password-problem"
                            aria-invalid=move || problem.get().is_some().to_string()
                            on:input=move |e| password.set(event_target_value(&e)) />
                    </div>
                    <p id="password-problem" class="problem" role="alert" hidden=move || problem.get().is_none()>{move || problem.get()}</p>
                    <button type="submit" class="primary">{move || if busy.get() { "Opening…" } else { "Open CV" }}</button>
                </form>
            </main>
        }
        .into_any(),
    }
    }
}

fn shared_cv(engine: Engine, cv: Cv) -> impl IntoView {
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
            <h1 class="shared-title" id="page-heading" tabindex="-1">{title}</h1>
            <span class="spacer"></span>
            <button type="button" class="subtle" on:click=copy>"Edit a copy"</button>
            {pdf_button(engine, move || cv.with_value(|cv| engine.download_pdf(cv)))}
        </header>
        {move || failed.get().then(|| view! {
            <p class="problem" role="alert">"This browser couldn't save a copy. Its storage may be full or turned off."</p>
        })}
        <main class="viewer">
            <p class="unseen">"The pages below are pictures. To read them with a screen reader, use Download PDF or Edit a copy."</p>
            <div class="preview" role="region" aria-label="The CV" tabindex="0">{preview(engine, None)}</div>
        </main>
    }
}
