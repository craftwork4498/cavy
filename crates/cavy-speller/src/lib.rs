//! The interface `worker.js` uses to check spelling and grammar. It works
//! as `cavy-worker` does: see there.

use std::cell::RefCell;
use std::collections::HashSet;
use std::sync::Mutex;

use cavy_core::spell::Checker;

thread_local! {
    // Harper's rules can't move between threads, even behind a lock.
    static CHECKER: RefCell<Option<Checker>> = const { RefCell::new(None) };
}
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

/// Get ready. The input is the kind of English, such as `british`.
#[unsafe(no_mangle)]
pub extern "C" fn start() {
    let input = std::mem::take(&mut *INPUT.lock().unwrap());
    CHECKER.set(Some(Checker::new(&String::from_utf8_lossy(&input))));
}

/// The input is JSON: a list of texts, and a list of words to accept. The output is JSON
/// too, a list of problems for each text. Returns its length, or -1 if it made no sense.
#[unsafe(no_mangle)]
pub extern "C" fn check() -> isize {
    let input = std::mem::take(&mut *INPUT.lock().unwrap());
    let Ok((texts, words)) = serde_json::from_slice::<(Vec<String>, HashSet<String>)>(&input) else { return -1 };
    let found = CHECKER.with_borrow_mut(|checker| {
        let checker = checker.as_mut()?;
        Some(texts.iter().map(|text| checker.check(text, &words)).collect::<Vec<_>>())
    });
    let Some(found) = found else { return -1 };
    let json = serde_json::to_vec(&found).expect("problems serialise");
    let len = json.len() as isize;
    *OUTPUT.lock().unwrap() = json;
    len
}

/// A library in the checker asks for random numbers, which plain wasm has no source of.
/// It only uses them to spread out its tables, so any will do. This needs
/// `--cfg getrandom_backend="custom"`, which can't be in `.cargo/config.toml`, as
/// `cavy-web` uses the same library and gets them from the browser.
#[unsafe(no_mangle)]
unsafe extern "Rust" fn __getrandom_v03_custom(to: *mut u8, len: usize) -> Result<(), getrandom::Error> {
    // SAFETY: getrandom gives us `len` bytes to fill.
    unsafe { std::ptr::write_bytes(to, 4, len) };
    Ok(())
}
