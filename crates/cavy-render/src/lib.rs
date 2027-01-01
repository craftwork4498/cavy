//! Runs the Typst compiler over in-memory files.
//!
//! There is no access to disk, network, packages or the clock, so the same
//! files always give the same document.

use std::collections::HashMap;

use typst::diag::{FileError, FileResult, SourceDiagnostic};
use typst::foundations::{Bytes, Datetime, Duration};
use typst::layout::{Abs, Frame, FrameItem, Point, Size, Transform};
use typst::syntax::{FileId, RootedPath, Source, VirtualPath, VirtualRoot};
use typst::text::{Font, FontBook, TextItem};
use typst::utils::LazyHash;
use typst::{Library, LibraryExt, World, WorldExt};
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
        let mut renderer = Renderer {
            library: LazyHash::new(Library::default()),
            book: LazyHash::new(FontBook::new()),
            fonts: vec![],
            files: HashMap::new(),
            main: file_id("main.typ").expect("a valid path"),
        };
        renderer.add_fonts(fonts);
        renderer
    }

    /// Fonts can be added at any time, as a document first needs them.
    pub fn add_fonts(&mut self, fonts: impl IntoIterator<Item = Vec<u8>>) {
        self.fonts.extend(fonts.into_iter().flat_map(|data| Font::iter(Bytes::new(data))));
        self.book = LazyHash::new(FontBook::from_fonts(&self.fonts));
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

/// A piece of text on a page, and the part of a file it came from. The area is
/// its left, top, width and height, as fractions of the page.
#[derive(Clone, Debug)]
pub struct Mark {
    pub page: usize,
    /// Empty, like the range, for words that Typst can't trace.
    pub path: String,
    pub range: std::ops::Range<usize>,
    pub area: [f64; 4],
}

impl Renderer {
    /// Where all the text of the document last compiled came from, in order.
    pub fn marks(&self, doc: &PagedDocument) -> Vec<Mark> {
        let mut out = vec![];
        for (page, p) in doc.pages().iter().enumerate() {
            self.walk(&p.frame, Transform::identity(), page, p.frame.size(), &mut out);
        }
        out
    }

    fn walk(&self, frame: &Frame, to_page: Transform, page: usize, size: Size, out: &mut Vec<Mark>) {
        for (at, item) in frame.items() {
            let to_page = to_page.pre_concat(Transform::translate(at.x, at.y));
            match item {
                FrameItem::Group(group) => {
                    self.walk(&group.frame, to_page.pre_concat(group.transform), page, size, out);
                }
                FrameItem::Text(text) => self.text(text, to_page, page, size, out),
                _ => {}
            }
        }
    }

    fn text(&self, text: &TextItem, to_page: Transform, page: usize, size: Size, out: &mut Vec<Mark>) {
        let mut x = Abs::zero();
        for glyphs in text.glyphs.chunk_by(|a, b| a.span.0 == b.span.0) {
            let width: Abs = glyphs.iter().map(|g| g.x_advance.at(text.size)).sum();
            let left = x;
            x += width;
            let span = glyphs[0].span.0;
            let (path, range) = match (span.id(), self.range(span)) {
                (Some(id), Some(range)) => (id.vpath().get_without_slash().into(), range),
                _ if text.text.contains(char::is_alphanumeric) => (String::new(), 0..0),
                // Bullet points and separators.
                _ => continue,
            };
            // About the height of a line, around the baseline.
            let top = Point::new(left, -text.size).transform(to_page);
            let end = Point::new(x, text.size * 0.3).transform(to_page);
            let area = [top.x / size.x, top.y / size.y, (end.x - top.x) / size.x, (end.y - top.y) / size.y];
            out.push(Mark { page, path, range, area });
        }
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
