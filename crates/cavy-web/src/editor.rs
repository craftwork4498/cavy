//! Editing one document: toolbar, form and preview.

use std::time::Duration;

use cavy_core::prose::{self, Edit, Passage};
use cavy_core::{Body, Cv, Doc, Letter, json_resume, project};
use leptos::prelude::*;
use wasm_bindgen::JsCast;
use wasm_bindgen_futures::spawn_local;
use web_sys::KeyboardEvent;

use crate::app::{Action, App, Notice, save_as_file, theme_button};
use crate::browser::*;
use crate::dialogs::{modal, share_dialog};
use crate::documents::{duplicate, title_or};
use crate::engine::Engine;
use crate::follow::{Follow, Spot, focus, show_marked, spot_of};
use crate::form::form;
use crate::letter::letter_form;
use crate::library;
use crate::preview::{pdf_button, preview};
use crate::spelling::{Ignored, spelling_dialog};
use crate::store::{Store, Target};

/// What differs between editing a CV and a letter.
pub trait Editable: Doc {
    const UNTITLED: &str;

    fn form(store: Store<Self>) -> AnyView;

    /// The dialog for sharing a link, if there is one.
    fn share(_: Store<Self>, _: RwSignal<bool>) -> Option<AnyView> {
        None
    }

    const CAN_SHARE: bool = false;

    /// Anything to finish before making a PDF.
    fn unfinished(&self) -> Vec<String> {
        vec![]
    }

    /// Open the parts of the form around a field. Returns whether any were folded.
    fn unfold(&mut self, _field: &str) -> bool {
        false
    }

    /// More formats, for the File menu.
    fn exports(_: App, _: Store<Self>) -> AnyView {
        ().into_any()
    }

    /// Items for the File menu.
    fn menu(_: App, _: Store<Self>) -> AnyView {
        ().into_any()
    }
}

impl Editable for Cv {
    const UNTITLED: &str = "Untitled CV";
    const CAN_SHARE: bool = true;

    fn form(store: Store) -> AnyView {
        form(store).into_any()
    }

    fn share(store: Store, open: RwSignal<bool>) -> Option<AnyView> {
        Some(share_dialog(store, open).into_any())
    }

    fn unfold(&mut self, field: &str) -> bool {
        // Such as `s2-e0-title`.
        let mut parts = field.split('-');
        let mut index = |letter| parts.next()?.strip_prefix(letter)?.parse::<usize>().ok();
        let Some(section) = index('s').and_then(|i| self.sections.get_mut(i)) else { return false };
        let mut folded = std::mem::take(&mut section.collapsed);
        if let Some(j) = index('e') {
            let item = match &mut section.body {
                Body::Employment { employers } => employers.get_mut(j).map(|e| &mut e.collapsed),
                Body::Entries { entries } => entries.get_mut(j).map(|e| &mut e.collapsed),
                Body::Skills { .. } | Body::Text { .. } => None,
            };
            folded |= item.is_some_and(std::mem::take);
        }
        folded
    }

    fn exports(app: App, store: Store) -> AnyView {
        view! {
            <button type="button" title="For other CV tools. It has no bold, links or design." on:click=move |_| {
                close_menus(None);
                let (name, (json, left_out)) =
                    store.doc.with_untracked(|cv| (cv.export_name(), json_resume::write(cv)));
                download(&format!("{name}.resume.json"), json.as_bytes(), "application/json");
                if !left_out.is_empty() {
                    app.say(format!("JSON Resume has no place for some sections, so these were left out: {}.", left_out.join(", ")));
                }
            }>"Download as JSON Resume"</button>
        }
        .into_any()
    }

    fn menu(app: App, store: Store) -> AnyView {
        view! {
            <button type="button" on:click=move |_| {
                close_menus(None);
                let mut letter = Letter::starter();
                store.doc.with_untracked(|cv| {
                    letter.look = cv.look.clone();
                    letter.own_details = cv.own_details;
                    letter.set_details(cv.details());
                });
                app.open_new(library::add("Cover letter", letter.into_content()));
            }>"Write a cover letter"</button>
        }
        .into_any()
    }
}

impl Editable for Letter {
    const UNTITLED: &str = "Untitled letter";

    fn form(store: Store<Letter>) -> AnyView {
        letter_form(store).into_any()
    }

    fn unfinished(&self) -> Vec<String> {
        self.prompts()
    }
}

pub fn editor<D: Editable>(app: App, id: String, title: String, doc: D) -> impl IntoView {
    library::set_last_opened(&id);
    let engine = app.engine;
    engine.reset();
    let store = Store::new(Target::Document(id.clone()), title, doc);
    let sharing = RwSignal::new(false);
    let checking = RwSignal::new(false);
    let ignored = Ignored::default();
    let passages = Callback::new(move |()| store.doc.with_untracked(prose::passages));
    let fix = Callback::new(move |fixes: Vec<(Passage, Edit)>| {
        store.change(None, |doc| {
            for (passage, edit) in &fixes {
                prose::fix(doc, &passage.spot.field, &passage.text, edit);
            }
        });
    });
    let unfinished = RwSignal::new(None);
    let export = move |format| store.doc.with_untracked(|doc| export(engine, doc, format));
    let show_preview = RwSignal::new(false);

    let at = RwSignal::new(None);
    let go = Callback::new(move |spot: Spot| {
        show_preview.set(false);
        let mut folded = false;
        store.doc.update_untracked(|d| folded = d.unfold(&spot.field));
        if folded {
            store.fold(spot.field.clone(), |_| {});
        }
        // After the form has been rebuilt, which also moves the focus.
        after_layout(move || {
            fit_all();
            focus(&spot);
        });
    });
    // Only for what is on the page, so not while that is still being made.
    let pages = Memo::new(move |_| engine.pages.with(Vec::len));
    let hints = Memo::new(move |_| store.doc.with(|d| d.hints(pages.get())));
    let track = move |target: Option<web_sys::EventTarget>| {
        let spot = target.and_then(|t| t.dyn_into().ok()).and_then(|t| spot_of(&t));
        if spot.is_some() && at.with_untracked(|a| *a != spot) {
            at.set(spot);
        }
    };

    // Render shortly after typing stops, or straight away the first time.
    let timer = StoredValue::new(None::<TimeoutHandle>);
    let cancel = move || {
        if let Some(t) = timer.get_value() {
            t.clear();
        }
    };
    Effect::new(move |first: Option<()>| {
        store.doc.track();
        let render = move || store.doc.with_untracked(|cv| engine.render(cv));
        if first.is_none() {
            render();
            return;
        }
        cancel();
        timer.set_value(set_timeout_with_handle(render, Duration::from_millis(80)).ok());
    });
    Effect::new(move |_| document().set_title(&format!("{}: Cavy", title_or(&store.title.get(), D::UNTITLED))));
    after_layout(fit_all);

    let keys = window_event_listener(leptos::ev::keydown, move |e: KeyboardEvent| {
        let in_dialog = document().query_selector("dialog[open]").is_ok_and(|d| d.is_some());
        if in_dialog || e.alt_key() || !(e.ctrl_key() || e.meta_key()) {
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
        } else if e.key().as_ref() == Some(&key) && !store.linked_items_changed_elsewhere() {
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
        {toolbar(app, store, id, sharing, checking, unfinished)}
        {move || (!store.saved.get()).then(|| view! {
            <p class="problem" role="alert">"This browser isn't saving your work. Use File, then Save as a Cavy file, before you leave."</p>
        })}
        <nav class="tabs" aria-label="View">
            <button type="button" class:active=move || !show_preview.get() aria-pressed=move || (!show_preview.get()).to_string()
                on:click=move |_| { show_preview.set(false); after_layout(fit_all); }>"Edit"</button>
            <button type="button" class:active=move || show_preview.get() aria-pressed=move || show_preview.get().to_string()
                on:click=move |_| { show_preview.set(true); after_layout(|| { show_marked(); }); }>"Preview"</button>
        </nav>
        <main class="editor" class:show-preview=move || show_preview.get()>
            <div class="form form-column" id="form"
                on:focusin=move |e| track(e.target())
                // The cursor may move to another paragraph.
                on:click=move |e| track(e.target())
                on:keyup=move |e| track(e.target())
            >
                <h1 class="unseen" id="page-heading" tabindex="-1">{move || format!("Edit {}", title_or(&store.title.get(), D::UNTITLED))}</h1>
                {D::form(store)}
            </div>
            // Focusable, so that it can be scrolled from the keyboard.
            <div class="preview" role="region" aria-label="Preview" tabindex="0">{preview(engine, Some(Follow { at, go, hints }))}</div>
        </main>
        {move || sharing.get().then(|| D::share(store, sharing))}
        {move || checking.get().then(|| spelling_dialog(passages, fix, checking, ignored, go))}
        {move || {
            unfinished.get().map(|Unfinished { left, format }| modal("Your letter isn't finished", move || unfinished.set(None), view! {
                <p>"These prompts would appear in the letter as they are:"</p>
                <ul class="left">{left.into_iter().map(|p| view! { <li>{p}</li> }).collect_view()}</ul>
                <div class="row end">
                    <button type="button" class="subtle" on:click=move |_| {
                        unfinished.set(None);
                        export(format);
                    }>"Download anyway"</button>
                    <button type="button" class="primary" on:click=move |_| unfinished.set(None)>"Keep editing"</button>
                </div>
            }))
        }}
    }
}

#[derive(Clone, Copy)]
enum Format {
    Pdf,
    Word,
}

/// A download that is waiting for a second thought, and why.
#[derive(Clone)]
struct Unfinished {
    left: Vec<String>,
    format: Format,
}

fn export(engine: Engine, doc: &impl Doc, format: Format) {
    match format {
        Format::Pdf => engine.download_pdf(doc),
        Format::Word => {
            const DOCX: &str = "application/vnd.openxmlformats-officedocument.wordprocessingml.document";
            download(&format!("{}.docx", doc.export_name()), &doc.docx(&today()), DOCX);
        }
    }
}

fn toolbar<D: Editable>(
    app: App,
    store: Store<D>,
    id: String,
    sharing: RwSignal<bool>,
    checking: RwSignal<bool>,
    unfinished: RwSignal<Option<Unfinished>>,
) -> impl IntoView {
    let save_file =
        move || store.doc.with_untracked(|cv| save_as_file(&store.title.get_untracked(), &cv.to_json_pretty()));
    let save_zip = move || {
        let doc = store.doc.get_untracked();
        spawn_local(async move {
            let mut fonts = vec![];
            for name in doc.look().fonts().into_iter().flat_map(|f| f.files()) {
                match fetch(&format!("fonts/{name}")).await {
                    Ok(data) => fonts.push((name, data)),
                    Err(_) => {
                        return app.say("Couldn't load the fonts for the zip. Check your connection and try again.");
                    }
                }
            }
            download(&format!("{}.zip", doc.export_name()), &project::zip(&doc, &today(), &fonts), "application/zip");
        });
    };
    let try_export = move |format| {
        store.doc.with_untracked(|doc| {
            let left = doc.unfinished();
            if left.is_empty() {
                export(app.engine, doc, format);
            } else {
                unfinished.set(Some(Unfinished { left, format }));
            }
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
                title="Rename. Only you see this name." placeholder=D::UNTITLED prop:value=move || store.title.get()
                on:input=move |e| { store.title.set(event_target_value(&e)); store.autosave(); } />
            <button type="button" class="icon" aria-label="Undo" title="Undo (Ctrl+Z)"
                disabled=move || !store.can_undo.get() on:click=move |_| store.undo()>"↶"</button>
            <button type="button" class="icon" aria-label="Redo" title="Redo (Ctrl+Shift+Z)"
                disabled=move || !store.can_redo.get() on:click=move |_| store.redo()>"↷"</button>
            <span class="spacer"></span>
            <details class="menu">
                <summary class="button subtle">"File"</summary>
                <div class="menu-items">
                    {D::menu(app, store)}
                    {item("Check spelling and grammar", Box::new(move || checking.set(true)))}
                    {item("Duplicate", Box::new(move || app.open_new(duplicate(&id))))}
                    <button type="button" title="For editing. The layout is simpler than the PDF."
                        on:click=move |_| { close_menus(None); try_export(Format::Word); }>"Download for Word (.docx)"</button>
                    {item("Save as a Cavy file", Box::new(save_file))}
                    {item("Download Typst project (zip)", Box::new(save_zip))}
                    {D::exports(app, store)}
                    <hr />
                    {theme_button()}
                    <a href="licences.html" target="_blank" on:click=move |_| close_menus(None)>"Open source licences"</a>
                </div>
            </details>
            {D::CAN_SHARE.then(|| view! {
                <button type="button" class="subtle" on:click=move |_| sharing.set(true)>"Share"</button>
            })}
            {pdf_button(app.engine, move || try_export(Format::Pdf))}
        </header>
    }
}
