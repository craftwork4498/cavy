//! Runs the Typst compiler over in-memory files.
//!
//! There is no access to disk, network, packages or the clock, so the same
//! files always give the same document.

use std::collections::HashMap;

use typst::diag::{FileError, FileResult, SourceDiagnostic};
use typst::foundations::{Bytes, Datetime, Duration};
use typst::syntax::{FileId, RootedPath, Source, VirtualPath, VirtualRoot};
use typst::text::{Font, FontBook};
use typst::utils::LazyHash;
use typst::{Library, LibraryExt, World};
pub use typst_layout::PagedDocument;

pub struct Renderer {
    library: LazyHash<Library>,
    book: LazyHash<FontBook>,
    fonts: Vec<Font>,
    files: HashMap<FileId, Source>,
    main: FileId,
}

impl Renderer {
    pub fn new(fonts: impl IntoIterator<Item = Vec<u8>>) -> Renderer {
        let fonts: Vec<Font> = fonts.into_iter().flat_map(|data| Font::iter(Bytes::new(data))).collect();
        Renderer {
            library: LazyHash::new(Library::default()),
            book: LazyHash::new(FontBook::from_fonts(&fonts)),
            fonts,
            files: HashMap::new(),
            main: file_id("main.typ").expect("a valid path"),
        }
    }

    /// Replace the project with these files and lay it out. Unchanged files
    /// and parts of files are reused from earlier calls, which makes a
    /// keystroke cheap.
    pub fn compile<'a>(
        &mut self,
        files: impl IntoIterator<Item = (&'a str, &'a str)>,
    ) -> Result<PagedDocument, String> {
        let mut old = std::mem::take(&mut self.files);
        for (path, text) in files {
            let id = file_id(path).ok_or_else(|| format!("bad path {path}"))?;
            let source = match old.remove(&id) {
                Some(mut source) => {
                    source.replace(text);
                    source
                }
                None => Source::new(id, text.into()),
            };
            self.files.insert(id, source);
        }
        let result = typst::compile::<PagedDocument>(self).output;
        // Forget cached results not used in the last few compiles.
        typst::comemo::evict(10);
        result.map_err(|e| messages(&e))
    }
}

pub fn svg_pages(doc: &PagedDocument) -> Vec<String> {
    doc.pages().iter().map(|page| typst_svg::svg(page, &Default::default())).collect()
}

pub fn pdf(doc: &PagedDocument) -> Result<Vec<u8>, String> {
    typst_pdf::pdf(doc, &Default::default()).map_err(|e| messages(&e))
}

fn messages(errors: &[SourceDiagnostic]) -> String {
    errors.iter().map(|e| e.message.as_str()).collect::<Vec<_>>().join("; ")
}

fn file_id(path: &str) -> Option<FileId> {
    Some(RootedPath::new(VirtualRoot::Project, VirtualPath::new(path).ok()?).intern())
}

impl World for Renderer {
    fn library(&self) -> &LazyHash<Library> {
        &self.library
    }

    fn book(&self) -> &LazyHash<FontBook> {
        &self.book
    }

    fn main(&self) -> FileId {
        self.main
    }

    fn source(&self, id: FileId) -> FileResult<Source> {
        self.files.get(&id).cloned().ok_or(FileError::AccessDenied)
    }

    fn file(&self, _: FileId) -> FileResult<Bytes> {
        Err(FileError::AccessDenied)
    }

    fn font(&self, index: usize) -> Option<Font> {
        self.fonts.get(index).cloned()
    }

    fn today(&self, _: Option<Duration>) -> Option<Datetime> {
        None
    }
}
