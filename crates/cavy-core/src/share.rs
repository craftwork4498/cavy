//! Share links: `<site>/share/#1.<payload>`, or `#2.` with a password.
//!
//! The payload is the CV's JSON, DEFLATE compressed and base64url encoded. It
//! follows `#` so that browsers never send it to the server.
//!
//! With a password, the compressed JSON is encrypted before it is encoded. The
//! browser does that, so this module only knows how the parts are laid out.

use base64::Engine;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use miniz_oxide::{deflate::compress_to_vec, inflate::decompress_to_vec_with_limit};

use crate::model::{Cv, LoadError};

const PREFIX: &str = "1.";
const LOCKED_PREFIX: &str = "2.";
const LENGTH: usize = 4;
pub const SALT: usize = 16;
pub const NONCE: usize = 12;

/// Far more than any CV, but small enough that a hostile link can't fill memory.
const MAX_JSON: usize = 1024 * 1024;

/// The fragment for a CV, without the `#`.
pub fn encode(cv: &Cv) -> String {
    PREFIX.to_owned() + &URL_SAFE_NO_PAD.encode(pack(cv))
}

/// A CV as compressed bytes, ready to encode or encrypt.
pub fn pack(cv: &Cv) -> Vec<u8> {
    compress_to_vec(cv.to_json().as_bytes(), 10)
}

/// The reverse of [`pack`], for bytes from anywhere.
pub fn unpack(bytes: &[u8]) -> Result<Cv, ShareError> {
    let json = decompress_to_vec_with_limit(bytes, MAX_JSON).map_err(|_| ShareError::Broken)?;
    let json = String::from_utf8(json).map_err(|_| ShareError::Broken)?;
    let mut cv = Cv::from_json(&json).map_err(ShareError::Load)?;
    // Only this browser's own CVs can be linked.
    crate::links::unlink_all(&mut cv);
    Ok(cv)
}

/// An encrypted CV, and what is needed besides the password to read it.
#[derive(Clone, Debug, PartialEq)]
pub struct Locked {
    pub salt: [u8; SALT],
    pub nonce: [u8; NONCE],
    pub data: Vec<u8>,
}

impl Locked {
    /// The fragment, without the `#`. It starts with the length of the data, so
    /// that a link cut short isn't mistaken for a wrong password.
    pub fn encode(&self) -> String {
        let length = u32::try_from(self.data.len()).expect("a CV is far below 4 GB").to_be_bytes();
        LOCKED_PREFIX.to_owned() + &URL_SAFE_NO_PAD.encode([&length[..], &self.salt, &self.nonce, &self.data].concat())
    }

    fn from_bytes(bytes: &[u8]) -> Option<Locked> {
        let (length, rest) = bytes.split_first_chunk::<LENGTH>()?;
        let (salt, rest) = rest.split_first_chunk()?;
        let (nonce, data) = rest.split_first_chunk()?;
        let complete = u32::from_be_bytes(*length) as usize == data.len();
        complete.then(|| Locked { salt: *salt, nonce: *nonce, data: data.to_vec() })
    }
}

/// What a link holds.
#[derive(Clone, Debug, PartialEq)]
pub enum Shared {
    Open(Cv),
    Locked(Locked),
}

#[derive(Debug, PartialEq)]
pub enum ShareError {
    /// Cut short or altered on the way.
    Broken,
    Load(LoadError),
}

impl std::fmt::Display for ShareError {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        match self {
            ShareError::Broken => {
                write!(
                    f,
                    "This link is incomplete. Some apps cut long links short, so ask for the CV as a file instead."
                )
            }
            ShareError::Load(e) => e.fmt(f),
        }
    }
}

/// Whether a fragment, without its `#`, is meant to be a shared CV.
pub fn is_share(fragment: &str) -> bool {
    let digits = fragment.bytes().take_while(u8::is_ascii_digit).count();
    digits > 0 && fragment[digits..].starts_with('.')
}

pub fn decode(fragment: &str) -> Result<Shared, ShareError> {
    let bytes = |payload: &str| URL_SAFE_NO_PAD.decode(payload.trim_end_matches('=')).map_err(|_| ShareError::Broken);
    if let Some(payload) = fragment.strip_prefix(PREFIX) {
        unpack(&bytes(payload)?).map(Shared::Open)
    } else if let Some(payload) = fragment.strip_prefix(LOCKED_PREFIX) {
        Locked::from_bytes(&bytes(payload)?).map(Shared::Locked).ok_or(ShareError::Broken)
    } else if is_share(fragment) {
        Err(ShareError::Load(LoadError::TooNew))
    } else {
        Err(ShareError::Broken)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn round_trips() {
        let cv = Cv::example();
        let link = encode(&cv);
        assert!(link.bytes().all(|b| b.is_ascii_alphanumeric() || b"-_.".contains(&b)));
        assert_eq!(decode(&link), Ok(Shared::Open(cv)));
    }

    #[test]
    fn rejects_damage() {
        let link = encode(&Cv::example());
        for cut in [2, 10, link.len() / 2, link.len() - 4] {
            assert!(decode(&link[..cut]).is_err(), "cut at {cut}");
        }
        assert_eq!(decode("3.abc"), Err(ShareError::Load(LoadError::TooNew)));
        assert_eq!(decode("hello"), Err(ShareError::Broken));
        assert_eq!(decode("1.é"), Err(ShareError::Broken));
        // Every byte replaced in turn must fail or load, never panic.
        for i in 2..link.len() {
            let mut b = link.clone().into_bytes();
            b[i] = if b[i] == b'A' { b'B' } else { b'A' };
            let _ = decode(std::str::from_utf8(&b).unwrap());
        }
    }

    #[test]
    fn locked_links_round_trip_and_notice_cuts() {
        let locked = Locked { salt: [1; SALT], nonce: [2; NONCE], data: pack(&Cv::example()) };
        let link = locked.encode();
        assert!(link.starts_with("2."));
        assert_eq!(decode(&link), Ok(Shared::Locked(locked)));
        for cut in 2..link.len() {
            assert_eq!(decode(&link[..cut]), Err(ShareError::Broken), "cut at {cut}");
        }
    }

    #[test]
    fn stops_decompression_bombs() {
        let bomb = compress_to_vec(&vec![b' '; 50 * MAX_JSON], 9);
        let link = format!("{PREFIX}{}", URL_SAFE_NO_PAD.encode(bomb));
        assert_eq!(decode(&link), Err(ShareError::Broken));
    }
}
