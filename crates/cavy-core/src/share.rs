//! Share links: `<site>/share/#1.<payload>`.
//!
//! The payload is the CV's JSON, DEFLATE compressed and base64url encoded. It
//! follows `#` so that browsers never send it to the server.

use base64::Engine;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use miniz_oxide::{deflate::compress_to_vec, inflate::decompress_to_vec_with_limit};

use crate::model::{Cv, LoadError};

const PREFIX: &str = "1.";

/// Far more than any CV, but small enough that a hostile link can't fill memory.
const MAX_JSON: usize = 1024 * 1024;

/// The fragment for a CV, without the `#`.
pub fn encode(cv: &Cv) -> String {
    PREFIX.to_owned() + &URL_SAFE_NO_PAD.encode(compress_to_vec(cv.to_json().as_bytes(), 10))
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

pub fn decode(fragment: &str) -> Result<Cv, ShareError> {
    let Some(payload) = fragment.strip_prefix(PREFIX) else {
        return Err(if is_share(fragment) { ShareError::Load(LoadError::TooNew) } else { ShareError::Broken });
    };
    let bytes = URL_SAFE_NO_PAD.decode(payload.trim_end_matches('=')).map_err(|_| ShareError::Broken)?;
    let json = decompress_to_vec_with_limit(&bytes, MAX_JSON).map_err(|_| ShareError::Broken)?;
    let json = String::from_utf8(json).map_err(|_| ShareError::Broken)?;
    Cv::from_json(&json).map_err(ShareError::Load)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn round_trips() {
        let cv = Cv::example();
        let link = encode(&cv);
        assert!(link.bytes().all(|b| b.is_ascii_alphanumeric() || b"-_.".contains(&b)));
        assert_eq!(decode(&link), Ok(cv));
    }

    #[test]
    fn rejects_damage() {
        let link = encode(&Cv::example());
        for cut in [2, 10, link.len() / 2, link.len() - 4] {
            assert!(decode(&link[..cut]).is_err(), "cut at {cut}");
        }
        assert_eq!(decode("2.abc"), Err(ShareError::Load(LoadError::TooNew)));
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
    fn stops_decompression_bombs() {
        let bomb = compress_to_vec(&vec![b' '; 50 * MAX_JSON], 9);
        let link = format!("{PREFIX}{}", URL_SAFE_NO_PAD.encode(bomb));
        assert_eq!(decode(&link), Err(ShareError::Broken));
    }
}
