//! The downloadable zip: a complete Typst project.

use std::io::{Cursor, Write};

use zip::{CompressionMethod, ZipWriter, write::SimpleFileOptions};

use crate::look::Font;
use crate::model::Doc;

/// The files of these fonts, with their names. The browser fetches them separately.
#[cfg(feature = "fonts")]
pub fn fonts(fonts: &[Font]) -> Vec<(&'static str, Vec<u8>)> {
    macro_rules! files {
        ($($name:literal),*) => { [$(($name, include_bytes!(concat!("../template/fonts/", $name)) as &[u8])),*] };
    }
    let all = files![
        "Carlito-Regular.ttf",
        "Carlito-Bold.ttf",
        "Carlito-Italic.ttf",
        "Carlito-BoldItalic.ttf",
        "LibertinusSerif-Regular.otf",
        "LibertinusSerif-Bold.otf",
        "LibertinusSerif-Italic.otf",
        "LibertinusSerif-BoldItalic.otf"
    ];
    let wanted = |name: &str| fonts.iter().any(|f| f.files().contains(&name));
    all.into_iter().filter(|(name, _)| wanted(name)).map(|(name, data)| (name, data.to_vec())).collect()
}

const README: &str = include_str!("../template/README.md");
const MISE: &str = include_str!("../template/mise.toml");
const LICENSE: &str = include_str!("../template/LICENSE");

fn font_license(font: Font) -> (&'static str, &'static str) {
    match font {
        Font::Carlito => ("OFL-Carlito.txt", include_str!("../template/fonts/OFL-Carlito.txt")),
        Font::Libertinus => ("OFL-Libertinus.txt", include_str!("../template/fonts/OFL-Libertinus.txt")),
    }
}

/// Build the zip. `fonts` holds the name and bytes of each file of [`crate::Look::fonts`].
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
    for font in doc.look().fonts() {
        let (name, text) = font_license(font);
        add(&format!("fonts/{name}"), text.as_bytes());
    }
    zip.finish().expect("writing to memory").into_inner()
}
