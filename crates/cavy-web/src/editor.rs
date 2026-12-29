//! Editing one document: toolbar, form and preview.

use std::time::Duration;

use cavy_core::{Document, project};
use leptos::prelude::*;
use wasm_bindgen_futures::spawn_local;
use web_sys::KeyboardEvent;

use crate::app::{Action, App, Notice, save_as_file, theme_button};
use crate::browser::*;
use crate::dialogs::share_dialog;
use crate::documents::{duplicate, title_or_untitled};
use crate::form::form;
use crate::library;
use crate::preview::{pdf_button, preview};
use crate::store::{Store, Target};

pub fn editor(app: App, id: String, doc: Document) -> impl IntoView {
    library::set_last_opened(&id);
    let engine = app.engine;
    engine.reset();
    let store = Store::new(Target::Document(id.clone()), doc.title, doc.cv);
    let sharing = RwSignal::new(false);
    let show_preview = RwSignal::new(false);

    // Render shortly after typing stops, or straight away the first time.
    let timer = StoredValue::new(None::<TimeoutHandle>);
    let cancel = move || {
        if let Some(t) = timer.get_value() {
            t.clear();
        }
    };
    Effect::new(move |first: Option<()>| {
        store.cv.track();
        let render = move || store.cv.with_untracked(|cv| engine.render(cv));
        if first.is_none() {
            render();
            return;
        }
        cancel();
        timer.set_value(set_timeout_with_handle(render, Duration::from_millis(80)).ok());
    });
    Effect::new(move |_| document().set_title(&format!("{}: Cavy", title_or_untitled(&store.title.get()))));
    after_layout(fit_all);

    let keys = window_event_listener(leptos::ev::keydown, move |e: KeyboardEvent| {
        if sharing.get_untracked() || e.alt_key() || !(e.ctrl_key() || e.meta_key()) {
            return;
        }
        match (e.key().to_ascii_lowercase().as_str(), e.shift_key()) {
            ("z", false) => store.undo(),
            ("z", true) | ("y", false) => store.redo(),
            _ => return,
        }
        e.prevent_default();
    });
    // Sent only for changes made in other tabs.
    let key = library::key(&id);
    let storage = window_event_listener(leptos::ev::storage, move |e| {
        if e.key().as_deref() == Some(library::DETAILS) {
            store.details_changed_elsewhere();
        } else if e.key().as_ref() == Some(&key) {
            let text =
                "This document was changed in another tab. If you carry on here, those changes will be lost.".into();
            app.notice.set(Some(Notice { text, action: Some(Action::Reload) }));
        }
    });
    on_cleanup(move || {
        cancel();
        keys.remove();
        storage.remove();
        // A warning about this document makes no sense beside another.
        if app.notice.with_untracked(|n| matches!(n, Some(Notice { action: Some(Action::Reload), .. }))) {
            app.notice.set(None);
        }
    });

    view! {
        {toolbar(app, store, id, sharing)}
        {move || (!store.saved.get()).then(|| view! {
            <p class="problem" role="alert">"This browser isn't saving your CV. Use File, then Save as a Cavy file, before you leave."</p>
        })}
        <nav class="tabs" aria-label="View">
            <button type="button" class:active=move || !show_preview.get() aria-pressed=move || (!show_preview.get()).to_string()
                on:click=move |_| { show_preview.set(false); after_layout(fit_all); }>"Edit"</button>
            <button type="button" class:active=move || show_preview.get() aria-pressed=move || show_preview.get().to_string()
                on:click=move |_| show_preview.set(true)>"Preview"</button>
        </nav>
        <main class="editor" class:show-preview=move || show_preview.get()>
            <div class="form form-column" id="form">{form(store)}</div>
            <div class="preview">{preview(engine)}</div>
        </main>
        {move || sharing.get().then(|| share_dialog(store, sharing))}
    }
}

fn toolbar(app: App, store: Store, id: String, sharing: RwSignal<bool>) -> impl IntoView {
    let save_file = move || store.cv.with_untracked(|cv| save_as_file(&store.title.get_untracked(), cv));
    let save_zip = move || {
        let cv = store.cv.get_untracked();
        spawn_local(async move {
            let mut fonts = vec![];
            for name in project::FONTS {
                match fetch(&format!("fonts/{name}")).await {
                    Ok(data) => fonts.push((name, data)),
                    Err(_) => {
                        return app.say("Couldn't load the fonts for the zip. Check your connection and try again.");
                    }
                }
            }
            download(&format!("{}-CV.zip", cv.file_stem()), &project::zip(&cv, &fonts), "application/zip");
        });
    };
    let item = |label: &'static str, action: Box<dyn Fn()>| {
        view! { <button type="button" on:click=move |_| { close_menus(None); action(); }>{label}</button> }
    };
    view! {
        <header class="editing">
            <a class="brand" href="#documents" aria-label="Documents" title="All your documents">
                <b aria-hidden="true">"‹"</b>
                <img class="logo" src="assets/logo.svg" alt="" /><span>"Documents"</span>
            </a>
            <input type="text" class="doc-title" id="doc-title" autocomplete="off" aria-label="Name of this document"
                title="Rename. Only you see this name." placeholder="Untitled CV" value=store.title.get_untracked()
                on:input=move |e| { store.title.set(event_target_value(&e)); store.autosave(); } />
            <button type="button" class="icon" aria-label="Undo" title="Undo (Ctrl+Z)"
                disabled=move || !store.can_undo.get() on:click=move |_| store.undo()>"↶"</button>
            <button type="button" class="icon" aria-label="Redo" title="Redo (Ctrl+Shift+Z)"
                disabled=move || !store.can_redo.get() on:click=move |_| store.redo()>"↷"</button>
            <span class="spacer"></span>
            <details class="menu">
                <summary class="button subtle">"File"</summary>
                <div class="menu-items">
                    {item("Duplicate", Box::new(move || app.open_new(duplicate(&id))))}
                    {item("Save as a Cavy file", Box::new(save_file))}
                    {item("Download Typst project (zip)", Box::new(save_zip))}
                    <hr />
                    {theme_button()}
                </div>
            </details>
            <button type="button" class="subtle" on:click=move |_| sharing.set(true)>"Share"</button>
            {pdf_button(app.engine, move || store.cv.get_untracked())}
        </header>
    }
}
