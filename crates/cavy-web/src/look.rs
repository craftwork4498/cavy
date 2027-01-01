//! The card for choosing how a document looks.

use cavy_core::Doc;
use cavy_core::look::{Colour, Font, Layout, Look, hex, parse_colour};
use leptos::prelude::*;

use crate::store::Store;

/// Dark enough to read, and plain enough for a CV.
const COLOURS: [(&str, Colour); 5] = [
    ("Navy", [0x1f, 0x4e, 0x79]),
    ("Teal", [0x0f, 0x76, 0x6e]),
    ("Green", [0x2f, 0x6b, 0x2f]),
    ("Burgundy", [0x8b, 0x1e, 0x3f]),
    ("Purple", [0x5b, 0x3a, 0x8c]),
];

/// Any of our own would do. Blue is easy to tell from black.
const CUSTOM: Colour = [0x25, 0x63, 0xeb];

fn layout_name(layout: Layout) -> &'static str {
    match layout {
        Layout::Classic => "Classic",
        Layout::Centred => "Centred",
        Layout::Banner => "Banner",
    }
}

fn font_name(font: Font) -> &'static str {
    match font {
        Font::Carlito => "Carlito, like Calibri",
        Font::Libertinus => "Libertinus, with serifs",
    }
}

/// A tiny page: the name, a heading and some lines.
fn thumbnail(layout: Layout) -> impl IntoView {
    let top = match layout {
        Layout::Classic => "M4 7h12M26 7h14M4 17h8",
        Layout::Centred => "M14 6h16M10 10h24M4 17h8",
        Layout::Banner => "M4 17h8",
    };
    let rule = match layout {
        Layout::Classic => "M15 17h25",
        Layout::Centred => "M4 20h36",
        Layout::Banner => "",
    };
    view! {
        <svg viewBox="0 0 44 44" aria-hidden="true">
            <rect class="paper" width="44" height="44" />
            {(layout == Layout::Banner).then(|| view! { <rect class="band" width="44" height="11" /> })}
            <path class="ink" d=top />
            <path class="rule" d=rule />
            <path class="lines" d="M4 25h36M4 30h32M4 35h34" />
        </svg>
    }
}

pub fn look_card<D: Doc>(store: Store<D>) -> impl IntoView {
    let look = store.doc.with_untracked(|d| d.look().clone());
    // None of these change the form, so it isn't rebuilt and the focus stays.
    let set = move |id: &'static str, f: &dyn Fn(&mut Look)| store.type_in(id, |d| f(d.look_mut()));
    let accent = Memo::new(move |_| store.doc.with(|d| d.look().accent));
    let changed = Memo::new(move |_| store.doc.with(|d| !d.look().is_default()));
    let own = Memo::new(move |_| accent.get().is_some_and(|a| COLOURS.iter().all(|(_, c)| *c != a)));
    let size = look.size;
    let sizes = (16..=24).map(|half| f64::from(half) / 2.0).map(move |s| {
        view! { <option value=s.to_string() selected=s == size>{format!("{s} pt")}</option> }
    });
    // Files can have any width between.
    let mut margins = vec![(13, "Narrow"), (18, "Normal"), (23, "Wide")];
    if !margins.iter().any(|(m, _)| *m == look.margin) {
        margins.push((look.margin, "Custom"));
    }
    view! {
        <details class="card design" prop:open=store.design_open.get_untracked()
            on:toggle=move |e| store.design_open.set(event_target::<web_sys::HtmlDetailsElement>(&e).open())>
            <summary id="look"><h2>"Design"</h2></summary>
            <fieldset>
                <legend>"Layout"</legend>
                <div class="layouts">
                    {Layout::ALL.map(|layout| view! {
                        <label>
                            <input type="radio" name="look-layout" id=format!("look-{}", layout.id()) checked=look.layout == layout
                                on:change=move |_| set("look-layout", &|l| l.layout = layout) />
                            {thumbnail(layout)}
                            {layout_name(layout)}
                        </label>
                    }).collect_view()}
                </div>
            </fieldset>
            <div class="row">
                <div class="field">
                    <label for="look-font">"Font"</label>
                    <select id="look-font" on:change=move |e| {
                        let id = event_target_value(&e);
                        set("look-font", &|l| l.font = Font::ALL.into_iter().find(|f| f.id() == id).unwrap_or_default());
                    }>{Font::ALL.map(|f| view! { <option value=f.id() selected=f == look.font>{font_name(f)}</option> }).collect_view()}</select>
                </div>
                <div class="field">
                    <label for="look-size">"Text size"</label>
                    <select id="look-size" on:change=move |e| {
                        if let Ok(size) = event_target_value(&e).parse() { set("look-size", &|l| l.size = size) }
                    }>{sizes.collect_view()}</select>
                </div>
                <div class="field">
                    <label for="look-margin">"Margins"</label>
                    <select id="look-margin" on:change=move |e| {
                        if let Ok(margin) = event_target_value(&e).parse() { set("look-margin", &|l| l.margin = margin) }
                    }>{margins.into_iter().map(|(m, name)| view! {
                        <option value=m.to_string() selected=m == look.margin>{format!("{name} ({m} mm)")}</option>
                    }).collect_view()}</select>
                </div>
            </div>
            <fieldset>
                <legend>"Colour"</legend>
                <div class="colours">
                    <label>
                        <input type="radio" name="look-colour" id="look-none" prop:checked=move || accent.get().is_none()
                            on:change=move |_| set("look-accent", &|l| l.accent = None) />
                        "None"
                    </label>
                    {COLOURS.map(|(name, colour)| view! {
                        <label>
                            <input type="radio" name="look-colour" id=format!("look-{}", name.to_lowercase()) prop:checked=move || accent.get() == Some(colour)
                                on:change=move |_| set("look-accent", &|l| l.accent = Some(colour)) />
                            <span class="swatch" style:background=hex(colour)></span>
                            {name}
                        </label>
                    }).collect_view()}
                    <label>
                        <input type="radio" name="look-colour" id="look-own" prop:checked=move || own.get()
                            on:change=move |_| set("look-accent", &|l| l.accent = Some(CUSTOM)) />
                        "Your own"
                    </label>
                    {move || own.get().then(|| view! {
                        <input type="color" id="look-accent" aria-label="Your own colour" aria-describedby="look-accent-hint"
                            prop:value=accent.get_untracked().map(hex)
                            on:input=move |e| set("look-accent", &|l| l.accent = parse_colour(&event_target_value(&e))) />
                    })}
                </div>
                {move || own.get().then(|| view! { <p class="hint" id="look-accent-hint">"Pale colours are printed darker, so that they can be read."</p> })}
            </fieldset>
            <button type="button" class="add" id="look-reset" disabled=move || !changed.get() on:click=move |_| {
                store.change(Some("look".to_owned().into()), |d| *d.look_mut() = Look::default());
            }>"Back to the usual design"</button>
        </details>
    }
}
