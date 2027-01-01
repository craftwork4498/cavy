//! The editing form.

use std::collections::BTreeMap;
use std::sync::Arc;

use cavy_core::copy::Place;
use cavy_core::*;
use leptos::prelude::*;

use crate::dialogs::copy_dialog;
use crate::documents::title_or;
use crate::editor::Editable;
use crate::fields::*;
use crate::library;
use crate::look::look_card;
use crate::store::{At, Store};

const FORMATTING: &str = "**bold**, *italic* and [links](https://example.com) work here and in bullets.";

pub fn form(store: Store) -> impl IntoView {
    // A new key each time makes new elements. Reused inputs would keep showing
    // what was typed in them, even after undo.
    let copying = RwSignal::new(None);
    // People with one CV have no use for the buttons.
    let copying_to = (!store.other_cvs().is_empty()).then_some(copying);
    view! {
        <For each=move || [store.shape.get()] key=|n| *n children=move |_| contents(store, copying_to) />
        {move || copying.get().map(|place| copy_dialog(store, place, copying))}
    }
}

/// What the cards need to know about the other CVs.
#[derive(Clone)]
struct Others {
    copying: Copying,
    /// The CVs that share each linked item.
    linked: Arc<BTreeMap<String, Vec<String>>>,
}

impl Others {
    fn new(store: Store, copying: Copying) -> Others {
        let mut linked = store.doc.with_untracked(links::linked).into_keys().map(|l| (l, vec![])).collect();
        let fill = |all: &mut BTreeMap<String, Vec<String>>| {
            for other in store.other_cvs() {
                for link in links::linked(&other.cv).keys() {
                    if let Some(titles) = all.get_mut(link) {
                        titles.push(title_or(&other.title, Cv::UNTITLED));
                    }
                }
            }
        };
        // Reading them all takes a moment, so only when there is something to find.
        if !BTreeMap::is_empty(&linked) {
            fill(&mut linked);
        }
        linked.retain(|_, titles| !titles.is_empty());
        Others { copying, linked: Arc::new(linked) }
    }

    fn sharing(&self, link: &Option<String>) -> Option<&Vec<String>> {
        self.linked.get(link.as_ref()?)
    }
}

/// Says which other CVs an edit here will change, and offers to stop that.
fn link_note(store: Store, id: &str, titles: Option<&Vec<String>>, link: At<Option<String>>) -> impl IntoView + use<> {
    let names = titles.map(|t| match &t[..] {
        [a] => format!("“{a}”"),
        [a, b] => format!("“{a}” and “{b}”"),
        [a, b, c] => format!("“{a}”, “{b}” and “{c}”"),
        [a, b, rest @ ..] => format!("“{a}”, “{b}” and {} others", rest.len()),
        [] => String::new(),
    });
    let (unlink_id, focus) = (format!("{id}-unlink"), format!("{id}-fold"));
    names.map(|names| {
        view! {
            <p class="hint">
                {format!("Linked with {names}. Changes here appear there too, except for what you hide. ")}
                <button type="button" class="link" id=unlink_id on:click=move |_| {
                    store.change(Some(focus.clone().into()), |cv| if let Some(l) = link(cv) { *l = None });
                }>"Unlink"</button>
            </p>
        }
    })
}

/// Opens the dialog for copying to a place in this CV, if there is anywhere to
/// copy from.
type Copying = Option<RwSignal<Option<Place>>>;

fn copy_button(copying: Copying, place: Place, class: &'static str) -> impl IntoView {
    copying.map(|copying| {
        let id = match place {
            Place::Sections => "copy-sections".into(),
            Place::Section(i) => format!("s{i}-copy"),
        };
        view! {
            <button type="button" class=class id=id on:click=move |_| copying.set(Some(place))>"Copy from another CV"</button>
        }
    })
}

/// Fold everything, for an outline that is easy to reorder, or unfold it again.
fn sections_head(store: Store, sections: &[Section]) -> impl IntoView + use<> {
    let all_folded = sections.iter().all(|s| s.collapsed);
    (!sections.is_empty()).then(|| {
        view! {
            <div class="sections-head">
                <h2>"Sections"</h2>
                <button type="button" class="add" id="fold-all" on:click=move |_| {
                    store.fold("fold-all".into(), |cv| cv.sections.iter_mut().for_each(|s| s.fold(!all_folded)));
                }>{if all_folded { "Expand all" } else { "Collapse all" }}</button>
            </div>
        }
    })
}

fn contents(store: Store, copying: Copying) -> impl IntoView {
    let others = Others::new(store, copying);
    let cv = store.doc.get_untracked();
    let sections = at(|cv: &mut Cv| Some(&mut cv.sections));
    let len = cv.sections.len();
    view! {
            <form autocomplete="off" on:submit=|e| e.prevent_default()>
                {details(store, &cv)}
                {look_card(store)}
                {sections_head(store, &cv.sections)}
                {cv.sections.into_iter().enumerate().map(|(i, s)| section(store, others.clone(), i, len, s, sections.clone())).collect_view()}
                <div class="card add-section">
                    <h2>"Add a section"</h2>
                    <div class="row">
                        {add_section(store, len, "Jobs", "Employment", || Body::Employment { employers: vec![Employer::blank()] })}
                        {add_section(store, len, "Dated items", "Projects", || Body::Entries { entries: vec![Entry::default()] })}
                        {add_section(store, len, "Skills", "Skills", || Body::Skills { skills: vec![Skill::default()], columns: 0 })}
                        {add_section(store, len, "Text", "Interests", Body::default)}
                        {copy_button(copying, Place::Sections, "subtle")}
                    </div>
                    <p class="hint">"Use dated items for education, projects, publications, volunteering and certificates."</p>
                </div>
            </form>
    }
}

fn add_section(
    store: Store,
    len: usize,
    label: &'static str,
    title: &'static str,
    body: impl Fn() -> Body + 'static,
) -> impl IntoView {
    view! {
        <button type="button" class="subtle" on:click=move |_| {
            store.change(Some(format!("s{len}-title").into()), |cv| {
                cv.sections.push(Section { title: title.into(), body: body(), ..Default::default() });
            });
        }>{label}</button>
    }
}

/// The card for the details that documents share.
pub fn shared_details(store: Store) -> impl IntoView {
    let card = move |_| {
        view! {
            <section class="card">
                <h2>"Your details"</h2>
                <p class="hint">"Used in every document, except those you give details of their own."</p>
                {store.doc.with_untracked(|cv| name_and_contact(store, cv))}
            </section>
        }
    };
    view! { <For each=move || [store.shape.get()] key=|n| *n children=card /> }
}

fn details(store: Store, cv: &Cv) -> impl IntoView + use<> {
    view! {
        <section class="card">
            <h2>"About you"</h2>
            {own_details(store, cv, "CV")}
            {paragraph(store, "profile".into(), "Profile",
                &format!("Two or three sentences: what you do, what you are good at, what you have delivered. {FORMATTING}"),
                cv.profile.clone(), at(|cv: &mut Cv| Some(&mut cv.profile)))}
        </section>
    }
}

/// The name and contact details of one document, saying where an edit here will
/// show up and offering the other choice.
pub fn own_details<D: Doc>(store: Store<D>, doc: &D, what: &'static str) -> impl IntoView + use<D> {
    let scope = if doc.own_details() {
        view! {
            <p class="hint">
                {format!("These details are only for this {what}. ")}
                <button type="button" class="link" id="details-scope" on:click=move |_| {
                    store.change(Some("details-scope".to_owned().into()), |doc| {
                        doc.set_own_details(false);
                        if let Some(details) = library::details() {
                            doc.set_details(details);
                        }
                    });
                }>"Use my shared details"</button>
            </p>
        }
        .into_any()
    } else {
        view! {
            <p class="hint">
                "Your name and contact details are shared by all your documents. "
                <button type="button" class="link" id="details-scope" on:click=move |_| {
                    store.change(Some("name".to_owned().into()), |doc| doc.set_own_details(true));
                }>"Use different ones here"</button>
            </p>
        }
        .into_any()
    };
    view! {
        {scope}
        {name_and_contact(store, doc)}
    }
}

fn name_and_contact<D: Doc>(store: Store<D>, doc: &D) -> impl IntoView + use<D> {
    let details = doc.details();
    let contacts = at(|d: &mut D| Some(d.contact()));
    let len = details.contact.len();
    let rows: Vec<_> = details
        .contact
        .iter()
        .enumerate()
        .map(|(i, value)| {
            let id = format!("contact-{i}");
            let field = id.clone();
            let placeholder = ["Email", "Phone", "Town, country"].get(i).copied().unwrap_or("Website or other");
            view! {
                <li>
                    <input id=id.clone() type="text" autocomplete="off" value=value.clone() placeholder=placeholder
                        aria-label=format!("Contact detail {}", i + 1)
                        on:input=move |e| {
                            let value = event_target_value(&e);
                            store.type_in(&field, |d| if let Some(c) = d.contact().get_mut(i) { *c = value });
                        } />
                    {list_buttons(store, id, "contact detail", i, len, contacts.clone())}
                </li>
            }
        })
        .collect();
    view! {
        {text(store, "name".into(), "Name", "Your full name", details.name, at(|d: &mut D| Some(d.name())))}
        <fieldset class="field">
            <legend>"Contact details"</legend>
            <ul class="contacts">{rows}</ul>
            {add(store, "+ Contact detail", format!("contact-{len}"), contacts, String::new)}
        </fieldset>
    }
}

/// A foldable, draggable box around an item. Only the parts that vary between
/// sections, employers and entries are passed in.
struct Shell<T> {
    id: String,
    list_id: String,
    what: &'static str,
    index: usize,
    len: usize,
    list: At<Vec<T>>,
    collapsed: bool,
    hidden: bool,
    linked: bool,
    summary: String,
    fold: At<bool>,
    hide: At<bool>,
}

fn shell<T: Send + Sync + 'static>(
    store: Store,
    s: Shell<T>,
    title: impl IntoView + 'static,
    options: impl IntoView + 'static,
    body: impl IntoView + 'static,
) -> impl IntoView {
    let Shell { id, list_id, what, index, len, list, collapsed, hidden, linked, summary, fold, hide } = s;
    let (over, drop) = drop_target(store, list_id.clone(), index, list.clone());
    let fold_id = format!("{id}-fold");
    let hide_id = format!("{id}-hide");
    let (fold_focus, hide_focus) = (fold_id.clone(), hide_id.clone());
    let is_section = what == "section";
    view! {
        <section class="card" class:nested=!is_section class:hidden-item=hidden class:collapsed=collapsed
            on:dragover=over on:drop=drop on:dragleave=|e| mark_drop(&e, false)>
            <div class="card-head">
                <span class="grip" draggable="true" title="Drag to reorder" aria-hidden="true"
                    on:dragstart=move |e| {
                        store.dragged.set_value(Some((list_id.clone(), index)));
                        if let Some(data) = e.data_transfer() {
                            // Firefox only starts a drag that carries data.
                            let _ = data.set_data("text/plain", "");
                        }
                    }
                    on:dragend=move |_| store.dragged.set_value(None)
                >"⠿"</span>
                <button type="button" class="icon fold" id=fold_id aria-expanded=(!collapsed).to_string()
                    aria-label=format!("Show or fold {what}: {summary}")
                    on:click=move |_| store.fold(fold_focus.clone(), |cv| if let Some(c) = fold(cv) { *c = !*c })
                >{if collapsed { "▸" } else { "▾" }}</button>
                <div class="card-title">{title}</div>
                {linked.then(|| view! { <span class="badge">"Linked"</span> })}
                {hidden.then(|| view! { <span class="badge">"Hidden"</span> })}
                <button type="button" class="icon" id=hide_id aria-pressed=hidden.to_string()
                    title=if hidden { "Show in the CV" } else { "Hide from the CV, but keep it here" }
                    on:click=move |_| store.change(Some(hide_focus.clone().into()), |cv| if let Some(h) = hide(cv) { *h = !*h })
                >{if hidden { "Show" } else { "Hide" }}</button>
                {list_buttons(store, id, what, index, len, list)}
            </div>
            {(!collapsed).then(|| view! { <div class="card-body">{options}{body}</div> })}
        </section>
    }
}

fn section(store: Store, others: Others, i: usize, len: usize, s: Section, list: At<Vec<Section>>) -> impl IntoView {
    let id = format!("s{i}");
    let copying = others.copying;
    let page_break = s.page_break;
    let title = {
        let field = format!("{id}-title");
        view! {
            <input id=field.clone() type="text" class="section-title" autocomplete="off" value=s.title.clone()
                aria-label="Section title" placeholder="Section title"
                on:input=move |e| {
                    let value = event_target_value(&e);
                    store.type_in(&field, |cv| if let Some(s) = cv.sections.get_mut(i) { s.title = value });
                } />
        }
    };
    let options = (i > 0).then(|| {
        view! {
            <label class="check">
                <input type="checkbox" checked=page_break on:change=move |e| {
                    let on = event_target_checked(&e);
                    store.type_in("page-break", |cv| if let Some(s) = cv.sections.get_mut(i) { s.page_break = on });
                } />
                "Start on a new page"
            </label>
        }
    });
    let body = match s.body {
        Body::Employment { employers } => {
            let list = at(move |cv: &mut Cv| match &mut cv.sections.get_mut(i)?.body {
                Body::Employment { employers } => Some(employers),
                _ => None,
            });
            let len = employers.len();
            view! {
                {employers.into_iter().enumerate().map(|(j, e)| employer(store, &others, format!("s{i}"), j, len, e, list.clone())).collect_view()}
                <div>
                    {add(store, "+ Employer", format!("s{i}-e{len}-company"), list, Employer::blank)}
                    {copy_button(copying, Place::Section(i), "add")}
                </div>
            }
            .into_any()
        }
        Body::Entries { entries } => {
            let list = at(move |cv: &mut Cv| match &mut cv.sections.get_mut(i)?.body {
                Body::Entries { entries } => Some(entries),
                _ => None,
            });
            let len = entries.len();
            view! {
                {entries.into_iter().enumerate().map(|(j, e)| entry(store, &others, format!("s{i}"), j, len, e, list.clone())).collect_view()}
                <div>
                    {add(store, "+ Item", format!("s{i}-e{len}-title"), list, Entry::default)}
                    {copy_button(copying, Place::Section(i), "add")}
                </div>
            }
            .into_any()
        }
        Body::Skills { skills, columns } => {
            let list = at(move |cv: &mut Cv| match &mut cv.sections.get_mut(i)?.body {
                Body::Skills { skills, .. } => Some(skills),
                _ => None,
            });
            let len = skills.len();
            view! {
                <div class="field">
                    <label for=format!("s{i}-columns")>"Layout"</label>
                    <select id=format!("s{i}-columns") class="layout" aria-describedby=format!("s{i}-columns-hint")
                        on:change=move |e| {
                            let count = event_target_value(&e).parse().unwrap_or(0);
                            store.type_in("skill-columns", |cv| {
                                if let Some(Body::Skills { columns, .. }) = cv.sections.get_mut(i).map(|s| &mut s.body) {
                                    *columns = count;
                                }
                            });
                        }>
                        <option value="0" selected=columns == 0>"One line per category"</option>
                        <option value="2" selected=columns == 2>"2 columns"</option>
                        <option value="3" selected=columns == 3>"3 columns"</option>
                    </select>
                    <p class="hint" id=format!("s{i}-columns-hint")>
                        "Separate skills with commas. Columns take more space, and some recruitment software misreads them."
                    </p>
                </div>
                <ul class="skills">
                    {skills.into_iter().enumerate().map(|(j, s)| skill(store, format!("s{i}-k{j}"), j, len, s, list.clone())).collect_view()}
                </ul>
                <div>
                    {add(store, "+ Category", format!("s{i}-k{len}"), list, Skill::default)}
                    {copy_button(copying, Place::Section(i), "add")}
                </div>
            }
            .into_any()
        }
        Body::Text { text } => paragraph(
            store,
            format!("s{i}-text"),
            "Text",
            "Leave an empty line between paragraphs.",
            text,
            at(move |cv: &mut Cv| match &mut cv.sections.get_mut(i)?.body {
                Body::Text { text } => Some(text),
                _ => None,
            }),
        )
        .into_any(),
    };
    shell(
        store,
        Shell {
            id,
            list_id: "sections".into(),
            what: "section",
            index: i,
            len,
            list,
            collapsed: s.collapsed,
            hidden: s.hidden,
            linked: false,
            summary: s.title,
            fold: at(move |cv: &mut Cv| Some(&mut cv.sections.get_mut(i)?.collapsed)),
            hide: at(move |cv: &mut Cv| Some(&mut cv.sections.get_mut(i)?.hidden)),
        },
        title,
        options,
        body,
    )
}

/// Reach a part of an item in a list.
fn part<T: 'static, P: 'static>(list: &At<Vec<T>>, i: usize, f: fn(&mut T) -> &mut P) -> At<P> {
    let list = list.clone();
    at(move |cv: &mut Cv| list(cv)?.get_mut(i).map(f))
}

/// What to call an item in its heading.
fn name_or(name: &str, fallback: &'static str) -> String {
    if name.trim().is_empty() { fallback.into() } else { name.into() }
}

fn employer(
    store: Store,
    others: &Others,
    parent: String,
    j: usize,
    len: usize,
    e: Employer,
    list: At<Vec<Employer>>,
) -> impl IntoView + use<> {
    let sharing = others.sharing(&e.link);
    let id = format!("{parent}-e{j}");
    let roles = part(&list, j, |e| &mut e.roles);
    let role_count = e.roles.len();
    let summary = name_or(&e.company, "New employer");
    let body = view! {
        {link_note(store, &id, sharing, part(&list, j, |e| &mut e.link))}
        {text(store, format!("{id}-company"), "Company", "", e.company, part(&list, j, |e| &mut e.company))}
        {e.roles.into_iter().enumerate().map(|(k, r)| role(store, format!("{id}-r{k}"), k, role_count, r, roles.clone())).collect_view()}
        <div>
            <button type="button" class="add" on:click={
                let (roles, focus) = (roles.clone(), format!("{id}-r0-title"));
                move |_| store.change(Some(focus.clone().into()), |cv| {
                    // Newest first.
                    if let Some(roles) = roles(cv) { roles.insert(0, Role::blank()) }
                })
            }>"+ Newer role here"</button>
            {add(store, "+ Older role here", format!("{id}-r{role_count}-title"), roles, || Role { until: String::new(), ..Role::blank() })}
        </div>
    };
    shell(
        store,
        Shell {
            id,
            list_id: format!("{parent}-employers"),
            what: "employer",
            index: j,
            len,
            fold: part(&list, j, |e| &mut e.collapsed),
            hide: part(&list, j, |e| &mut e.hidden),
            list,
            collapsed: e.collapsed,
            hidden: e.hidden,
            linked: sharing.is_some(),
            summary: summary.clone(),
        },
        view! { <h3>{summary}</h3> },
        (),
        body,
    )
}

fn role(store: Store, id: String, k: usize, len: usize, r: Role, list: At<Vec<Role>>) -> impl IntoView {
    let hide = part(&list, k, |r| &mut r.hidden);
    let hide_id = format!("{id}-hide");
    let focus = hide_id.clone();
    // One role needs no controls of its own: use the employer's.
    let tools = (len > 1).then(|| {
        view! {
            <div class="role-head">
                <h4>{name_or(&r.title, "New role")}</h4>
                {r.hidden.then(|| view! { <span class="badge">"Hidden"</span> })}
                <button type="button" class="icon" id=hide_id aria-pressed=r.hidden.to_string()
                    on:click=move |_| store.change(Some(focus.clone().into()), |cv| if let Some(h) = hide(cv) { *h = !*h })
                >{if r.hidden { "Show" } else { "Hide" }}</button>
                {list_buttons(store, id.clone(), "role", k, len, list.clone())}
            </div>
        }
    });
    view! {
        <div class="role" class:hidden-item={r.hidden && len > 1}>
            {tools}
            {text(store, format!("{id}-title"), "Job title", "", r.title, part(&list, k, |r| &mut r.title))}
            <div class="row">
                {date(store, format!("{id}-from"), "From", r.from, part(&list, k, |r| &mut r.from), false)}
                {date(store, format!("{id}-until"), "Until", r.until, part(&list, k, |r| &mut r.until), true)}
            </div>
            {bullets(store, id, r.bullets.0, part(&list, k, |r| &mut r.bullets.0))}
        </div>
    }
}

fn entry(
    store: Store,
    others: &Others,
    parent: String,
    j: usize,
    len: usize,
    e: Entry,
    list: At<Vec<Entry>>,
) -> impl IntoView + use<> {
    let sharing = others.sharing(&e.link);
    let id = format!("{parent}-e{j}");
    let summary = name_or(&e.title, "New item");
    let body = view! {
        {link_note(store, &id, sharing, part(&list, j, |e| &mut e.link))}
        <div class="row">
            {text(store, format!("{id}-title"), "Title", "Degree, project, paper…", e.title, part(&list, j, |e| &mut e.title))}
            {text(store, format!("{id}-org"), "Organisation", "", e.organisation, part(&list, j, |e| &mut e.organisation))}
        </div>
        <div class="row">
            {date(store, format!("{id}-from"), "From", e.from, part(&list, j, |e| &mut e.from), false)}
            {date(store, format!("{id}-until"), "Until", e.until, part(&list, j, |e| &mut e.until), true)}
            {text(store, format!("{id}-note"), "Note after the dates", "Distinction, valid to 2029…", e.note, part(&list, j, |e| &mut e.note))}
        </div>
        {bullets(store, id.clone(), e.bullets.0, part(&list, j, |e| &mut e.bullets.0))}
    };
    shell(
        store,
        Shell {
            id,
            list_id: format!("{parent}-entries"),
            what: "item",
            index: j,
            len,
            fold: part(&list, j, |e| &mut e.collapsed),
            hide: part(&list, j, |e| &mut e.hidden),
            list,
            collapsed: e.collapsed,
            hidden: e.hidden,
            linked: sharing.is_some(),
            summary: summary.clone(),
        },
        view! { <h3>{summary}</h3> },
        (),
        body,
    )
}

fn skill(store: Store, id: String, j: usize, len: usize, s: Skill, list: At<Vec<Skill>>) -> impl IntoView {
    view! {
        <li>
            <div class="row">
                {text(store, id.clone(), "Category", "Languages", s.label, part(&list, j, |s| &mut s.label))}
                {text(store, format!("{id}-items"), "Skills", "Rust, Go, Python", s.items, part(&list, j, |s| &mut s.items))}
            </div>
            {list_buttons(store, id, "category", j, len, list)}
        </li>
    }
}
