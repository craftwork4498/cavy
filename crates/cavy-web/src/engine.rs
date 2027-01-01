//! Talks to the Typst engine in `worker.js`.

use cavy_core::Doc;
use cavy_core::look::Font;
use cavy_core::places::{Area, Mark, Place, places};
use cavy_core::typst::File;
use leptos::prelude::*;
use wasm_bindgen::{JsCast, JsValue, closure::Closure};
use web_sys::{HtmlMetaElement, MessageEvent, Url, Worker};

use crate::browser::*;

#[derive(Clone, PartialEq)]
pub enum Status {
    /// How much has downloaded, from 0 to 1.
    Loading(f64),
    Ready,
    /// The engine couldn't start, so there is no preview or PDF.
    Failed,
}

/// What one render needs.
#[derive(Clone, Default)]
struct Job {
    files: Vec<File>,
    fonts: Vec<Font>,
}

impl Job {
    fn new(doc: &impl Doc) -> Job {
        Job { files: doc.typst_files(&today()), fonts: doc.look().fonts() }
    }
}

#[derive(Clone, Copy)]
pub struct Engine {
    pub status: RwSignal<Status>,
    /// One image URL per page of the last good render.
    pub pages: RwSignal<Vec<String>>,
    /// Where each field is on those pages.
    pub places: RwSignal<Vec<Place>>,
    pub error: RwSignal<Option<String>>,
    pub rendering: RwSignal<bool>,
    /// The file name of a PDF being made.
    pub pdf: RwSignal<Option<String>>,
    worker: StoredValue<Option<Worker>, LocalStorage>,
    /// A newer version to render once the current one is done.
    next: StoredValue<Option<Job>>,
    /// The files being rendered.
    current: StoredValue<Vec<File>>,
    /// The render under way is of a document no longer shown.
    discard: StoredValue<bool>,
    /// Images already replaced, kept until the new ones have been drawn.
    stale: StoredValue<Vec<String>>,
}

impl Engine {
    pub fn start() -> Engine {
        let engine = Engine {
            status: RwSignal::new(Status::Loading(0.0)),
            pages: RwSignal::new(vec![]),
            places: RwSignal::new(vec![]),
            error: RwSignal::new(None),
            rendering: RwSignal::new(false),
            pdf: RwSignal::new(None),
            worker: StoredValue::new_local(None),
            next: StoredValue::new(None),
            current: StoredValue::new(vec![]),
            discard: StoredValue::new(false),
            stale: StoredValue::new(vec![]),
        };
        if engine.launch().is_none() {
            engine.status.set(Status::Failed);
        }
        engine
    }

    fn launch(self) -> Option<()> {
        // The others only when a document uses them.
        let fonts = font_urls(&[Font::default()]);
        self.worker.set_value(Some(launch("engine", ("fonts", fonts), move |data| self.receive(&data))?));
        Some(())
    }

    /// Forget the last document before showing another.
    pub fn reset(self) {
        self.pages.update(|pages| {
            for page in pages.drain(..) {
                let _ = Url::revoke_object_url(&page);
            }
        });
        self.places.set(vec![]);
        self.error.set(None);
        self.next.set_value(None);
        self.discard.set_value(self.rendering.get_untracked());
    }

    /// Render the preview. If one is already being made, only the newest
    /// request waits for it.
    pub fn render(self, doc: &impl Doc) {
        let job = Job::new(doc);
        if self.rendering.get_untracked() {
            self.next.set_value(Some(job));
        } else {
            self.rendering.set(true);
            self.send_svg(job);
        }
    }

    fn send_svg(self, job: Job) {
        self.send("svg", &job);
        self.current.set_value(job.files);
    }

    pub fn download_pdf(self, doc: &impl Doc) {
        if self.pdf.get_untracked().is_none() {
            self.pdf.set(Some(format!("{}.pdf", doc.export_name())));
            self.send("pdf", &Job::new(doc));
        }
    }

    fn send(self, kind: &str, job: &Job) {
        let files: Vec<_> = job.files.iter().map(|f| (&f.path, &f.text)).collect();
        let files = serde_json::to_string(&files).expect("strings serialise");
        self.worker.with_value(|w| {
            if let Some(w) = w {
                post(w, &[("type", kind.into()), ("files", files.as_str().into()), ("fonts", font_urls(&job.fonts))]);
            }
        });
    }

    fn receive(self, data: &JsValue) {
        let get = |key: &str| js_sys::Reflect::get(data, &key.into()).unwrap_or_default();
        let text = |key: &str| get(key).as_string().unwrap_or_default();
        match text("type").as_str() {
            "progress" => self.status.set(Status::Loading(get("value").as_f64().unwrap_or(0.0))),
            "ready" => {
                self.status.set(Status::Ready);
                // Only now, so that it copies these files rather than downloading them again.
                let _ = work_offline();
            }
            "svg" if self.discard.get_value() => {
                self.discard.set_value(false);
                self.rendered();
            }
            "svg" => {
                let pages = js_sys::Array::from(&get("pages"));
                let urls = pages.iter().filter_map(|p| blob_url(p.as_string()?.as_bytes(), "image/svg+xml")).collect();
                let replaced = self.pages.get_untracked();
                self.places.set(self.current.with_value(|files| places(files, read_marks(&text("marks")))));
                self.pages.set(urls);
                self.error.set(None);
                self.stale.update_value(|stale| {
                    for old in std::mem::replace(stale, replaced) {
                        let _ = Url::revoke_object_url(&old);
                    }
                });
                self.rendered();
            }
            "pdf" => {
                if let Some(name) = self.pdf.get_untracked() {
                    download(&name, &js_sys::Uint8Array::from(get("bytes")).to_vec(), "application/pdf");
                }
                self.pdf.set(None);
            }
            _ => match text("of").as_str() {
                "init" => {
                    leptos::logging::error!("engine: {}", text("message"));
                    self.status.set(Status::Failed);
                    self.pdf.set(None);
                }
                "pdf" => {
                    self.error.set(Some(text("message")));
                    self.pdf.set(None);
                }
                _ => {
                    if !self.discard.get_value() {
                        self.error.set(Some(text("message")));
                    }
                    self.discard.set_value(false);
                    self.rendered();
                }
            },
        }
    }

    fn rendered(self) {
        let mut next = None;
        self.next.update_value(|n| next = n.take());
        match next {
            Some(job) => self.send_svg(job),
            None => self.rendering.set(false),
        }
    }
}

fn url(path: &str) -> Option<String> {
    Some(Url::new_with_base(path, &document().base_uri().ok()??).ok()?.href())
}

fn font_urls(fonts: &[Font]) -> JsValue {
    let files = fonts.iter().flat_map(|f| f.files());
    files.filter_map(|name| Some(JsValue::from(url(&format!("fonts/{name}"))?))).collect::<js_sys::Array>().into()
}

/// Keep a copy of the site, for use without a connection. See `sw.js`. Browsers don't
/// allow it in some private windows, which is no loss.
fn work_offline() -> Option<()> {
    let meta = document().query_selector("meta[name=cavy-offline]").ok()??;
    let script = meta.dyn_into::<HtmlMetaElement>().ok().map(|m| m.content()).filter(|s| !s.is_empty())?;
    // Missing altogether on pages that aren't secure.
    let navigator: JsValue = window().navigator().into();
    js_sys::Reflect::get(&navigator, &"serviceWorker".into()).ok().filter(JsValue::is_object)?;
    let registered = window().navigator().service_worker().register(&url(&script)?);
    wasm_bindgen_futures::spawn_local(async move {
        let _ = wasm_bindgen_futures::JsFuture::from(registered).await;
    });
    Some(())
}

/// Start `worker.js` with one of the wasm modules that `post-build.sh` adds, and what
/// that one needs.
pub fn launch(module: &str, needs: (&str, JsValue), receive: impl Fn(JsValue) + 'static) -> Option<Worker> {
    let meta = document().query_selector(&format!("meta[name=cavy-{module}]")).ok()??;
    let content = meta.dyn_into::<HtmlMetaElement>().ok()?.content();
    let (file, size) = content.split_once(' ')?;
    let size: f64 = size.parse().ok()?;

    // The module's name in the address also refreshes an old cached script.
    let worker = Worker::new(&url(&format!("worker.js?{file}"))?).ok()?;
    let on_message = Closure::<dyn Fn(MessageEvent)>::new(move |e: MessageEvent| receive(e.data()));
    worker.set_onmessage(Some(on_message.as_ref().unchecked_ref()));
    on_message.forget();
    post(&worker, &[("type", "init".into()), ("engine", url(file)?.into()), ("size", size.into()), needs]);
    Some(worker)
}

fn read_marks(json: &str) -> Vec<Mark> {
    type Raw = (usize, String, usize, usize, [f64; 4]);
    let marks: Vec<Raw> = serde_json::from_str(json).unwrap_or_default();
    let area = |[x, y, w, h]: [f64; 4]| Area { x, y, w, h };
    marks.into_iter().map(|(page, path, start, end, a)| Mark { page, path, start, end, area: area(a) }).collect()
}

pub fn post(worker: &Worker, fields: &[(&str, JsValue)]) {
    let message = js_sys::Object::new();
    for (key, value) in fields {
        let _ = js_sys::Reflect::set(&message, &(*key).into(), value);
    }
    let _ = worker.post_message(&message);
}
