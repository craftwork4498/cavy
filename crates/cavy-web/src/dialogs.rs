//! Pop-up dialogs.

use std::time::Duration;

use cavy_core::copy::{self, Place};
use cavy_core::{Body, share};
use leptos::prelude::*;
use wasm_bindgen::JsCast;
use wasm_bindgen_futures::spawn_local;

use crate::browser::*;
use crate::crypto;
use crate::documents::title_or;
use crate::editor::Editable;
use crate::library;
use crate::store::Store;

/// Longer links are refused or cut by some popular chat apps. Discord, for
/// one, allows 2,000 characters in a message.
const LONG_LINK: usize = 2000;

const SHORT_PASSWORD: usize = 12;

pub fn modal(title: &'static str, close: impl Fn() + 'static, body: impl IntoView + 'static) -> impl IntoView {
    let node = NodeRef::<leptos::html::Dialog>::new();
    // Back to the button that opened it, unless closing it moved on elsewhere.
    let opener = StoredValue::new_local(document().active_element());
    on_cleanup(move || {
        let opener = opener.try_get_value().flatten();
        after_layout(move || {
            let lost = document().active_element().is_none_or(|e| e.tag_name() == "BODY");
            if let Some(opener) = opener.and_then(|e| e.dyn_into::<web_sys::HtmlElement>().ok()).filter(|_| lost) {
                let _ = opener.focus();
            }
        });
    });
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

/// The part of a link after `#`, which takes a moment to make with a password.
#[derive(Clone, PartialEq)]
enum Fragment {
    Ready(String),
    NoPassword,
    Working,
    Failed,
}

pub fn share_dialog(store: Store, open: RwSignal<bool>) -> impl IntoView {
    let leave_out = RwSignal::new(true);
    let protect = RwSignal::new(false);
    let password = RwSignal::new(crypto::suggest_password());
    let locked = RwSignal::new(Fragment::Working);
    // What was last copied, and whether it worked.
    let copied = RwSignal::new(None::<(&'static str, bool)>);

    let cv = move || store.doc.with(|cv| cv.for_sharing(!leave_out.get()));
    let latest = StoredValue::new(0u32);
    Effect::new(move |_| {
        // Whatever changed, any link still being made is out of date.
        latest.update_value(|n| *n += 1);
        if !protect.get() {
            return locked.set(Fragment::Working);
        }
        let (cv, password, this) = (cv(), password.get(), latest.get_value());
        if password.trim().is_empty() {
            return locked.set(Fragment::NoPassword);
        }
        locked.set(Fragment::Working);
        // Made slow on purpose, so wait for a pause in typing. It must be ready
        // before "Copy" is pressed: Safari only allows copying during a click.
        let current = move || latest.try_get_value() == Some(this);
        let make = move || {
            if current() {
                spawn_local(async move {
                    let made = crypto::lock(&cv, &password).await;
                    if current() {
                        locked.set(made.map_or(Fragment::Failed, |l| Fragment::Ready(l.encode())));
                    }
                });
            }
        };
        set_timeout(make, Duration::from_millis(300));
    });
    let fragment = Memo::new(move |_| if protect.get() { locked.get() } else { Fragment::Ready(share::encode(&cv())) });
    let link = Memo::new(move |_| {
        let Fragment::Ready(fragment) = fragment.get() else { return String::new() };
        let base = document().base_uri().ok().flatten().unwrap_or_default();
        let base = base.split(['#', '?']).next().unwrap_or_default();
        let folder = &base[..base.rfind('/').map_or(0, |i| i + 1)];
        format!("{folder}share/#{fragment}")
    });
    let copy_button = move |what: &'static str, label: &'static str, class: &'static str, text: Signal<String>| {
        view! {
            <button type="button" class=class disabled=move || text.with(String::is_empty) on:click=move |_| {
                let text = text.get_untracked();
                spawn_local(async move { copied.set(Some((what, copy(&text).await))) });
            }>{move || if copied.get() == Some((what, true)) { "Copied" } else { label }}</button>
        }
    };
    let body = view! {
        <p>"The link contains the CV itself, so "
            <strong>{move || if protect.get() {
                "anyone who has it and the password can read your CV"
            } else {
                "anyone who has it can read your CV"
            }}</strong>
            ", and you can't take it back. Later edits need a new link. Hidden items are left out."</p>
        <label class="check">
            <input type="checkbox" checked=true on:change=move |e| { leave_out.set(event_target_checked(&e)); copied.set(None); } />
            "Leave out email address and phone number"
        </label>
        <label class="check">
            <input type="checkbox" on:change=move |e| { protect.set(event_target_checked(&e)); copied.set(None); } />
            "Protect with a password"
        </label>
        <div class="field" hidden=move || !protect.get()>
            <label for="share-password">"Password"</label>
            <div class="with-button">
                <input id="share-password" type="text" autocomplete="off" autocapitalize="none" spellcheck="false"
                    aria-describedby="share-password-hint"
                    prop:value=move || password.get()
                    on:input=move |e| { password.set(event_target_value(&e)); copied.set(None); } />
                {copy_button("password", "Copy password", "subtle", password.into())}
            </div>
            <p id="share-password-hint" class="hint">{move || if password.with(|p| p.trim().chars().count() < SHORT_PASSWORD) {
                "This is short. Anyone with the link can try as many passwords as they like, so a longer one is safer."
            } else {
                "Send it separately from the link, such as in another app. Cavy doesn't keep it, so it can't be recovered."
            }}</p>
        </div>
        <div class="field">
            <label for="share-link">"Link"</label>
            <input id="share-link" type="text" readonly prop:value=move || link.get()
                placeholder=move || match fragment.get() {
                    Fragment::Ready(_) => "",
                    Fragment::Working => "Encrypting…",
                    Fragment::NoPassword => "Enter a password first",
                    Fragment::Failed => "This browser couldn't encrypt the CV",
                }
                on:focus=|e| { event_target::<web_sys::HtmlInputElement>(&e).select() } />
        </div>
        {move || (link.with(String::len) > LONG_LINK).then(|| view! {
            <p class="hint">{format!("At {} characters, this is too long for some chat apps. Test it first, or send the PDF or a Cavy file instead.", link.with(String::len))}</p>
        })}
        <div class="row end">
            <button type="button" class="subtle" on:click=move |_| open.set(false)>"Close"</button>
            {copy_button("link", "Copy link", "primary", link.into())}
        </div>
        // Success already shows on the button, so only screen readers need it here.
        <p class="hint" class:unseen=move || matches!(copied.get(), Some((_, true))) role="status">{move || copied.get()
            .map(|(what, worked)| if worked {
                format!("Copied the {what}.")
            } else {
                format!("Couldn't copy. Select the {what} and copy it yourself.")
            })}</p>
    };
    modal("Share your CV", move || open.set(false), body)
}

/// Choose jobs, items or sections from the other CVs to copy to a place in this one.
pub fn copy_dialog(store: Store, place: Place, open: RwSignal<Option<Place>>) -> impl IntoView {
    let (names, others): (Vec<_>, Vec<_>) = store.other_cvs().into_iter().unzip();
    let offers = store.doc.with_untracked(|cv| copy::offer(cv, place, &others));
    let nothing = offers.iter().all(Vec::is_empty);
    // By their order on the screen, which is also the order they are copied in.
    let pieces = StoredValue::new(offers.concat());
    let chosen = RwSignal::new(vec![false; pieces.with_value(Vec::len)]);
    let count = Memo::new(move |_| chosen.with(|c| c.iter().filter(|c| **c).count()));

    let mut n = 0;
    let groups: Vec<_> = names
        .into_iter()
        .zip(offers)
        .filter(|(_, offer)| !offer.is_empty())
        .map(|(name, offer)| {
            let rows: Vec<_> = offer
                .into_iter()
                .map(|piece| {
                    let i = n;
                    n += 1;
                    view! {
                        <label class="pick">
                            <input type="checkbox" on:change=move |e| {
                                let on = event_target_checked(&e);
                                chosen.update(|c| c[i] = on);
                            } />
                            <span><strong>{piece.title()}</strong><span class="hint">{piece.summary()}</span></span>
                        </label>
                    }
                })
                .collect();
            view! { <fieldset><legend>{title_or(&name, cavy_core::Cv::UNTITLED)}</legend>{rows}</fieldset> }
        })
        .collect();

    let paste = move |_| {
        let picked = pieces.with_value(|p| {
            chosen.with_untracked(|c| p.iter().zip(c).filter(|(_, c)| **c).map(|(p, _)| p.clone()).collect::<Vec<_>>())
        });
        open.set(None);
        // Try it on a copy first, to know what to focus.
        let mut cv = store.doc.get_untracked();
        let Some(first) = copy::paste(&mut cv, place, picked) else { return };
        let focus = match place {
            Place::Sections => format!("s{first}-title"),
            Place::Section(i) => match cv.sections[i].body {
                Body::Employment { .. } => format!("s{i}-e{first}-company"),
                Body::Skills { .. } => format!("s{i}-k{first}"),
                _ => format!("s{i}-e{first}-title"),
            },
        };
        store.change(Some(focus.into()), |doc| *doc = cv);
    };
    let body = if nothing {
        view! {
            <p>"Your other CVs have nothing to copy here that this one doesn't already have."</p>
            <div class="row end">
                <button type="button" class="subtle" on:click=move |_| open.set(None)>"Close"</button>
            </div>
        }
        .into_any()
    } else {
        view! {
            <p class="hint">"These are separate copies, so changing one won't change the other. Anything this CV already has is left out."</p>
            <div class="picks">{groups}</div>
            <div class="row end">
                <button type="button" class="subtle" on:click=move |_| open.set(None)>"Cancel"</button>
                <button type="button" class="primary" disabled=move || count.get() == 0 on:click=paste>
                    {move || match count.get() {
                        0 => "Copy".into(),
                        n => format!("Copy {n}"),
                    }}
                </button>
            </div>
        }
        .into_any()
    };
    modal("Copy from another CV", move || open.set(None), body)
}

pub fn privacy_dialog(close: impl Fn() + Copy + 'static) -> impl IntoView {
    let body = view! {
        <p>"Your CVs, letters and details stay in this browser. They are never sent to us or anyone else, and we have no way to see them."</p>
        <ul class="points">
            <li>"There are no accounts, cookies, adverts or visitor tracking."</li>
            <li>"Anyone who uses this browser can open your documents. On a shared computer, use “Clear my data” when you finish."</li>
            <li>"A share link contains the CV itself. The website never receives that part of the link, but any app you send it through does. A password stops others reading it."</li>
            <li>"The site is hosted by GitHub, which sees each visitor's IP address, as any web host does. It doesn't see your documents. "
                <a href="https://docs.github.com/en/site-policy/privacy-policies/github-general-privacy-statement">"GitHub's privacy statement"</a></li>
        </ul>
        <div class="row end"><button type="button" class="subtle" on:click=move |_| close()>"Close"</button></div>
    };
    modal("Privacy", close, body)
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
