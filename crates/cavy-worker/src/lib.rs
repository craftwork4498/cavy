//! The interface `worker.js` uses to run the compiler.
//!
//! It is plain numbers and memory rather than wasm-bindgen, since only a few
//! buffers cross over. To pass data in, the caller gets space from [`input`] and
//! fills it. Results are left in a buffer found with [`output`], and each call
//! returns its length, or a negative length if it holds an error message.
//!
//! Rust's `static` rules need locks, but a worker has one thread.

use std::sync::Mutex;

use cavy_render::{PagedDocument, Renderer, pdf, svg_pages};

static FONTS: Mutex<Vec<Vec<u8>>> = Mutex::new(Vec::new());
static RENDERER: Mutex<Option<Renderer>> = Mutex::new(None);
static INPUT: Mutex<Vec<u8>> = Mutex::new(Vec::new());
static OUTPUT: Mutex<Vec<u8>> = Mutex::new(Vec::new());

/// Space for `len` bytes of input to the next call.
#[unsafe(no_mangle)]
pub extern "C" fn input(len: usize) -> *mut u8 {
    let mut input = INPUT.lock().unwrap();
    *input = vec![0; len];
    input.as_mut_ptr()
}

#[unsafe(no_mangle)]
pub extern "C" fn output() -> *const u8 {
    OUTPUT.lock().unwrap().as_ptr()
}

/// Add the input as a font, for the next render.
#[unsafe(no_mangle)]
pub extern "C" fn add_font() {
    FONTS.lock().unwrap().push(std::mem::take(&mut INPUT.lock().unwrap()));
}

/// The input is JSON: a list of `[path, text]`. The output is JSON too: `pages` has
/// an SVG for each, and `marks` says where the text on them came from. The page
/// passes `marks` straight on, so it is a string of JSON itself.
#[unsafe(no_mangle)]
pub extern "C" fn render_svg() -> isize {
    finish(compile().map(|doc| {
        let renderer = RENDERER.lock().unwrap();
        let marks = renderer.as_ref().map(|r| r.marks(&doc)).unwrap_or_default();
        let marks: Vec<_> = marks.into_iter().map(|m| (m.page, m.path, m.range.start, m.range.end, m.area)).collect();
        let marks = serde_json::to_string(&marks).expect("numbers and strings serialise");
        serde_json::json!({ "pages": svg_pages(&doc), "marks": marks }).to_string().into_bytes()
    }))
}

/// As [`render_svg`], but the output is a PDF.
#[unsafe(no_mangle)]
pub extern "C" fn render_pdf() -> isize {
    finish(compile().and_then(|doc| pdf(&doc)))
}

fn compile() -> Result<PagedDocument, String> {
    let input = std::mem::take(&mut *INPUT.lock().unwrap());
    let files: Vec<(String, String)> = serde_json::from_slice(&input).map_err(|e| e.to_string())?;
    let mut renderer = RENDERER.lock().unwrap();
    let renderer = renderer.get_or_insert_with(|| Renderer::new([]));
    let fonts = std::mem::take(&mut *FONTS.lock().unwrap());
    if !fonts.is_empty() {
        renderer.add_fonts(fonts);
    }
    renderer.compile(files.iter().map(|(path, text)| (path.as_str(), text.as_str())))
}

fn finish(result: Result<Vec<u8>, String>) -> isize {
    let (data, sign) = match result {
        Ok(data) => (data, 1),
        Err(message) => (message.into_bytes(), -1),
    };
    let len = data.len() as isize;
    *OUTPUT.lock().unwrap() = data;
    sign * len
}
