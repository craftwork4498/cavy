//! Password protection for share links, using the browser's own Web Crypto.
//!
//! PBKDF2 turns the password into a key, and AES-GCM encrypts the CV with it.
//! AES-GCM also detects any change, so a wrong password can't yield a wrong CV.
//! Changing anything here needs a new link version, or old links stop opening.

use cavy_core::Cv;
use cavy_core::share::{Locked, NONCE, SALT, ShareError, pack, unpack};
use leptos::prelude::window;
use wasm_bindgen::{JsCast, JsValue};
use wasm_bindgen_futures::JsFuture;
use web_sys::{AesDerivedKeyParams, AesGcmParams, CryptoKey, Pbkdf2Params, SubtleCrypto};

/// Someone with a link can guess offline, as fast as their computer allows, so
/// each guess is made slow. This is OWASP's figure for PBKDF2 with SHA-256.
const ROUNDS: u32 = 600_000;

pub enum UnlockError {
    Unavailable,
    WrongPassword,
    Share(ShareError),
}

impl std::fmt::Display for UnlockError {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        match self {
            UnlockError::Unavailable => write!(f, "This browser can't open protected links here. Try another browser."),
            UnlockError::WrongPassword => {
                write!(f, "That password doesn't open this CV. Check it for typing mistakes: capital letters matter.")
            }
            UnlockError::Share(e) => e.fmt(f),
        }
    }
}

pub async fn lock(cv: &Cv, password: &str) -> Result<Locked, JsValue> {
    // New for every link, so that the same password never gives the same key.
    let (salt, nonce) = (random::<SALT>()?, random::<NONCE>()?);
    let key = key(password, &salt, "encrypt").await?;
    let sealed = subtle()?.encrypt_with_object_and_u8_array(&aes(&nonce), &key, &pack(cv))?;
    Ok(Locked { salt, nonce, data: bytes(JsFuture::from(sealed).await?) })
}

pub async fn unlock(locked: &Locked, password: &str) -> Result<Cv, UnlockError> {
    let subtle = subtle().map_err(|_| UnlockError::Unavailable)?;
    let open = async {
        let key = key(password, &locked.salt, "decrypt").await?;
        let opened = subtle.decrypt_with_object_and_u8_array(&aes(&locked.nonce), &key, &locked.data)?;
        Ok::<_, JsValue>(bytes(JsFuture::from(opened).await?))
    };
    let packed = open.await.map_err(|_| UnlockError::WrongPassword)?;
    unpack(&packed).map_err(UnlockError::Share)
}

/// A password that can't be guessed and is easy to read out, such as
/// `k7mf-q2xw-9htd`. That is 60 bits, before the slow key derivation.
pub fn suggest_password() -> String {
    // 32 characters, so that each is equally likely. No 0, o, 1 or l.
    const CHARACTERS: &[u8; 32] = b"abcdefghijkmnpqrstuvwxyz23456789";
    let Ok(random) = random::<12>() else { return String::new() };
    let characters: Vec<char> = random.iter().map(|b| CHARACTERS[usize::from(b % 32)].into()).collect();
    characters.chunks(4).map(String::from_iter).collect::<Vec<_>>().join("-")
}

async fn key(password: &str, salt: &[u8], usage: &str) -> Result<CryptoKey, JsValue> {
    // Accented letters have two forms, which vary by keyboard, and copying often
    // picks up a space at the end.
    let password = String::from(js_sys::JsString::from(password.trim()).normalize("NFC"));
    let array = |bytes: &[u8]| js_sys::Uint8Array::from(bytes);
    let usages = |usage: &str| js_sys::Array::of1(&usage.into());
    let subtle = subtle()?;
    let imported =
        subtle.import_key_with_str("raw", &array(password.as_bytes()), "PBKDF2", false, &usages("deriveKey"))?;
    let password: CryptoKey = JsFuture::from(imported).await?.dyn_into()?;
    let derived = subtle.derive_key_with_object_and_object(
        &Pbkdf2Params::new("PBKDF2", &"SHA-256".into(), ROUNDS, &array(salt)),
        &password,
        &AesDerivedKeyParams::new("AES-GCM", 256),
        false,
        &usages(usage),
    )?;
    JsFuture::from(derived).await?.dyn_into()
}

/// Missing on pages that aren't served over HTTPS.
fn subtle() -> Result<SubtleCrypto, JsValue> {
    let subtle = window().crypto()?.subtle();
    if subtle.is_undefined() { Err("Web Crypto is not available".into()) } else { Ok(subtle) }
}

fn aes(nonce: &[u8]) -> AesGcmParams {
    AesGcmParams::new("AES-GCM", &js_sys::Uint8Array::from(nonce))
}

fn random<const N: usize>() -> Result<[u8; N], JsValue> {
    let mut bytes = [0; N];
    window().crypto()?.get_random_values_with_u8_array(&mut bytes)?;
    Ok(bytes)
}

fn bytes(buffer: JsValue) -> Vec<u8> {
    js_sys::Uint8Array::new(&buffer).to_vec()
}
