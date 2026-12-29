//! Where each field of the form ended up on the page, so that a click on the
//! preview can find its field, and a field its place.
//!
//! Typst knows which part of which file each piece of text came from, and the
//! generator which field wrote that part.

use crate::typst::File;

/// A piece of text on a page, and the part of a file it came from.
#[derive(Clone, Debug, PartialEq)]
pub struct Mark {
    pub page: usize,
    /// Empty if Typst lost track, as it does for dates.
    pub path: String,
    pub start: usize,
    pub end: usize,
    pub area: Area,
}

/// Left, top, width and height, as fractions of the page.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Area {
    pub x: f64,
    pub y: f64,
    pub w: f64,
    pub h: f64,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Place {
    pub page: usize,
    pub area: Area,
    /// The field's id in the form.
    pub field: String,
    /// Which line of the field, if it has paragraphs.
    pub line: Option<usize>,
}

impl Place {
    fn is_beside(&self, next: &Place) -> bool {
        self.page == next.page
            && self.field == next.field
            && self.line == next.line
            && (self.area.y - next.area.y).abs() < 1e-3
            && next.area.x >= self.area.x
    }
}

/// Match text on the page, in reading order, to the fields that it came from.
pub fn places(files: &[File], marks: Vec<Mark>) -> Vec<Place> {
    let mut last = String::new();
    let mut out = vec![];
    for mark in marks {
        let id = if let Some(file) = files.iter().find(|f| f.path == mark.path) {
            let field = file.fields.iter().find(|f| f.range.start <= mark.start && mark.end <= f.range.end);
            if let Some(field) = field {
                last.clone_from(&field.id);
                field.id.clone()
            } else if file.text.get(mark.start..mark.end) == Some("name") {
                // A string, so traced only as far as the design that shows it.
                "name".into()
            } else {
                continue;
            }
        } else if let Some(id) = dates_beside(files, &last) {
            id
        } else {
            continue;
        };
        let (field, line) = match id.split_once(':') {
            Some((field, line)) => (field.to_owned(), line.parse().ok()),
            None => (id, None),
        };
        let place = Place { page: mark.page, area: mark.area, field, line };
        // Join the pieces of a line.
        match out.last_mut().filter(|p: &&mut Place| p.is_beside(&place)) {
            Some(before) => before.area.w = place.area.x + place.area.w - before.area.x,
            None => out.push(place),
        }
    }
    out
}

/// The dates beside a title, company or organisation. An employer's are those of
/// its first role.
fn dates_beside(files: &[File], title: &str) -> Option<String> {
    let (item, _) = title.rsplit_once('-').filter(|(_, part)| ["title", "org", "company", "note"].contains(part))?;
    let of = |id: &str| id.strip_prefix(item).is_some_and(|rest| rest.starts_with('-') && rest.ends_with("-from"));
    files.iter().flat_map(|f| &f.fields).find(|f| of(&f.id)).map(|f| f.id.clone())
}

/// The place nearest to a point on a page, if any is close.
pub fn nearest(places: &[Place], page: usize, x: f64, y: f64) -> Option<&Place> {
    // Pages are taller than wide, and lines wider than tall, so stay on the line.
    let distance = |a: &Area| {
        let (dx, dy) = ((a.x - x).max(x - a.x - a.w).max(0.0), (a.y - y).max(y - a.y - a.h).max(0.0));
        dx * 0.2 + dy
    };
    let on_page = places.iter().filter(|p| p.page == page);
    let (place, distance) = on_page.map(|p| (p, distance(&p.area))).min_by(|(_, a), (_, b)| a.total_cmp(b))?;
    (distance < 0.03).then_some(place)
}
