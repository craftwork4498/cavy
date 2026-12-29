//! The pages of the CV, and what the engine is doing.

use leptos::prelude::*;

use crate::engine::{Engine, Status};

pub fn preview(engine: Engine) -> impl IntoView {
    let count = Memo::new(move |_| engine.pages.with(Vec::len));
    let state = move || match engine.status.get() {
        Status::Failed => view! {
            <p class="problem" role="alert">
                "The preview couldn't load. Check your connection and reload the page. Your CV is still saved."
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
    view! {
        <div class="preview-bar">{state}</div>
        {move || engine.error.get().map(|e| view! {
            <p class="problem" role="alert">"The preview is out of date, because the CV couldn't be laid out: " {e}</p>
        })}
        <div class="pages">
            <For each=move || 0..count.get() key=|i| *i let:i>
                <img class="page" alt=move || format!("Your CV, page {} of {}", i + 1, count.get())
                    src=move || engine.pages.with(|p| p.get(i).cloned()) />
            </For>
        </div>
    }
}

pub fn pdf_button(engine: Engine, get: impl Fn() -> cavy_core::Cv + 'static) -> impl IntoView {
    view! {
        <button type="button" class="primary" id="download-pdf"
            disabled=move || engine.pdf.with(Option::is_some) || engine.status.get() == Status::Failed
            on:click=move |_| engine.download_pdf(&get())>
            {move || if engine.pdf.with(Option::is_some) { "Making PDF…" } else { "Download PDF" }}
        </button>
    }
}
