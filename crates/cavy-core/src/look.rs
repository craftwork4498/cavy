//! How a document looks: its layout, font, sizes and colour.
//!
//! Only what differs from the defaults is saved, so files from before there was a
//! choice look the same as ever. Anything this version doesn't know is ignored rather
//! than refused, as a CV in the wrong font is better than one that won't open.

use std::fmt::Write;

use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum Layout {
    /// The name on the left, contact details on the right, and a line beside headings.
    #[default]
    Classic,
    /// The name and contact details in the middle, and a line under headings.
    Centred,
    /// The name on a band of colour across the top.
    Banner,
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum Font {
    /// Without serifs, and with the same widths as Calibri.
    #[default]
    Carlito,
    /// With serifs.
    Libertinus,
}

pub type Colour = [u8; 3];

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(from = "Value", into = "Value")]
pub struct Look {
    pub layout: Layout,
    pub font: Font,
    /// Of the main text, in points.
    pub size: f64,
    /// On every side, in millimetres.
    pub margin: u8,
    /// For the name and headings. Black without one.
    pub accent: Option<Colour>,
}

impl Default for Look {
    fn default() -> Look {
        Look { layout: Layout::default(), font: Font::default(), size: 10.5, margin: 18, accent: None }
    }
}

impl Layout {
    pub const ALL: [Layout; 3] = [Layout::Classic, Layout::Centred, Layout::Banner];

    /// Its name in saved files and in `cv.typ`.
    pub fn id(self) -> &'static str {
        match self {
            Layout::Classic => "classic",
            Layout::Centred => "centred",
            Layout::Banner => "banner",
        }
    }
}

impl Font {
    pub const ALL: [Font; 2] = [Font::Carlito, Font::Libertinus];

    pub fn id(self) -> &'static str {
        match self {
            Font::Carlito => "carlito",
            Font::Libertinus => "libertinus-serif",
        }
    }

    /// The name inside the font, which Typst uses.
    pub fn family(self) -> &'static str {
        match self {
            Font::Carlito => "Carlito",
            Font::Libertinus => "Libertinus Serif",
        }
    }

    /// The nearest font that comes with Word.
    pub(crate) fn in_word(self) -> &'static str {
        match self {
            Font::Carlito => "Calibri",
            Font::Libertinus => "Cambria",
        }
    }

    /// Its files in `template/fonts`.
    pub fn files(self) -> [&'static str; 4] {
        match self {
            Font::Carlito => {
                ["Carlito-Regular.ttf", "Carlito-Bold.ttf", "Carlito-Italic.ttf", "Carlito-BoldItalic.ttf"]
            }
            Font::Libertinus => [
                "LibertinusSerif-Regular.otf",
                "LibertinusSerif-Bold.otf",
                "LibertinusSerif-Italic.otf",
                "LibertinusSerif-BoldItalic.otf",
            ],
        }
    }
}

impl Look {
    pub const SIZES: std::ops::RangeInclusive<f64> = 8.0..=12.0;
    pub const MARGINS: std::ops::RangeInclusive<u8> = 10..=30;

    pub fn is_default(&self) -> bool {
        *self == Look::default()
    }

    /// The fonts a document needs. The usual one is always there, for letters that
    /// another doesn't have.
    pub fn fonts(&self) -> Vec<Font> {
        let mut fonts = vec![Font::default()];
        fonts.extend(Some(self.font).filter(|f| *f != Font::default()));
        fonts
    }

    /// The colour as printed: darkened, if need be, until it can be read on white.
    pub fn ink(&self) -> Option<Colour> {
        self.accent.map(readable)
    }

    /// Arguments for `conf` in either design, for whatever isn't the default.
    pub(crate) fn arguments(&self, out: &mut String) {
        let usual = Look::default();
        if self.layout != usual.layout {
            let _ = writeln!(out, "  layout: \"{}\",", self.layout.id());
        }
        if self.font != usual.font {
            let _ = writeln!(out, "  font: \"{}\",", self.font.family());
        }
        if self.size != usual.size {
            let _ = writeln!(out, "  size: {}pt,", self.size);
        }
        if self.margin != usual.margin {
            let _ = writeln!(out, "  margin: {}mm,", self.margin);
        }
        if let Some(ink) = self.ink() {
            let _ = writeln!(out, "  accent: rgb(\"{}\"),", hex(ink));
        }
    }
}

impl From<Value> for Look {
    fn from(json: Value) -> Look {
        let text = |key: &str| json.get(key).and_then(Value::as_str).unwrap_or_default();
        let number = |key: &str| json.get(key).and_then(Value::as_f64);
        let usual = Look::default();
        let (small, large) = (*Look::MARGINS.start(), *Look::MARGINS.end());
        Look {
            layout: Layout::ALL.into_iter().find(|l| l.id() == text("layout")).unwrap_or_default(),
            font: Font::ALL.into_iter().find(|f| f.id() == text("font")).unwrap_or_default(),
            // To the half point.
            size: number("size")
                .map_or(usual.size, |n| (n.clamp(*Look::SIZES.start(), *Look::SIZES.end()) * 2.0).round() / 2.0),
            margin: number("margin").map_or(usual.margin, |n| n.round().clamp(small.into(), large.into()) as u8),
            accent: parse_colour(text("accent")),
        }
    }
}

impl From<Look> for Value {
    fn from(look: Look) -> Value {
        let usual = Look::default();
        let mut json = Map::new();
        let mut add = |key: &str, differs: bool, value: Value| {
            if differs {
                json.insert(key.into(), value);
            }
        };
        add("layout", look.layout != usual.layout, look.layout.id().into());
        add("font", look.font != usual.font, look.font.id().into());
        add("size", look.size != usual.size, look.size.into());
        add("margin", look.margin != usual.margin, look.margin.into());
        add("accent", look.accent.is_some(), look.accent.map(hex).into());
        Value::Object(json)
    }
}

/// Read `#1f4e79`.
pub fn parse_colour(s: &str) -> Option<Colour> {
    let digits = s.strip_prefix('#').filter(|d| d.len() == 6 && d.bytes().all(|b| b.is_ascii_hexdigit()))?;
    let n = u32::from_str_radix(digits, 16).ok()?;
    let [_, r, g, b] = n.to_be_bytes();
    Some([r, g, b])
}

pub fn hex([r, g, b]: Colour) -> String {
    format!("#{r:02x}{g:02x}{b:02x}")
}

/// Contrast with white, from 1 to 21, as WCAG defines it.
fn contrast(colour: Colour) -> f64 {
    let [r, g, b] = colour.map(|c| {
        let c = f64::from(c) / 255.0;
        if c <= 0.04045 { c / 12.92 } else { ((c + 0.055) / 1.055).powf(2.4) }
    });
    1.05 / (0.2126 * r + 0.7152 * g + 0.0722 * b + 0.05)
}

fn readable(mut colour: Colour) -> Colour {
    while contrast(colour) < 4.5 {
        colour = colour.map(|c| (f64::from(c) * 0.95) as u8);
    }
    colour
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Cv, Letter};

    fn read(json: &str) -> Look {
        serde_json::from_str(json).unwrap()
    }

    #[test]
    fn saves_only_what_was_chosen() {
        assert!(!Cv::example().to_json().contains("look"));
        assert!(!serde_json::to_string(&Letter::starter()).unwrap().contains("look"));
        let json = r##"{"accent":"#1f4e79","font":"libertinus-serif","layout":"banner","margin":13,"size":9.5}"##;
        let look = read(json);
        assert_eq!(serde_json::to_string(&look).unwrap(), json);
        let cv = Cv { look, ..Cv::example() };
        assert_eq!(Cv::from_json(&cv.to_json()), Ok(cv.clone()));
        assert_eq!(cv.for_sharing(false).look, cv.look);
    }

    #[test]
    fn opens_whatever_a_file_says() {
        for odd in ["null", "3", "[]", r#"{"layout":"new","font":7,"size":"big","margin":null,"accent":"red","x":1}"#] {
            assert!(read(odd).is_default(), "{odd}");
        }
        let extreme = read(r##"{"size":1e300,"margin":-5,"accent":"#+12345"}"##);
        assert_eq!((extreme.size, extreme.margin, extreme.accent), (12.0, 10, None));
        assert_eq!(read(r#"{"size":9.3}"#).size, 9.5);
    }

    #[test]
    fn colours_can_be_read_on_white() {
        assert_eq!(readable([0x1f, 0x4e, 0x79]), [0x1f, 0x4e, 0x79]);
        for pale in [[255, 255, 255], [255, 255, 0], [200, 220, 255]] {
            assert!(contrast(readable(pale)) >= 4.5);
        }
    }
}
