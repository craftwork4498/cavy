//! The dialog that lists spelling and grammar mistakes. The checker is a large download,
//! so it is only fetched when this opens, and its memory is freed when it closes.

use std::collections::{BTreeSet, HashSet};

use cavy_core::prose::{Edit, Passage, Problem};
use leptos::prelude::*;
use wasm_bindgen::{JsCast, JsValue};
use web_sys::{HtmlElement, HtmlTextAreaElement, Worker};

use crate::browser::*;
use crate::dialogs::modal;
use crate::engine::{launch, post};
use crate::follow::Spot;

const WORDS: &str = "cavy.words";
const ENGLISH: &str = "cavy.english";

#[derive(Clone, PartialEq)]
enum Status {
    /// How much has downloaded, from 0 to 1.
    Loading(f64),
    Checking,
    Done,
    Failed,
}

type Found = Vec<(Passage, Problem)>;

/// Rules and the words they were ignored for, until this document is closed.
#[derive(Clone, Copy, Default)]
pub struct Ignored(RwSignal<HashSet<(String, String)>>);

/// Words to accept, in lower case.
fn words() -> BTreeSet<String> {
    load(WORDS).unwrap_or_default().lines().map(str::to_owned).collect()
}

fn english() -> String {
    load(ENGLISH).unwrap_or_else(|| "british".into())
}

fn wrong(passage: &Passage, problem: &Problem) -> String {
    passage.text.get(problem.start..problem.end).unwrap_or_default().to_owned()
}

#[derive(Clone, Copy)]
struct Speller {
    status: RwSignal<Status>,
    found: RwSignal<Found>,
    worker: StoredValue<Option<Worker>, LocalStorage>,
    /// What is being checked, and whether it has changed since.
    sent: StoredValue<Vec<Passage>>,
    waiting: StoredValue<Option<Vec<Passage>>>,
}

impl Speller {
    fn stop(self) {
        self.worker.update_value(|w| {
            if let Some(w) = w.take() {
                w.set_onmessage(None);
                w.terminate();
            }
        });
    }

    /// Get the checker for the chosen kind of English, then check these.
    fn start(self, passages: Vec<Passage>) {
        self.stop();
        self.status.set(Status::Loading(0.0));
        self.waiting.set_value(None);
        self.worker.set_value(launch("speller", ("english", english().into()), move |data| self.receive(&data)));
        self.send(passages);
        if self.worker.with_value(Option::is_none) {
            self.status.set(Status::Failed);
        }
    }

    fn check(self, passages: Vec<Passage>) {
        if self.status.get_untracked() == Status::Done {
            self.status.set(Status::Checking);
            self.send(passages);
        } else {
            self.waiting.set_value(Some(passages));
        }
    }

    fn send(self, passages: Vec<Passage>) {
        let texts: Vec<_> = passages.iter().map(|p| &p.text).collect();
        let input = serde_json::to_string(&(texts, words())).expect("strings serialise");
        self.worker.with_value(|w| {
            if let Some(w) = w {
                post(w, &[("type", "check".into()), ("files", input.as_str().into())]);
            }
        });
        self.sent.set_value(passages);
    }

    fn receive(self, data: &JsValue) {
        let get = |key: &str| js_sys::Reflect::get(data, &key.into()).unwrap_or_default();
        let text = |key: &str| get(key).as_string().unwrap_or_default();
        match text("type").as_str() {
            "progress" => self.status.set(Status::Loading(get("value").as_f64().unwrap_or(0.0))),
            "ready" => self.status.set(Status::Checking),
            "check" => {
                let mut waiting = None;
                self.waiting.update_value(|w| waiting = w.take());
                if let Some(passages) = waiting {
                    return self.send(passages);
                }
                let problems: Vec<Vec<Problem>> = serde_json::from_str(&text("found")).unwrap_or_default();
                let passages = self.sent.get_value();
                let each = passages.into_iter().zip(problems);
                self.found.set(each.flat_map(|(p, all)| all.into_iter().map(move |one| (p.clone(), one))).collect());
                self.status.set(Status::Done);
            }
            _ => {
                leptos::logging::error!("speller: {}", text("message"));
                self.status.set(Status::Failed);
            }
        }
    }
}

/// `passages` reads the document, and `fix` changes it. Not generic over the kind of
/// document, which would put all this in the download twice.
pub fn spelling_dialog(
    passages: Callback<(), Vec<Passage>>,
    fix: Callback<Vec<(Passage, Edit)>>,
    open: RwSignal<bool>,
    ignored: Ignored,
    go: Callback<Spot>,
) -> impl IntoView {
    let speller = Speller {
        status: RwSignal::new(Status::Loading(0.0)),
        found: RwSignal::new(vec![]),
        worker: StoredValue::new_local(None),
        sent: StoredValue::new(vec![]),
        waiting: StoredValue::new(None),
    };
    let passages = move || passages.run(());
    speller.start(passages());
    on_cleanup(move || speller.stop());

    let accepted = RwSignal::new(words());
    let left = Memo::new(move |_| {
        let mut found = speller.found.get();
        ignored.0.with(|i| found.retain(|(p, problem)| !i.contains(&(problem.rule.clone(), wrong(p, problem)))));
        found
    });
    let clear = Memo::new(move |_| left.with(|l| l.iter().filter(|(_, p)| p.sure).count()));

    // The button that was used goes when the list changes, so move to the one that takes
    // its place.
    let next = StoredValue::new(None::<usize>);
    Effect::new(move |_| {
        left.track();
        if speller.status.get() != Status::Done {
            return;
        }
        let mut row = None;
        next.update_value(|n| row = n.take());
        let Some(row) = row else { return };
        after_layout(move || {
            // The dialog may have closed by now, which drops the list.
            let Some(last) = left.try_with_untracked(|l| l.len().saturating_sub(1)) else { return };
            let button = document().query_selector(&format!("#problem-{} button", row.min(last))).ok().flatten();
            let to = button.and_then(|b| b.dyn_into::<HtmlElement>().ok()).or_else(|| by_id("spelling-close"));
            if let Some(to) = to {
                let _ = to.focus();
            }
        });
    });

    let apply = move |row: usize, fixes: Vec<(Passage, Edit)>| {
        next.set_value(Some(row));
        fix.run(fixes);
        speller.check(passages());
    };
    let fix_clear = move |_| {
        // Join those in the same text, from its end, as each changes the text.
        let mut done: Vec<(Passage, String)> = vec![];
        left.with_untracked(|l| {
            for (passage, problem) in l.iter().rev().filter(|(_, p)| p.sure) {
                if done.last().is_none_or(|(p, _)| p.spot != passage.spot) {
                    done.push((passage.clone(), passage.text.clone()));
                }
                if let Some((_, text)) = done.last_mut() {
                    problem.fixes[0].apply(text);
                }
            }
        });
        let whole = |(p, with): (Passage, String)| {
            let edit = Edit { start: 0, end: p.text.len(), with };
            (p, edit)
        };
        apply(0, done.into_iter().map(whole).collect());
    };
    let save_words = move |change: &dyn Fn(&mut BTreeSet<String>)| {
        // Another tab may have added some.
        let mut all = words();
        change(&mut all);
        save(WORDS, &all.iter().map(String::as_str).collect::<Vec<_>>().join("\n"));
        accepted.set(all);
        speller.check(passages());
    };

    let row = move |i: usize, passage: Passage, problem: Problem| {
        let bad = wrong(&passage, &problem);
        let (before, after) = around(&passage.text, &problem);
        let fixes: Vec<_> = problem
            .fixes
            .iter()
            .map(|edit| {
                let becomes = problem.after(&passage.text, edit);
                let label = if becomes.trim().is_empty() { "Remove it".to_owned() } else { becomes.clone() };
                let (passage, edit) = (passage.clone(), edit.clone());
                view! {
                    <button type="button" class="subtle" aria-label=format!("Change “{bad}” to “{becomes}”")
                        on:click=move |_| apply(i, vec![(passage.clone(), edit.clone())])>{label}</button>
                }
            })
            .collect();
        let ignore = {
            let key = (problem.rule.clone(), bad.clone());
            move |_| {
                next.set_value(Some(i));
                ignored.0.update(|all| {
                    all.insert(key.clone());
                });
            }
        };
        let add = (problem.rule == "SpellCheck").then(|| {
            let word = bad.to_lowercase().replace('’', "'");
            view! {
                <button type="button" aria-label=format!("Add to dictionary: “{bad}”") on:click=move |_| {
                    next.set_value(Some(i));
                    save_words(&|all| { all.insert(word.clone()); });
                }>"Add to dictionary"</button>
            }
        });
        let place = passage.spot.place.clone();
        let ignore_label = format!("Ignore “{bad}”");
        let show = move |_| {
            open.set(false);
            let line = passage.text[..problem.start].matches('\n').count();
            go.run(Spot { field: passage.spot.field.clone(), line: Some(line) });
            let units = |to: usize| passage.text[..to].encode_utf16().count() as u32;
            let (field, start, end) = (passage.spot.field.clone(), units(problem.start), units(problem.end));
            // After that has moved there.
            after_layout(move || {
                after_layout(move || {
                    if let Some(area) = by_id::<HtmlTextAreaElement>(&field) {
                        let _ = area.set_selection_range(start, end);
                    }
                })
            });
        };
        view! {
            <li id=format!("problem-{i}")>
                <p class="quote">{before}<mark>{bad}</mark>{after}</p>
                <p class="hint">{quoted(&problem.message)}</p>
                <div class="row">
                    {fixes}
                    <button type="button" aria-label=ignore_label on:click=ignore>"Ignore"</button>
                    {add}
                </div>
                <button type="button" class="link hint" title="Go to it in the form" on:click=show>{place}</button>
            </li>
        }
    };

    let summary = move || match speller.status.get() {
        Status::Loading(value) => {
            format!("Getting the checker, which is a 3 MB download the first time: {:.0}%", value * 100.0)
        }
        Status::Failed => "The checker couldn't start. Check your connection, then close this and try again.".into(),
        Status::Checking if left.with(Vec::is_empty) => "Checking…".into(),
        Status::Checking | Status::Done => match left.with(Vec::len) {
            0 => "Nothing looks wrong. It can miss things, so read it through too.".into(),
            1 => "1 thing to look at.".to_owned(),
            n => format!("{n} things to look at."),
        },
    };
    let kinds = [
        ("british", "British"),
        ("american", "American"),
        ("australian", "Australian"),
        ("canadian", "Canadian"),
        ("indian", "Indian"),
    ];
    let chosen = english();
    let body = view! {
        <p role="status">{summary}</p>
        {move || (clear.get() > 1).then(|| view! {
            <button type="button" class="subtle" id="fix-clear" on:click=fix_clear>{move || format!("Fix the {} clear mistakes", clear.get())}</button>
        })}
        <ul class="problems">
            {move || left.get().into_iter().enumerate().map(|(i, (passage, problem))| row(i, passage, problem)).collect_view()}
        </ul>
        {move || accepted.with(|a| (!a.is_empty()).then(|| view! {
            <details class="words">
                <summary>{format!("Your dictionary ({})", a.len())}</summary>
                <ul>
                    {a.iter().cloned().map(|word| view! {
                        <li>{word.clone()}
                            <button type="button" class="icon" aria-label=format!("Remove “{word}” from your dictionary") on:click=move |_| {
                                save_words(&|all| { all.remove(&word); });
                                after_layout(|| {
                                    if let Some(close) = by_id::<HtmlElement>("spelling-close") {
                                        let _ = close.focus();
                                    }
                                });
                            }>"×"</button>
                        </li>
                    }).collect_view()}
                </ul>
            </details>
        }))}
        <div class="row end finish">
            <label class="english">"English "
                <select id="english" on:change=move |e| {
                    save(ENGLISH, &event_target_value(&e));
                    speller.found.set(vec![]);
                    speller.start(passages());
                }>
                    {kinds.map(|(value, label)| view! { <option value=value selected=value == chosen>{label}</option> }).collect_view()}
                </select>
            </label>
            <button type="button" class="primary" id="spelling-close" on:click=move |_| open.set(false)>"Done"</button>
        </div>
        <p class="hint">"This checks sentences, not titles, names or skills. It runs in your browser, so your text isn't sent anywhere."</p>
    };
    modal("Spelling and grammar", move || open.set(false), body)
}

/// Harper's messages mark words as code does.
fn quoted(message: &str) -> String {
    let parts = message.split('`').enumerate();
    parts.map(|(i, part)| if i % 2 == 1 { format!("“{part}”") } else { part.to_owned() }).collect()
}

/// A few words on each side of a problem, from the same line.
fn around(text: &str, problem: &Problem) -> (String, String) {
    const NEAR: usize = 50;
    let line = |c: &char| *c != '\n';
    let (before, after) = (&text[..problem.start], &text[problem.end..]);
    let mut left: Vec<char> = before.chars().rev().take_while(line).take(NEAR + 1).collect();
    let mut right: Vec<char> = after.chars().take_while(line).take(NEAR + 1).collect();
    for side in [&mut left, &mut right] {
        if side.len() > NEAR {
            // Whole words only.
            let end = side.iter().rposition(|c| c.is_whitespace()).unwrap_or(NEAR);
            side.truncate(end + 1);
            side.push('…');
        }
    }
    (left.into_iter().rev().collect(), right.into_iter().collect())
}
