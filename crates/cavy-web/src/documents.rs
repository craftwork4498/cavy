//! The list of documents, and the details they share.

use cavy_core::{Content, Cv, Doc, Document, Letter};
use leptos::prelude::*;

use crate::app::{Action, App, Notice, save_as_file, theme_button};
use crate::browser::*;
use crate::dialogs::{clear_dialog, modal, privacy_dialog};
use crate::editor::Editable;
use crate::form::shared_details;
use crate::library::{self, Item};
use crate::store::{Store, Target};

#[derive(Clone)]
enum Dialog {
    New,
    Rename(String),
    Clear,
    Privacy,
}

pub fn documents(app: App) -> impl IntoView {
    document().set_title("Cavy: your documents");
    let dialog = RwSignal::new(None::<Dialog>);
    let items = move || {
        app.changed.track();
        library::list()
    };
    let empty = Memo::new(move |_| items().is_empty());
    // Unreadable documents could be either, so they go with the CVs.
    let list = move |letters: bool, none: &'static str| {
        move || {
            let shown = items().into_iter().filter(|i| i.document.as_ref().is_some_and(is_letter) == letters);
            let rows: Vec<_> = shown.map(|i| row(app, dialog, i)).collect();
            if rows.is_empty() {
                view! { <p class="hint">{none}</p> }.into_any()
            } else {
                view! { <ul class="documents">{rows}</ul> }.into_any()
            }
        }
    };
    view! {
        <header>
            <h1 class="brand" id="page-heading" tabindex="-1"><img class="logo" src="assets/logo.svg" alt="" />"Cavy"</h1>
            <span class="spacer"></span>
            {move || (!empty.get()).then(|| view! {
                <button type="button" class="subtle" on:click=move |_| app.pick_file.run(())>"Open a file"</button>
            })}
        </header>
        <main class="library">
            {move || if empty.get() {
                view! {
                    <section class="welcome">
                        <h2>"Make your CV"</h2>
                        <p>"Fill in a form and your CV appears beside it. Everything stays in this browser, with no account."</p>
                        {choices(app, true)}
                    </section>
                }.into_any()
            } else {
                view! {
                    <section>
                        <div class="list-head">
                            <h2>"CVs"</h2>
                            <button type="button" class="subtle" on:click=move |_| dialog.set(Some(Dialog::New))>"New CV"</button>
                        </div>
                        {list(false, "No CVs yet.")}
                    </section>
                    <section>
                        <div class="list-head">
                            <h2>"Cover letters"</h2>
                            <button type="button" class="subtle" on:click=move |_| new_letter(app)>"New letter"</button>
                        </div>
                        {list(true, "No letters yet. They match your CV, and use the same details.")}
                    </section>
                    {details_card()}
                    <section class="about-storage">
                        <p>"Your documents are saved only in this browser. Back them up to keep them safe, or to move to another device. After your first visit, Cavy also works without a connection."</p>
                        <div class="row">
                            <button type="button" class="subtle" on:click=|_| back_up()>"Back up everything"</button>
                            {theme_button()}
                            <button type="button" on:click=move |_| dialog.set(Some(Dialog::Clear))>"Clear my data…"</button>
                        </div>
                    </section>
                }.into_any()
            }}
            <footer>
                <span>"Free and open source"</span>
                <button type="button" class="link" on:click=move |_| dialog.set(Some(Dialog::Privacy))>"Privacy"</button>
                <a href="licences.html">"Open source licences"</a>
                <a href="https://github.com/craftwork4498/cavy">"Cavy on GitHub"</a>
                <a href="https://craftwork4498.github.io/">"More by craftwork4498"</a>
            </footer>
        </main>
        {move || dialog.get().map(|d| {
            let close = move || dialog.set(None);
            match d {
                Dialog::New => modal("New CV", close, view! {
                    {choices(app, false)}
                    <div class="row end"><button type="button" class="subtle" on:click=move |_| close()>"Cancel"</button></div>
                }).into_any(),
                Dialog::Rename(id) => rename(app, id, close).into_any(),
                Dialog::Clear => clear_dialog(close).into_any(),
                Dialog::Privacy => privacy_dialog(close).into_any(),
            }
        })}
    }
}

fn details_card() -> impl IntoView {
    let store = Store::new(Target::Details, String::new(), library::with_details(Cv::blank()));
    // Another tab may change them too.
    let listener = window_event_listener(leptos::ev::storage, move |e| {
        if e.key().as_deref() == Some(library::DETAILS) {
            store.details_changed_elsewhere();
        }
    });
    on_cleanup(move || listener.remove());
    view! { <div class="form-column">{shared_details(store)}</div> }
}

fn choices(app: App, with_file: bool) -> impl IntoView {
    let begin = move |cv: Cv| app.open_new(library::add("My CV", library::with_details(cv).into_content()));
    view! {
        <div class="choices">
            <button type="button" class="choice" on:click=move |_| begin(Cv::example())>
                <strong>"Start from the example"</strong>
                <span>"See how a finished CV looks, then replace it with your own."</span>
            </button>
            <button type="button" class="choice" on:click=move |_| begin(Cv::blank())>
                <strong>"Start blank"</strong>
                <span>"The usual sections, with nothing filled in."</span>
            </button>
            {with_file.then(|| view! {
                <button type="button" class="choice" on:click=move |_| new_letter(app)>
                    <strong>"Write a cover letter"</strong>
                    <span>"With prompts for what to say, in the same style as the CVs."</span>
                </button>
                <button type="button" class="choice" on:click=move |_| app.pick_file.run(())>
                    <strong>"Open a file"</strong>
                    <span>"Carry on with a document or a backup you saved earlier, or bring a CV in JSON Resume."</span>
                </button>
            })}
        </div>
    }
}

pub fn title_or(title: &str, untitled: &str) -> String {
    if title.trim().is_empty() { untitled.into() } else { title.trim().into() }
}

fn title_of(d: &Document) -> String {
    title_or(&d.title, if is_letter(d) { Letter::UNTITLED } else { Cv::UNTITLED })
}

fn is_letter(d: &Document) -> bool {
    matches!(d.content, Content::Letter(_))
}

fn new_letter(app: App) {
    // To go with the CV they are working on.
    let look = library::other_cvs("").into_iter().next().map(|o| o.cv.look).unwrap_or_default();
    let letter = Letter { look, ..library::with_details(Letter::starter()) };
    app.open_new(library::add("Cover letter", letter.into_content()));
}

fn row(app: App, dialog: RwSignal<Option<Dialog>>, item: Item) -> impl IntoView {
    let Item { id, document } = item;
    let title = document.as_ref().map_or_else(|| "Unreadable document".into(), title_of);
    let main = match &document {
        Some(d) => view! {
            <a class="doc-open" href=format!("#edit-{id}")>
                <strong>{title.clone()}</strong>
                <span>{format!("Edited {}", when(d.edited))}{d.content.own_details().then(|| format!(" · As {}", name_or_blank(d)))}</span>
            </a>
        }
        .into_any(),
        None => view! {
            <div class="doc-open">
                <strong>{title.clone()}</strong>
                <span>"It may be from a newer version of Cavy. Try reloading the page."</span>
            </div>
        }
        .into_any(),
    };
    let readable = document.is_some().then(|| {
        let (rename_id, copy_id) = (id.clone(), id.clone());
        view! {
            <button type="button" on:click=move |_| { close_menus(None); dialog.set(Some(Dialog::Rename(rename_id.clone()))); }>"Rename"</button>
            <button type="button" on:click=move |_| {
                close_menus(None);
                if duplicate(&copy_id).is_none() {
                    app.open_new(None);
                }
                app.changed.update(|n| *n += 1);
            }>"Duplicate"</button>
        }
    });
    let save_id = id.clone();
    let deleted_title = title.clone();
    view! {
        <li>
            {main}
            <details class="menu">
                <summary class="button icon" aria-label=format!("More for {title}")>"⋯"</summary>
                <div class="menu-items">
                    {readable}
                    <button type="button" on:click=move |_| {
                        close_menus(None);
                        match library::open(&save_id) {
                            Some(d) => save_as_file(&d.title, &d.content.to_json_pretty()),
                            None => if let Some(raw) = load(&library::key(&save_id)) {
                                download("Unreadable.json", raw.as_bytes(), "application/json");
                            },
                        }
                    }>"Save as a Cavy file"</button>
                    <hr />
                    <button type="button" on:click=move |_| {
                        close_menus(None);
                        if let Some(raw) = library::remove(&id) {
                            let action = Some(Action::Restore { id: id.clone(), raw });
                            app.notice.set(Some(Notice { text: format!("Deleted “{deleted_title}”."), action }));
                            // This button is about to go.
                            after_layout(|| if let Some(undo) = by_id::<web_sys::HtmlElement>("notice-action") {
                                let _ = undo.focus();
                            });
                        }
                        app.changed.update(|n| *n += 1);
                    }>"Delete"</button>
                </div>
            </details>
        </li>
    }
}

fn name_or_blank(d: &Document) -> String {
    title_or(&d.content.details().name, "someone unnamed")
}

/// Copy a document, returning the copy's id.
pub fn duplicate(id: &str) -> Option<String> {
    let d = library::open(id)?;
    library::add(&format!("{} copy", title_of(&d)), d.content)
}

fn back_up() {
    let today = String::from(js_sys::Date::new_0().to_iso_string());
    let name = format!("Cavy-backup-{}.json", today.split('T').next().unwrap_or_default());
    download(&name, library::backup().to_json_pretty().as_bytes(), "application/json");
}

fn rename(app: App, id: String, close: impl Fn() + Copy + 'static) -> impl IntoView {
    let title = RwSignal::new(library::open(&id).map(|d| d.title).unwrap_or_default());
    modal(
        "Rename",
        close,
        view! {
            <form on:submit=move |e| {
                e.prevent_default();
                if let Some(mut d) = library::open(&id) {
                    d.title = title.get_untracked().trim().to_owned();
                    library::put(&id, &d);
                }
                close();
                app.changed.update(|n| *n += 1);
            }>
                <div class="field">
                    <label for="new-title">"Name of this document"</label>
                    <input id="new-title" type="text" autocomplete="off" value=title.get_untracked() autofocus
                        on:input=move |e| title.set(event_target_value(&e)) />
                    <p class="hint">"Only you see this. It isn't part of the document."</p>
                </div>
                <div class="row end">
                    <button type="button" class="subtle" on:click=move |_| close()>"Cancel"</button>
                    <button type="submit" class="primary">"Rename"</button>
                </div>
            </form>
        },
    )
}
