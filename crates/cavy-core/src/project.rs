//! The downloadable zip: a complete Typst project.

use std::io::{Cursor, Write};

use zip::{CompressionMethod, ZipWriter, write::SimpleFileOptions};

use crate::model::Doc;

/// Fonts in `template/fonts`, which the browser fetches separately.
pub const FONTS: [&str; 4] =
    ["NotoSans-Regular.ttf", "NotoSans-Bold.ttf", "NotoSans-Italic.ttf", "NotoSans-BoldItalic.ttf"];

/// The files in [`FONTS`], with their names.
#[cfg(feature = "fonts")]
pub fn fonts() -> Vec<(&'static str, Vec<u8>)> {
    const DATA: [&[u8]; 4] = [
        include_bytes!("../template/fonts/NotoSans-Regular.ttf"),
        include_bytes!("../template/fonts/NotoSans-Bold.ttf"),
        include_bytes!("../template/fonts/NotoSans-Italic.ttf"),
        include_bytes!("../template/fonts/NotoSans-BoldItalic.ttf"),
    ];
    FONTS.into_iter().zip(DATA.map(<[u8]>::to_vec)).collect()
}

const README: &str = include_str!("../template/README.md");
const MISE: &str = include_str!("../template/mise.toml");
const LICENSE: &str = include_str!("../template/LICENSE");
const FONT_LICENSE: &str = include_str!("../template/fonts/OFL.txt");

/// Build the zip. `fonts` holds a name from [`FONTS`] and the file's bytes.
pub fn zip(doc: &impl Doc, today: &str, fonts: &[(&str, Vec<u8>)]) -> Vec<u8> {
    let root = doc.export_name();
    let mut zip = ZipWriter::new(Cursor::new(Vec::new()));
    let mut add = |path: &str, data: &[u8]| {
        let options = SimpleFileOptions::default().compression_method(CompressionMethod::Stored);
        zip.start_file(format!("{root}/{path}"), options).expect("paths are short and unique");
        zip.write_all(data).expect("writing to memory");
    };
    for file in doc.typst_files(today) {
        add(&file.path, file.text.as_bytes());
    }
    add("data.cavy.json", doc.to_json_pretty().as_bytes());
    add("README.md", README.as_bytes());
    add("mise.toml", MISE.as_bytes());
    add("LICENSE", LICENSE.as_bytes());
    for (name, data) in fonts {
        add(&format!("fonts/{name}"), data);
    }
    add("fonts/OFL.txt", FONT_LICENSE.as_bytes());
    zip.finish().expect("writing to memory").into_inner()
}
