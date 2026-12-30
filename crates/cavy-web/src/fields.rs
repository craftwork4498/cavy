//! Input fields and lists, shared by every part of the form.

use std::sync::Arc;

use cavy_core::Doc;
use cavy_core::model::{Bullet, PRESENT, parse_month};
use leptos::prelude::*;
use wasm_bindgen::JsCast;
use web_sys::{ClipboardEvent, HtmlTextAreaElement, KeyboardEvent};

use crate::browser::fit_height;
use crate::store::{At, Focus, Store};

pub fn at<T: 'static, D: Doc>(f: impl Fn(&mut D) -> Option<&mut T> + Send + Sync + 'static) -> At<T, D> {
    Arc::new(f)
}

fn set<D: Doc>(store: Store<D>, id: &str, at: &At<String, D>, value: String) {
    store.type_in(id, |cv| {
        if let Some(s) = at(cv) {
            *s = value;
        }
    });
}

/// A labelled one-line input.
pub fn text<D: Doc>(
    store: Store<D>,
    id: String,
    label: &str,
    placeholder: &str,
    value: String,
    at: At<String, D>,
) -> impl IntoView + use<D> {
    let field = id.clone();
    view! {
        <div class="field">
            <label for=id.clone()>{label.to_owned()}</label>
            <input id=id type="text" autocomplete="off" placeholder=placeholder.to_owned() value=value
                on:input=move |e| set(store, &field, &at, event_target_value(&e)) />
        </div>
    }
}

/// A labelled text box that grows with its text and allows formatting.
pub fn paragraph<D: Doc>(
    store: Store<D>,
    id: String,
    label: &str,
    hint: &str,
    value: String,
    at: At<String, D>,
) -> impl IntoView + use<D> {
    let (field, keys_field, keys_at) = (id.clone(), id.clone(), at.clone());
    let hint_id = format!("{id}-hint");
    view! {
        <div class="field">
            <label for=id.clone()>{label.to_owned()}</label>
            <textarea id=id class="fit" rows="2" aria-describedby=hint_id.clone() prop:value=value
                on:input=move |e| {
                    let el: HtmlTextAreaElement = event_target(&e);
                    fit_height(&el);
                    set(store, &field, &at, el.value());
                }
                on:keydown=move |e| { format_keys(store, &e, &keys_field, &keys_at); }
            ></textarea>
            <p class="hint" id=hint_id>{hint.to_owned()}</p>
        </div>
    }
}

/// Ctrl+B and Ctrl+I wrap the selection. Returns whether it handled the key.
fn format_keys<D: Doc>(store: Store<D>, e: &KeyboardEvent, id: &str, at: &At<String, D>) -> bool {
    let mark = match e.key().to_ascii_lowercase().as_str() {
        "b" => "**",
        "i" => "*",
        _ => return false,
    };
    if !(e.ctrl_key() || e.meta_key()) || e.alt_key() || e.shift_key() {
        return false;
    }
    e.prevent_default();
    let el: HtmlTextAreaElement = event_target(e);
    let (start, end) = selection(&el);
    let (before, inside, after) = split(&el.value(), start, end);
    let value = format!("{before}{mark}{inside}{mark}{after}");
    el.set_value(&value);
    let n = mark.len() as u32;
    let _ = el.set_selection_range(start + n, end + n);
    fit_height(&el);
    set(store, id, at, value);
    true
}

fn selection(el: &HtmlTextAreaElement) -> (u32, u32) {
    let get = |v: Result<Option<u32>, _>| v.ok().flatten().unwrap_or(0);
    (get(el.selection_start()), get(el.selection_end()))
}

/// Split at two positions, which browsers count in UTF-16 units.
fn split(text: &str, start: u32, end: u32) -> (String, String, String) {
    let units: Vec<u16> = text.encode_utf16().collect();
    let end = (end as usize).min(units.len());
    let start = (start as usize).min(end);
    let part = |range: &[u16]| String::from_utf16_lossy(range);
    (part(&units[..start]), part(&units[start..end]), part(&units[end..]))
}

fn utf16_len(s: &str) -> u32 {
    s.encode_utf16().count() as u32
}

/// Bullet points that behave like a list in a word processor.
pub fn bullets(store: Store, id: String, items: Vec<Bullet>, list: At<Vec<Bullet>>) -> impl IntoView {
    let len = items.len();
    let rows: Vec<_> = items
        .into_iter()
        .enumerate()
        .map(|(i, Bullet { text: value, hidden })| {
            let bullet_id = |i: usize| format!("{id}-b{i}");
            let this = bullet_id(i);
            let item = {
                let list = list.clone();
                at(move |cv| Some(&mut list(cv)?.get_mut(i)?.text))
            };
            let on_key = {
                let (list, item, this) = (list.clone(), item.clone(), this.clone());
                let (next, previous) = (bullet_id(i + 1), bullet_id(i.saturating_sub(1)));
                move |e: KeyboardEvent| {
                    if e.is_composing() || format_keys(store, &e, &this, &item) {
                        return;
                    }
                    let el: HtmlTextAreaElement = event_target(&e);
                    let (start, end) = selection(&el);
                    match e.key().as_str() {
                        "Enter" => {
                            e.prevent_default();
                            let (before, _, after) = split(&el.value(), start, end);
                            store.change(Some(Focus { id: next.clone(), caret: Some(0) }), |cv| {
                                if let Some(list) = list(cv).filter(|l| i < l.len()) {
                                    // Splitting a hidden one shouldn't reveal half of it.
                                    let hidden = list[i].hidden && !after.is_empty();
                                    list[i].text = before;
                                    list.insert(i + 1, Bullet { text: after, hidden });
                                }
                            });
                        }
                        "Backspace" if start == 0 && end == 0 && i > 0 => {
                            e.prevent_default();
                            let mut caret = 0;
                            let focus = previous.clone();
                            store.doc.with_untracked(|cv| {
                                if let Some(list) = list(&mut cv.clone()) {
                                    caret = list.get(i - 1).map_or(0, |b| utf16_len(&b.text));
                                }
                            });
                            store.change(Some(Focus { id: focus, caret: Some(caret) }), |cv| {
                                if let Some(list) = list(cv).filter(|l| i < l.len()) {
                                    let removed = list.remove(i);
                                    list[i - 1].text.push_str(&removed.text);
                                }
                            });
                        }
                        _ => {}
                    }
                }
            };
            let on_paste = {
                let (list, id) = (list.clone(), id.clone());
                move |e: ClipboardEvent| {
                    let Some(text) = e.clipboard_data().and_then(|d| d.get_data("text").ok()) else { return };
                    let mut lines: Vec<String> =
                        text.lines().map(strip_bullet).filter(|l| !l.is_empty()).map(str::to_owned).collect();
                    if lines.len() < 2 {
                        return;
                    }
                    e.prevent_default();
                    let el: HtmlTextAreaElement = event_target(&e);
                    let (start, end) = selection(&el);
                    let (before, _, after) = split(&el.value(), start, end);
                    lines[0].insert_str(0, &before);
                    let last = lines.len() - 1;
                    let caret = utf16_len(&lines[last]);
                    lines[last].push_str(&after);
                    let focus = Focus { id: format!("{id}-b{}", i + last), caret: Some(caret) };
                    store.change(Some(focus), |cv| {
                        if let Some(list) = list(cv).filter(|l| i < l.len()) {
                            let hidden = list[i].hidden;
                            list.splice(i..=i, lines.into_iter().map(|text| Bullet { text, hidden }));
                        }
                    });
                }
            };
            let field = this.clone();
            let hide_id = format!("{this}-hide");
            let hide = {
                let (list, focus) = (list.clone(), hide_id.clone());
                move |_| {
                    store.change(Some(focus.clone().into()), |cv| {
                        if let Some(b) = list(cv).and_then(|l| l.get_mut(i)) {
                            b.hidden = !b.hidden;
                        }
                    })
                }
            };
            view! {
                <li class:hidden-item=hidden>
                    <textarea id=this.clone() class="fit" rows="1" prop:value=value
                        aria-label=format!("Bullet {}", i + 1)
                        placeholder="Start with what you did, then the result"
                        on:keydown=on_key
                        on:paste=on_paste
                        on:input=move |e| {
                            let el: HtmlTextAreaElement = event_target(&e);
                            fit_height(&el);
                            set(store, &field, &item, el.value());
                        }
                    ></textarea>
                    <span class="tools">
                        <button type="button" class="icon" id=hide_id
                            aria-label=format!("{} bullet {}", if hidden { "Show" } else { "Hide" }, i + 1)
                            title=if hidden { "Show in the CV" } else { "Hide from the CV, but keep it here" }
                            on:click=hide>{if hidden { "Show" } else { "Hide" }}</button>
                        {list_buttons(store, this, "bullet", i, len, list.clone())}
                    </span>
                </li>
            }
        })
        .collect();
    let focus = format!("{id}-b{len}");
    view! {
        <div class="field">
            <ul class="bullets">{rows}</ul>
            <button type="button" class="add" on:click=move |_| {
                store.change(Some(focus.clone().into()), |cv| {
                    if let Some(list) = list(cv) {
                        list.push(Bullet::default());
                    }
                });
            }>"+ Bullet"</button>
        </div>
    }
}

/// Drop the marker from a pasted list item.
fn strip_bullet(line: &str) -> &str {
    let line = line.trim();
    ["• ", "- ", "* ", "– ", "· ", "▪ ", "●", "•"].iter().find_map(|m| line.strip_prefix(m)).unwrap_or(line).trim()
}

/// Move up, move down and remove, for item `i` of a list. `id` is the item's
/// own, ending in its index.
pub fn list_buttons<T: Send + Sync + 'static, D: Doc>(
    store: Store<D>,
    id: String,
    what: &'static str,
    i: usize,
    len: usize,
    list: At<Vec<T>, D>,
) -> impl IntoView {
    let stem = id.trim_end_matches(|c: char| c.is_ascii_digit()).to_owned();
    let move_to = |to: Option<usize>, name: &'static str, arrow: &'static str| {
        let (list, stem) = (list.clone(), stem.clone());
        view! {
            <button type="button" class="icon" id=format!("{id}-{name}") disabled=to.is_none()
                aria-label=format!("Move {what} {name}") title=format!("Move {name}")
                on:click=move |_| {
                    let Some(to) = to else { return };
                    // Stay on the button, unless it is disabled at that end.
                    let name = if to == 0 { "down" } else if to + 1 == len { "up" } else { name };
                    store.change(Some(format!("{stem}{to}-{name}").into()), |cv| {
                        if let Some(list) = list(cv).filter(|l| i.max(to) < l.len()) {
                            list.swap(i, to);
                        }
                    });
                }>{arrow}</button>
        }
    };
    let up = move_to(i.checked_sub(1), "up", "↑");
    let down = move_to((i + 1 < len).then_some(i + 1), "down", "↓");
    view! {
        <span class="tools">
            {up}
            {down}
            <button type="button" class="icon remove" aria-label=format!("Remove {what}") title="Remove"
                on:click=move |_| {
                    let focus = format!("{stem}{}", i.saturating_sub(1));
                    store.change(Some(focus.into()), |cv| {
                        if let Some(list) = list(cv).filter(|l| i < l.len()) {
                            list.remove(i);
                        }
                    });
                }>"×"</button>
        </span>
    }
}

const MONTHS: [&str; 12] = ["Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec"];

/// A month and year, a year, or any text. End dates can also be "Present".
pub fn date(
    store: Store,
    id: String,
    label: &str,
    value: String,
    at: At<String>,
    can_be_present: bool,
) -> impl IntoView + use<> {
    let start = match parse_month(&value) {
        Some((year, month)) => (usize::from(month), year.to_string()),
        None if value == PRESENT => (0, String::new()),
        None => (0, value.clone()),
    };
    let month = RwSignal::new(start.0);
    let year = RwSignal::new(start.1.clone());
    let present = RwSignal::new(value == PRESENT);
    let field = id.clone();
    let update = Callback::new(move |()| {
        let y = year.get_untracked().trim().to_owned();
        let is_year = y.len() == 4 && y.bytes().all(|b| b.is_ascii_digit());
        let value = match month.get_untracked() {
            _ if present.get_untracked() => PRESENT.to_owned(),
            m @ 1.. if is_year => format!("{y}-{m:02}"),
            _ => y,
        };
        set(store, &field, &at, value);
    });
    let options: Vec<_> = MONTHS
        .iter()
        .enumerate()
        .map(|(i, m)| view! { <option value=i + 1 selected=start.0 == i + 1>{*m}</option> })
        .collect();
    let present_box = can_be_present.then(|| {
        view! {
            <label class="check">
                <input type="checkbox" checked=present.get_untracked()
                    on:change=move |e| { present.set(event_target_checked(&e)); update.run(()); } />
                "Present"
            </label>
        }
    });
    view! {
        <fieldset class="date">
            <legend>{label.to_owned()}</legend>
            <select aria-label=format!("{label}: month") disabled=move || present.get()
                on:change=move |e| { month.set(event_target_value(&e).parse().unwrap_or(0)); update.run(()); }>
                <option value="0">"Month"</option>
                {options}
            </select>
            <input id=id type="text" autocomplete="off" placeholder="Year" value=start.1
                aria-label=format!("{label}: year") disabled=move || present.get()
                on:input=move |e| { year.set(event_target_value(&e)); update.run(()); } />
            {present_box}
        </fieldset>
    }
}

/// A list button that adds an item and focuses its first field.
pub fn add<T: 'static, D: Doc>(
    store: Store<D>,
    label: &'static str,
    focus: String,
    list: At<Vec<T>, D>,
    item: impl Fn() -> T + 'static,
) -> impl IntoView {
    view! {
        <button type="button" class="add" on:click=move |_| {
            store.change(Some(focus.clone().into()), |cv| {
                if let Some(list) = list(cv) {
                    list.push(item());
                }
            });
        }>{label}</button>
    }
}

/// Where a dragged card can be dropped: on another card in the same list.
pub fn drop_target<T: Send + Sync + 'static>(
    store: Store,
    list_id: String,
    i: usize,
    list: At<Vec<T>>,
) -> (impl Fn(web_sys::DragEvent) + Clone, impl Fn(web_sys::DragEvent) + Clone) {
    let from = move || store.dragged.get_value().filter(|(l, _)| *l == list_id).map(|(_, from)| from);
    let over = {
        let from = from.clone();
        move |e: web_sys::DragEvent| {
            if from().is_some() {
                e.prevent_default();
                e.stop_propagation();
                mark_drop(&e, true);
            }
        }
    };
    let drop = move |e: web_sys::DragEvent| {
        mark_drop(&e, false);
        let Some(from) = from() else { return };
        e.prevent_default();
        e.stop_propagation();
        store.dragged.set_value(None);
        if from != i {
            store.change(None, |cv| {
                if let Some(list) = list(cv).filter(|l| from.max(i) < l.len()) {
                    let item = list.remove(from);
                    list.insert(i, item);
                }
            });
        }
    };
    (over, drop)
}

pub fn mark_drop(e: &web_sys::DragEvent, on: bool) {
    if let Some(el) = e.current_target().and_then(|t| t.dyn_into::<web_sys::Element>().ok()) {
        let _ = el.class_list().toggle_with_force("drop", on);
    }
}
