//! The pages of the CV, and what the engine is doing.

use cavy_core::hints::{Hint, grouped};
use cavy_core::places::nearest;
use leptos::prelude::*;
use wasm_bindgen::JsCast;
use web_sys::{Element, MouseEvent};

use crate::browser::after_layout;
use crate::engine::{Engine, Status};
use crate::follow::{Follow, Spot, show_marked};

/// `follow` connects it to a form, if there is one.
pub fn preview(engine: Engine, follow: Option<Follow>) -> impl IntoView {
    let count = Memo::new(move |_| engine.pages.with(Vec::len));
    let state = move || match engine.status.get() {
        Status::Failed => view! {
            <p class="problem" role="alert">
                "The preview couldn't load. Check your connection and reload the page. Your work is still saved."
            </p>
        }
        .into_any(),
        Status::Loading(value) => view! {
            <label class="loading">
                {move || if value < 1.0 { "Loading the preview…" } else { "Starting the preview…" }}
                <progress value=value max="1"></progress>
            </label>
        }
        .into_any(),
        Status::Ready => view! {
            <span class="pages-count" aria-live="polite">
                {move || match count.get() { 0 => String::new(), 1 => "1 page".into(), n => format!("{n} pages") }}
            </span>
        }
        .into_any(),
    };
    if let Some(follow) = follow {
        // Once per spot, so that typing doesn't fight someone scrolling. An empty
        // field has no place, so it waits until there is something to show.
        let shown = StoredValue::new(None::<Spot>);
        Effect::new(move |_| {
            engine.places.track();
            let at = follow.at.get();
            if shown.with_value(|s| *s != at) {
                after_layout(move || {
                    if show_marked() {
                        shown.try_set_value(at);
                    }
                });
            }
        });
    }
    view! {
        <div class="preview-bar">
            {state}
            {follow.map(hints)}
        </div>
        {move || engine.error.get().map(|e| view! {
            <p class="problem" role="alert">"The preview is out of date, because it couldn't be laid out: " {e}</p>
        })}
        <div class="pages">
            <For each=move || 0..count.get() key=|i| *i let:i>
                <div class="sheet">
                    <img class="page" alt=move || format!("Page {} of {}", i + 1, count.get())
                        src=move || engine.pages.with(|p| p.get(i).cloned()) />
                    {follow.map(|follow| marks(engine, follow, i))}
                </div>
            </For>
        </div>
    }
}

/// Closed until someone wants them, as they are only suggestions.
fn hints(follow: Follow) -> impl IntoView {
    let count = Memo::new(move |_| follow.hints.with(Vec::len));
    let button = move |hint: Hint| {
        hint.field.map(|field| {
            view! {
                <li><button type="button" class="link" on:click=move |_| {
                    follow.go.run(Spot { field: field.clone(), line: None });
                }>{hint.place}</button></li>
            }
        })
    };
    view! {
        <details class="hints" hidden=move || count.get() == 0>
            <summary>{move || match count.get() { 1 => "1 writing hint".into(), n => format!("{n} writing hints") }}</summary>
            <ul>{move || grouped(follow.hints.get()).into_iter().map(|(text, hints)| view! {
                <li>
                    <p>{text}</p>
                    <ul class="places">{hints.into_iter().map(button).collect_view()}</ul>
                </li>
            }).collect_view()}</ul>
        </details>
    }
}

/// Covers a page, to mark places on it and take clicks. It is a shortcut for the
/// mouse: everything is in the form for the keyboard and screen readers.
fn marks(engine: Engine, follow: Follow, page: usize) -> impl IntoView {
    let hover = RwSignal::new(None::<Spot>);
    let under = move |e: &MouseEvent| {
        let area = e.current_target()?.dyn_into::<Element>().ok()?.get_bounding_client_rect();
        let x = (f64::from(e.client_x()) - area.left()) / area.width();
        let y = (f64::from(e.client_y()) - area.top()) / area.height();
        engine.places.with_untracked(|p| nearest(p, page, x, y).map(Spot::from))
    };
    let boxes = move |spot: RwSignal<Option<Spot>>, class: &'static str| {
        move || {
            let spot = spot.get()?;
            engine.places.with(|places| {
                let here = places.iter().filter(|p| p.page == page && spot.has(p));
                let boxes = here.map(|p| {
                    let percent = |n: f64| format!("{:.3}%", n * 100.0);
                    view! {
                        <div class=class style:left=percent(p.area.x) style:top=percent(p.area.y)
                            style:width=percent(p.area.w) style:height=percent(p.area.h)></div>
                    }
                });
                Some(boxes.collect_view())
            })
        }
    };
    view! {
        <div class="marks" aria-hidden="true" class:clickable=move || hover.with(Option::is_some)
            on:mousemove=move |e| {
                let spot = under(&e);
                if hover.with_untracked(|h| *h != spot) {
                    hover.set(spot);
                }
            }
            on:mouseleave=move |_| hover.set(None)
            on:click=move |e| if let Some(spot) = under(&e) { follow.go.run(spot) }
        >
            {boxes(hover, "over")}
            {boxes(follow.at, "here")}
        </div>
    }
}

pub fn pdf_button(engine: Engine, download: impl Fn() + 'static) -> impl IntoView {
    view! {
        <button type="button" class="primary" id="download-pdf"
            disabled=move || engine.pdf.with(Option::is_some) || engine.status.get() == Status::Failed
            on:click=move |_| download()>
            {move || if engine.pdf.with(Option::is_some) { "Making PDF…" } else { "Download PDF" }}
        </button>
    }
}
