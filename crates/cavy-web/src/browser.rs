//! Small helpers around browser APIs.

use leptos::prelude::{document, window};
use wasm_bindgen::{JsCast, JsValue, closure::Closure};
use wasm_bindgen_futures::JsFuture;
use web_sys::{Blob, BlobPropertyBag, HtmlElement, Url};

pub fn by_id<T: JsCast>(id: &str) -> Option<T> {
    document().get_element_by_id(id)?.dyn_into().ok()
}

pub fn now_ms() -> f64 {
    js_sys::Date::now()
}

pub fn after_layout(f: impl FnOnce() + 'static) {
    let _ = window().request_animation_frame(Closure::once_into_js(f).unchecked_ref());
}

pub fn load(key: &str) -> Option<String> {
    window().local_storage().ok()??.get_item(key).ok()?
}

/// Whether it was saved. Storage can be full, or turned off.
pub fn save(key: &str, value: &str) -> bool {
    matches!(window().local_storage(), Ok(Some(s)) if s.set_item(key, value).is_ok())
}

pub fn forget(key: &str) {
    if let Ok(Some(s)) = window().local_storage() {
        let _ = s.remove_item(key);
    }
}

pub fn blob_url(data: &[u8], mime: &str) -> Option<String> {
    let parts = js_sys::Array::of1(&js_sys::Uint8Array::from(data));
    let options = BlobPropertyBag::new();
    options.set_type(mime);
    let blob = Blob::new_with_u8_array_sequence_and_options(&parts, &options).ok()?;
    Url::create_object_url_with_blob(&blob).ok()
}

pub fn download(name: &str, data: &[u8], mime: &str) {
    let Some(url) = blob_url(data, mime) else { return };
    let link: web_sys::HtmlAnchorElement = document().create_element("a").expect("a valid tag").unchecked_into();
    link.set_href(&url);
    link.set_download(name);
    link.click();
    // Some browsers read the data a moment after the click.
    let revoke = Closure::once_into_js(move || {
        let _ = Url::revoke_object_url(&url);
    });
    let _ = window().set_timeout_with_callback_and_timeout_and_arguments_0(revoke.unchecked_ref(), 60_000);
}

pub async fn fetch(url: &str) -> Result<Vec<u8>, JsValue> {
    let response: web_sys::Response = JsFuture::from(window().fetch_with_str(url)).await?.dyn_into()?;
    if !response.ok() {
        return Err(JsValue::from_str("download failed"));
    }
    let buffer = JsFuture::from(response.array_buffer()?).await?;
    Ok(js_sys::Uint8Array::new(&buffer).to_vec())
}

/// The date as written on a letter: "29 December 2026".
pub fn today() -> String {
    let options = js_sys::Object::new();
    for (key, value) in [("day", "numeric"), ("month", "long"), ("year", "numeric")] {
        let _ = js_sys::Reflect::set(&options, &key.into(), &value.into());
    }
    js_sys::Date::new_0().to_locale_date_string("en-GB", &options).into()
}

/// When something was edited, briefly: "today, 14:05" or "3 December".
pub fn when(ms: f64) -> String {
    let (then, now) = (js_sys::Date::new(&ms.into()), js_sys::Date::new_0());
    let day = |d: &js_sys::Date| String::from(d.to_date_string());
    let options = js_sys::Object::new();
    let set = |key: &str, value: &str| {
        let _ = js_sys::Reflect::set(&options, &key.into(), &value.into());
    };
    if day(&then) == day(&now) {
        return format!("today, {:02}:{:02}", then.get_hours(), then.get_minutes());
    }
    set("day", "numeric");
    set("month", "long");
    if then.get_full_year() != now.get_full_year() {
        set("year", "numeric");
    }
    then.to_locale_date_string("en-GB", &options).into()
}

pub async fn copy(text: &str) -> bool {
    // Missing on pages that aren't served over HTTPS.
    let has = js_sys::Reflect::has(&window().navigator(), &"clipboard".into()).unwrap_or(false);
    has && JsFuture::from(window().navigator().clipboard().write_text(text)).await.is_ok()
}

/// Make a text box as tall as its text.
pub fn fit_height(el: &HtmlElement) {
    if el.offset_parent().is_none() {
        return;
    }
    let style = el.style();
    let _ = style.set_property("height", "auto");
    let border = el.offset_height() - el.client_height();
    let _ = style.set_property("height", &format!("{}px", el.scroll_height() + border));
}

pub fn fit_all() {
    let Ok(all) = document().query_selector_all("textarea.fit") else { return };
    for i in 0..all.length() {
        if let Some(el) = all.item(i).and_then(|n| n.dyn_into::<HtmlElement>().ok()) {
            fit_height(&el);
        }
    }
}

/// Move the focus to the heading of a page that has just replaced another, so
/// that screen readers announce it and Tab starts from the top.
pub fn focus_heading() {
    after_layout(|| {
        if let Some(heading) = by_id::<HtmlElement>("page-heading") {
            let _ = heading.focus();
        }
    });
}

/// Close open pop-up menus, except one containing `keep`.
pub fn close_menus(keep: Option<&web_sys::Node>) {
    let Ok(all) = document().query_selector_all("details.menu[open]") else { return };
    for i in 0..all.length() {
        if let Some(menu) = all.item(i).and_then(|n| n.dyn_into::<web_sys::HtmlDetailsElement>().ok())
            && !menu.contains(keep)
        {
            // The focus would be lost along with the menu's items.
            if menu.contains(document().active_element().as_deref())
                && let Ok(Some(button)) = menu.query_selector("summary")
            {
                let _ = button.unchecked_into::<HtmlElement>().focus();
            }
            menu.set_open(false);
        }
    }
}
