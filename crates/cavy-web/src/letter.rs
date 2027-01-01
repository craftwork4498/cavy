//! The form for a cover letter.

use cavy_core::Letter;
use leptos::prelude::*;

use crate::browser::today;
use crate::fields::*;
use crate::form::own_details;
use crate::look::look_card;
use crate::store::{At, Store};

pub fn letter_form(store: Store<Letter>) -> impl IntoView {
    // Follow what the letter is about, until it is given a name of its own.
    Effect::new(move |last: Option<String>| {
        let suggested = store.doc.with(Letter::suggested_title);
        if last.is_some_and(|last| last != suggested && store.title.get_untracked() == last) {
            store.title.set(suggested.clone());
            store.autosave();
        }
        suggested
    });
    view! { <For each=move || [store.shape.get()] key=|n| *n children=move |_| contents(store) /> }
}

/// An input whose hint shows what is used if it is left empty.
fn with_default(
    store: Store<Letter>,
    id: &'static str,
    label: &'static str,
    value: String,
    default: impl Fn(&Letter) -> String + Send + Sync + 'static,
    at: At<String, Letter>,
) -> impl IntoView {
    view! {
        <div class="field">
            <label for=id>{label}</label>
            <input id=id type="text" autocomplete="off" value=value placeholder=move || store.doc.with(&default)
                on:input=move |e| {
                    let value = event_target_value(&e);
                    store.type_in(id, |l| if let Some(s) = at(l) { *s = value });
                } />
        </div>
    }
}

fn contents(store: Store<Letter>) -> impl IntoView {
    let l = store.doc.get_untracked();
    let details = own_details(store, &l, "letter");
    let prompts = Memo::new(move |_| store.doc.with(Letter::prompts));
    view! {
        <form autocomplete="off" on:submit=|e| e.prevent_default()>
            <section class="card">
                <h2>"The job"</h2>
                <div class="row">
                    {text(store, "company".into(), "Company", "", l.company, at(|l: &mut Letter| Some(&mut l.company)))}
                    {text(store, "job-title".into(), "Job title", "", l.job_title, at(|l: &mut Letter| Some(&mut l.job_title)))}
                </div>
                {text(store, "reference".into(), "Reference (optional)", "From the job advert", l.reference, at(|l: &mut Letter| Some(&mut l.reference)))}
            </section>
            <section class="card">
                <h2>"Who it's to"</h2>
                {text(store, "recipient".into(), "Name", "Ms Jane Smith, or leave empty if you don't know", l.recipient, at(|l: &mut Letter| Some(&mut l.recipient)))}
                {paragraph(store, "address".into(), "Address (optional)", "The company's name is added for you.", l.address, at(|l: &mut Letter| Some(&mut l.address)))}
                <div class="row">
                    {with_default(store, "greeting", "Greeting", l.greeting, Letter::default_greeting, at(|l: &mut Letter| Some(&mut l.greeting)))}
                    {with_default(store, "closing", "Sign-off", l.closing, Letter::default_closing, at(|l: &mut Letter| Some(&mut l.closing)))}
                    {with_default(store, "date", "Date", l.date, |_| today(), at(|l: &mut Letter| Some(&mut l.date)))}
                </div>
            </section>
            <section class="card">
                <h2>"Your letter"</h2>
                {paragraph(store, "body".into(), "Text",
                    "Leave an empty line between paragraphs. **bold**, *italic* and [links](https://example.com) work here. \
                     [company] and [job title] are filled in from the boxes above, so a copy of this letter is easy to change for another job.",
                    l.body, at(|l: &mut Letter| Some(&mut l.body)))}
                <div class="prompts" aria-live="polite">
                    {move || prompts.with(|p| (!p.is_empty()).then(|| view! {
                        <p>"Still to replace:"</p>
                        <ul>{p.iter().map(|p| view! { <li>{p.clone()}</li> }).collect_view()}</ul>
                    }))}
                </div>
            </section>
            <section class="card">
                <h2>"About you"</h2>
                {details}
            </section>
            {look_card(store)}
        </form>
    }
}
