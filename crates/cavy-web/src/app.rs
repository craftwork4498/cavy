//! The frame around the editor and the list of documents.
//!
//! The address says what is open: `#documents`, `#edit-<id>`, or nothing for the
//! last document used. That makes the browser's Back button work.

use cavy_core::model::file_stem;
use cavy_core::{Backup, Content, share};
use leptos::prelude::*;
use wasm_bindgen::JsCast;
use wasm_bindgen_futures::{JsFuture, spawn_local};
use web_sys::{DragEvent, HtmlInputElement, KeyboardEvent};

use crate::browser::*;
use crate::documents::documents;
use crate::editor::editor;
use crate::engine::Engine;
use crate::library;

const THEME: &str = "cavy.theme";
const MAX_FILE: f64 = 5e6;

#[derive(Clone, Copy)]
pub struct App {
    pub engine: Engine,
    pub notice: RwSignal<Option<Notice>>,
    pub pick_file: Callback<()>,
    /// Bumped when the set of documents changes.
    pub changed: RwSignal<u32>,
}

/// A message across the top, perhaps with something to do about it.
#[derive(Clone)]
pub struct Notice {
    pub text: String,
    pub action: Option<Action>,
}

#[derive(Clone)]
pub enum Action {
    /// Put back a deleted document.
    Restore {
        id: String,
        raw: String,
    },
    Reload,
}

impl App {
    pub fn say(self, text: impl Into<String>) {
        self.notice.set(Some(Notice { text: text.into(), action: None }));
    }

    /// Open a document that was just added, if there was room for it.
    pub fn open_new(self, id: Option<String>) {
        match id {
            Some(id) => go_to(&format!("edit-{id}")),
            None => {
                self.say("This browser has no room to save another document. Delete one, or save some as files first.")
            }
        }
    }

    fn act(self, action: Action) {
        self.notice.set(None);
        match action {
            Action::Restore { id, raw } => {
                library::restore(&id, &raw);
                self.changed.update(|n| *n += 1);
            }
            Action::Reload => {
                let _ = window().location().reload();
            }
        }
    }

    fn open_file(self, file: web_sys::File) {
        spawn_local(async move {
            let text = if file.size() > MAX_FILE { None } else { JsFuture::from(file.text()).await.ok() };
            let text = text.and_then(|t| t.as_string()).unwrap_or_default();
            let name = file.name();
            if Backup::is_backup(&text) {
                match Backup::from_json(&text).map(library::restore_backup) {
                    Ok(Some(0)) => self.say(format!("Everything in {name} is already here.")),
                    Ok(Some(n)) => {
                        self.say(format!("Added {n} document{} from {name}.", if n == 1 { "" } else { "s" }))
                    }
                    Ok(None) => self.say("This browser ran out of room, so only part of the backup was added."),
                    Err(e) => return self.say(format!("Couldn't open {name}. {e}")),
                }
                go_to("documents");
                self.changed.update(|n| *n += 1);
                return;
            }
            match Content::open(&text) {
                Ok(content) => {
                    let title = name
                        .trim_end_matches(".json")
                        .trim_end_matches(".cavy")
                        .trim_end_matches(".resume")
                        .replace(['-', '_'], " ");
                    self.open_new(library::import(title.trim(), content));
                }
                Err(e) => self.say(format!("Couldn't open {name}. {e}")),
            }
        });
    }
}

pub fn go_to(place: &str) {
    let _ = window().location().set_hash(place);
}

/// The part of the address after `#`.
pub fn fragment() -> String {
    window().location().hash().unwrap_or_default().trim_start_matches('#').to_owned()
}

#[derive(Clone, PartialEq, Eq, Hash)]
enum Place {
    Documents,
    Edit(String),
}

fn place() -> Place {
    let fragment = fragment();
    if fragment == "documents" {
        return Place::Documents;
    }
    let id = match fragment.strip_prefix("edit-") {
        Some(id) => Some(id.to_owned()),
        None => library::last_opened().or_else(|| Some(library::list().into_iter().find(|i| i.document.is_some())?.id)),
    };
    id.map_or(Place::Documents, Place::Edit)
}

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

pub fn theme_button() -> impl IntoView {
    let theme = RwSignal::new(apply_theme());
    view! {
        <button type="button" on:click=move |_| {
            let next = match theme.get_untracked() { "auto" => "light", "light" => "dark", _ => "auto" };
            save(THEME, next);
            theme.set(apply_theme());
        }>{move || format!("Theme: {}", theme.get())}</button>
    }
}

pub fn app() -> impl IntoView {
    library::migrate();
    let picker = NodeRef::<leptos::html::Input>::new();
    let app = App {
        engine: Engine::start(),
        notice: RwSignal::new(None),
        pick_file: Callback::new(move |()| {
            if let Some(input) = picker.get_untracked() {
                input.click();
            }
        }),
        changed: RwSignal::new(0),
    };
    let current = RwSignal::new(place());
    let shown = Memo::new(move |_| current.get());

    window_event_listener(leptos::ev::hashchange, move |_| {
        // A share link followed in this tab only changes the fragment.
        if share::is_share(&fragment()) {
            let _ = window().location().reload();
        } else {
            current.set(place());
        }
    });
    Effect::new(move |first: Option<()>| {
        shown.track();
        if first.is_some() {
            focus_heading();
        }
    });
    window_event_listener(leptos::ev::resize, |_| fit_all());
    // Tabbing out of a menu closes it, as it could cover what comes next.
    window_event_listener(leptos::ev::focusin, |e| {
        close_menus(e.target().and_then(|t| t.dyn_into().ok()).as_ref());
    });
    window_event_listener(leptos::ev::click, |e| {
        close_menus(e.target().and_then(|t| t.dyn_into().ok()).as_ref());
    });
    window_event_listener(leptos::ev::keydown, |e: KeyboardEvent| {
        if e.key() == "Escape" {
            close_menus(None);
        }
    });

    let has_file = |e: &DragEvent| e.data_transfer().is_some_and(|d| d.types().includes(&"Files".into(), 0));
    let on_drop = move |e: DragEvent| {
        if has_file(&e) {
            e.prevent_default();
            if let Some(file) = e.data_transfer().and_then(|d| d.files()).and_then(|f| f.get(0)) {
                app.open_file(file);
            }
        }
    };
    view! {
        <div class="app" on:dragover=move |e| if has_file(&e) { e.prevent_default() } on:drop=on_drop>
            // Always there, as screen readers may miss a status that appears whole.
            <div role="status">{move || app.notice.get().map(|notice| {
                let action = notice.action.map(|action| {
                    let label = match action {
                        Action::Restore { .. } => "Undo",
                        Action::Reload => "Load the latest",
                    };
                    view! { <button type="button" class="subtle" id="notice-action" on:click=move |_| app.act(action.clone())>{label}</button> }
                });
                view! {
                    <div class="notice">
                        <span>{notice.text}</span>
                        {action}
                        <button type="button" class="icon" aria-label="Dismiss" on:click=move |_| app.notice.set(None)>"×"</button>
                    </div>
                }
            })}</div>
            // Keyed, so that each document gets new elements. Reused inputs would
            // keep showing the last document's text.
            <For each=move || [shown.get()] key=Clone::clone let:place>
                {match place {
                    Place::Documents => documents(app).into_any(),
                    Place::Edit(id) => match library::open(&id) {
                        Some(document) => match document.content {
                            Content::Cv(cv) => editor(app, id, document.title, cv).into_any(),
                            Content::Letter(letter) => editor(app, id, document.title, letter).into_any(),
                        },
                        None => documents(app).into_any(),
                    },
                }}
            </For>
            <input type="file" hidden node_ref=picker accept=".json,application/json" on:change=move |e| {
                let input: HtmlInputElement = event_target(&e);
                if let Some(file) = input.files().and_then(|f| f.get(0)) {
                    app.open_file(file);
                }
                // So that choosing the same file again counts as a change.
                input.set_value("");
            } />
        </div>
    }
}

/// Save a document as a file named after its title.
pub fn save_as_file(title: &str, json: &str) {
    download(&format!("{}.cavy.json", file_stem(title, "Untitled")), json.as_bytes(), "application/json");
}
