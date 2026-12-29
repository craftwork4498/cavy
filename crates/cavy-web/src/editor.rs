//! The main page: toolbar, form and preview.

use std::time::Duration;

use cavy_core::{Cv, project};
use leptos::prelude::*;
use wasm_bindgen::JsCast;
use wasm_bindgen_futures::{JsFuture, spawn_local};
use web_sys::{DragEvent, HtmlInputElement, KeyboardEvent};

use crate::browser::*;
use crate::dialogs::{Dialog, dialogs};
use crate::engine::Engine;
use crate::form::form;
use crate::preview::{pdf_button, preview};
use crate::store::{Saved, Store, saved_cv};

const THEME: &str = "cavy.theme";
const MAX_FILE: f64 = 5e6;

/// Use the chosen theme, or else the system's.
pub fn apply_theme() -> &'static str {
    let theme = match load(THEME).as_deref() {
        Some("light") => "light",
        Some("dark") => "dark",
        _ => "auto",
    };
    if let Some(root) = document().document_element() {
        let _ =
            if theme == "auto" { root.remove_attribute("data-theme") } else { root.set_attribute("data-theme", theme) };
    }
    theme
}

pub fn editor() -> impl IntoView {
    let (cv, dialog, notice) = match saved_cv() {
        Saved::Cv(cv) => (cv, None, None),
        Saved::Nothing => (Cv::example(), Some(Dialog::Start(true)), None),
        Saved::Unreadable => (
            Cv::example(),
            None,
            Some("The CV saved in this browser couldn't be read, so this is the example. If you have it as a file, open that.".to_owned()),
        ),
    };
    let store = Store::new(cv);
    let engine = Engine::start();
    let dialog = RwSignal::new(dialog);
    let notice = RwSignal::new(notice);
    let show_preview = RwSignal::new(false);

    // Render shortly after typing stops, or straight away the first time.
    let timer = StoredValue::new(None::<TimeoutHandle>);
    Effect::new(move |first: Option<()>| {
        store.cv.track();
        let render = move || store.cv.with_untracked(|cv| engine.render(cv));
        if first.is_none() {
            render();
            return;
        }
        if let Some(t) = timer.get_value() {
            t.clear();
        }
        timer.set_value(set_timeout_with_handle(render, Duration::from_millis(80)).ok());
    });
    Effect::new(move |_| {
        let name = store.cv.with(|cv| cv.name.trim().to_owned());
        document().set_title(&if name.is_empty() { "Cavy: make a CV".into() } else { format!("{name}: Cavy") });
    });

    after_layout(fit_all);
    window_event_listener(leptos::ev::resize, |_| fit_all());
    window_event_listener(leptos::ev::click, |e| {
        close_menus(e.target().and_then(|t| t.dyn_into().ok()).as_ref());
    });
    window_event_listener(leptos::ev::keydown, move |e: KeyboardEvent| {
        if e.key() == "Escape" {
            close_menus(None);
        }
        if dialog.get_untracked().is_some() || e.alt_key() || !(e.ctrl_key() || e.meta_key()) {
            return;
        }
        match (e.key().to_ascii_lowercase().as_str(), e.shift_key()) {
            ("z", false) => store.undo(),
            ("z", true) | ("y", false) => store.redo(),
            _ => return,
        }
        e.prevent_default();
    });

    let open_file = move |file: web_sys::File| {
        spawn_local(async move {
            let text = if file.size() > MAX_FILE { None } else { JsFuture::from(file.text()).await.ok() };
            match Cv::from_json(&text.and_then(|t| t.as_string()).unwrap_or_default()) {
                Ok(cv) => {
                    dialog.set(None);
                    store.change(Some("name".to_owned().into()), |old| *old = cv);
                    notice.set(Some(format!("Opened {}. Undo brings back what you had before.", file.name())));
                }
                Err(e) => {
                    dialog.set(None);
                    notice.set(Some(format!("Couldn't open {}. {e}", file.name())));
                }
            }
        });
    };
    let picker = NodeRef::<leptos::html::Input>::new();
    let pick_file = Callback::new(move |()| {
        if let Some(input) = picker.get_untracked() {
            input.click();
        }
    });
    let has_file = |e: &DragEvent| e.data_transfer().is_some_and(|d| d.types().includes(&"Files".into(), 0));
    let on_drop = move |e: DragEvent| {
        if has_file(&e) {
            e.prevent_default();
            if let Some(file) = e.data_transfer().and_then(|d| d.files()).and_then(|f| f.get(0)) {
                open_file(file);
            }
        }
    };

    view! {
        <div class="app" on:dragover=move |e| if has_file(&e) { e.prevent_default() } on:drop=on_drop>
            {toolbar(store, engine, dialog, notice, pick_file)}
            {move || notice.get().map(|text| view! {
                <p class="notice" role="status">{text}
                    <button type="button" class="icon" aria-label="Dismiss" on:click=move |_| notice.set(None)>"×"</button>
                </p>
            })}
            {move || (!store.saved.get()).then(|| view! {
                <p class="problem" role="alert">"This browser isn't saving your CV. Use File, then Save as a file, before you leave."</p>
            })}
            <nav class="tabs" aria-label="View">
                <button type="button" class:active=move || !show_preview.get() aria-pressed=move || (!show_preview.get()).to_string()
                    on:click=move |_| { show_preview.set(false); after_layout(fit_all); }>"Edit"</button>
                <button type="button" class:active=move || show_preview.get() aria-pressed=move || show_preview.get().to_string()
                    on:click=move |_| show_preview.set(true)>"Preview"</button>
            </nav>
            <main class="editor" class:show-preview=move || show_preview.get()>
                <div class="form" id="form">{form(store)}</div>
                <div class="preview">{preview(engine)}</div>
            </main>
            <input type="file" hidden node_ref=picker accept=".json,application/json" on:change=move |e| {
                let input: HtmlInputElement = event_target(&e);
                if let Some(file) = input.files().and_then(|f| f.get(0)) {
                    open_file(file);
                }
                // So that choosing the same file again counts as a change.
                input.set_value("");
            } />
            {dialogs(store, dialog, pick_file)}
        </div>
    }
}

fn toolbar(
    store: Store,
    engine: Engine,
    dialog: RwSignal<Option<Dialog>>,
    notice: RwSignal<Option<String>>,
    pick_file: Callback<()>,
) -> impl IntoView {
    let theme = RwSignal::new(apply_theme());
    let save_file = move || {
        let cv = store.cv.get_untracked();
        download(&format!("{}.cavy.json", cv.file_stem()), cv.to_json_pretty().as_bytes(), "application/json");
    };
    let save_zip = move || {
        let cv = store.cv.get_untracked();
        spawn_local(async move {
            let mut fonts = vec![];
            for name in project::FONTS {
                match fetch(&format!("fonts/{name}")).await {
                    Ok(data) => fonts.push((name, data)),
                    Err(_) => {
                        return notice.set(Some(
                            "Couldn't load the fonts for the zip. Check your connection and try again.".into(),
                        ));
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
        <header>
            <h1 class="brand"><img class="logo" src="assets/logo.svg" alt="" />"Cavy"</h1>
            <button type="button" class="icon" aria-label="Undo" title="Undo (Ctrl+Z)"
                disabled=move || !store.can_undo.get() on:click=move |_| store.undo()>"↶"</button>
            <button type="button" class="icon" aria-label="Redo" title="Redo (Ctrl+Shift+Z)"
                disabled=move || !store.can_redo.get() on:click=move |_| store.redo()>"↷"</button>
            <span class="spacer"></span>
            <details class="menu">
                <summary class="button subtle">"File"</summary>
                <div class="menu-items">
                    {item("New…", Box::new(move || dialog.set(Some(Dialog::Start(false)))))}
                    {item("Open a Cavy file…", Box::new(move || pick_file.run(())))}
                    {item("Save as a Cavy file", Box::new(save_file))}
                    {item("Download Typst project (zip)", Box::new(save_zip))}
                    <hr />
                    <button type="button" on:click=move |_| {
                        let next = match theme.get_untracked() { "auto" => "light", "light" => "dark", _ => "auto" };
                        save(THEME, next);
                        theme.set(apply_theme());
                    }>{move || format!("Theme: {}", theme.get())}</button>
                    {item("Clear my data…", Box::new(move || dialog.set(Some(Dialog::Clear))))}
                </div>
            </details>
            <button type="button" class="subtle" on:click=move |_| dialog.set(Some(Dialog::Share))>"Share"</button>
            {pdf_button(engine, move || store.cv.get_untracked())}
        </header>
    }
}
