//! Pop-up dialogs.

use cavy_core::share;
use leptos::prelude::*;
use wasm_bindgen_futures::spawn_local;

use crate::browser::*;
use crate::library;
use crate::store::Store;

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

pub fn share_dialog(store: Store, open: RwSignal<bool>) -> impl IntoView {
    let leave_out = RwSignal::new(true);
    let copied = RwSignal::new(None::<bool>);
    let link = Memo::new(move |_| {
        let base = document().base_uri().ok().flatten().unwrap_or_default();
        let base = base.split(['#', '?']).next().unwrap_or_default();
        let folder = &base[..base.rfind('/').map_or(0, |i| i + 1)];
        let cv = store.doc.with(|cv| cv.for_sharing(!leave_out.get()));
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
            <button type="button" class="subtle" on:click=move |_| open.set(false)>"Close"</button>
            <button type="button" class="primary" on:click=move |_| {
                let text = link.get_untracked();
                spawn_local(async move { copied.set(Some(copy(&text).await)) });
            }>{move || if copied.get() == Some(true) { "Copied" } else { "Copy link" }}</button>
        </div>
        <p class="hint" role="status">{move || (copied.get() == Some(false)).then_some("Couldn't copy. Select the link and copy it yourself.")}</p>
    };
    modal("Share your CV", move || open.set(false), body)
}

pub fn clear_dialog(close: impl Fn() + Copy + 'static) -> impl IntoView {
    let body = view! {
        <p>"This removes all your documents and details from this browser. It can't be undone, so back up everything first if you may want them again."</p>
        <div class="row end">
            <button type="button" class="subtle" on:click=move |_| close()>"Cancel"</button>
            <button type="button" class="danger" on:click=move |_| {
                library::clear();
                let _ = window().location().set_hash("");
                let _ = window().location().reload();
            }>"Clear my data"</button>
        </div>
    };
    modal("Clear your data?", close, body)
}
