//! Pop-up dialogs.

use cavy_core::{Cv, share};
use leptos::prelude::*;
use wasm_bindgen_futures::spawn_local;

use crate::browser::*;
use crate::store::{Store, forget_cv};

#[derive(Clone, Copy, PartialEq)]
pub enum Dialog {
    /// Choosing what to start from. True on the first visit.
    Start(bool),
    Share,
    Clear,
}

/// Longer links are refused or cut by some popular chat apps. Discord, for
/// one, allows 2,000 characters in a message.
const LONG_LINK: usize = 2000;

pub fn modal(title: &'static str, close: impl Fn() + 'static, body: impl IntoView + 'static) -> impl IntoView {
    let node = NodeRef::<leptos::html::Dialog>::new();
    node.on_load(|el| {
        after_layout(move || {
            if el.is_connected() && !el.open() {
                let _ = el.show_modal();
            }
        })
    });
    view! {
        <dialog node_ref=node aria-labelledby="dialog-title" on:close=move |_| close()>
            <h2 id="dialog-title">{title}</h2>
            {body}
        </dialog>
    }
}

pub fn dialogs(store: Store, open: RwSignal<Option<Dialog>>, pick_file: Callback<()>) -> impl IntoView {
    move || {
        open.get().map(|dialog| match dialog {
            Dialog::Start(first) => start(store, open, pick_file, first).into_any(),
            Dialog::Share => share_link(store, open).into_any(),
            Dialog::Clear => clear(open).into_any(),
        })
    }
}

fn start(store: Store, open: RwSignal<Option<Dialog>>, pick_file: Callback<()>, first: bool) -> impl IntoView {
    let begin = move |cv: Cv| {
        open.set(None);
        store.change(Some("name".to_owned().into()), |old| *old = cv);
    };
    let body = view! {
        <p>{if first {
            "Fill in the form and your CV appears beside it. Everything stays in this browser, with no account."
        } else {
            "This replaces the CV you are editing. Undo brings it back until you close the page."
        }}</p>
        <div class="choices">
            <button type="button" class="choice" on:click=move |_| begin(Cv::example())>
                <strong>"Start from the example"</strong>
                <span>"See how a finished CV looks, then replace it with your own details."</span>
            </button>
            <button type="button" class="choice" on:click=move |_| begin(Cv::blank())>
                <strong>"Start blank"</strong>
                <span>"The usual sections, with nothing filled in."</span>
            </button>
            <button type="button" class="choice" on:click=move |_| pick_file.run(())>
                <strong>"Open a Cavy file"</strong>
                <span>"Carry on with a CV you saved earlier."</span>
            </button>
        </div>
        {(!first).then(|| view! {
            <div class="row end"><button type="button" class="subtle" on:click=move |_| open.set(None)>"Cancel"</button></div>
        })}
    };
    modal(if first { "Make your CV" } else { "New CV" }, move || open.set(None), body)
}

fn share_link(store: Store, open: RwSignal<Option<Dialog>>) -> impl IntoView {
    let leave_out = RwSignal::new(true);
    let copied = RwSignal::new(None::<bool>);
    let link = Memo::new(move |_| {
        let base = document().base_uri().ok().flatten().unwrap_or_default();
        let base = base.split(['#', '?']).next().unwrap_or_default();
        let folder = &base[..base.rfind('/').map_or(0, |i| i + 1)];
        let cv = store.cv.with(|cv| cv.for_sharing(!leave_out.get()));
        format!("{folder}share/#{}", share::encode(&cv))
    });
    let body = view! {
        <p>"The link contains the CV itself, so "<strong>"anyone who has it can read your CV"</strong>
            ", and you can't take it back. Later edits need a new link. Hidden items are left out."</p>
        <label class="check">
            <input type="checkbox" checked=true on:change=move |e| { leave_out.set(event_target_checked(&e)); copied.set(None); } />
            "Leave out email address and phone number"
        </label>
        <div class="field">
            <label for="share-link">"Link"</label>
            <input id="share-link" type="text" readonly prop:value=move || link.get()
                on:focus=|e| { event_target::<web_sys::HtmlInputElement>(&e).select() } />
        </div>
        {move || (link.with(String::len) > LONG_LINK).then(|| view! {
            <p class="hint">{format!("At {} characters, this is too long for some chat apps. Test it first, or send the PDF or a Cavy file instead.", link.with(String::len))}</p>
        })}
        <div class="row end">
            <button type="button" class="subtle" on:click=move |_| open.set(None)>"Close"</button>
            <button type="button" class="primary" on:click=move |_| {
                let text = link.get_untracked();
                spawn_local(async move { copied.set(Some(copy(&text).await)) });
            }>{move || if copied.get() == Some(true) { "Copied" } else { "Copy link" }}</button>
        </div>
        <p class="hint" role="status">{move || (copied.get() == Some(false)).then_some("Couldn't copy. Select the link and copy it yourself.")}</p>
    };
    modal("Share your CV", move || open.set(None), body)
}

fn clear(open: RwSignal<Option<Dialog>>) -> impl IntoView {
    let body = view! {
        <p>"This removes your CV from this browser. It can't be undone, so save it as a file first if you may want it again."</p>
        <div class="row end">
            <button type="button" class="subtle" on:click=move |_| open.set(None)>"Cancel"</button>
            <button type="button" class="danger" on:click=move |_| {
                forget_cv();
                let _ = window().location().reload();
            }>"Clear my data"</button>
        </div>
    };
    modal("Clear your data?", move || open.set(None), body)
}
