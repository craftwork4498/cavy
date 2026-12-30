//! Copying jobs, items and whole sections from one CV into another.

use std::collections::BTreeSet;

use crate::docx::dates;
use crate::links;
use crate::markup::one_line;
use crate::model::*;

/// Where copies go, which decides what can be copied there.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Place {
    /// Among the CV's sections.
    Sections,
    /// Inside the section with this index.
    Section(usize),
}

/// Something to copy. Always shown and unfolded, however it was where it came from.
#[derive(Clone, Debug, PartialEq)]
pub enum Piece {
    Section(Section),
    Employer(Employer),
    Entry(Entry),
    Skill(Skill),
}

impl Piece {
    /// What it says, whatever is hidden, folded or linked.
    pub fn plain(&self) -> Piece {
        match self {
            Piece::Section(s) => {
                let mut s = tidy(s);
                match &mut s.body {
                    Body::Employment { employers } => employers.iter_mut().for_each(|e| *e = e.plain()),
                    Body::Entries { entries } => entries.iter_mut().for_each(|e| *e = e.plain()),
                    Body::Skills { .. } | Body::Text { .. } => {}
                }
                Piece::Section(s)
            }
            Piece::Employer(e) => Piece::Employer(e.plain()),
            Piece::Entry(e) => Piece::Entry(e.plain()),
            Piece::Skill(s) => Piece::Skill(s.clone()),
        }
    }

    pub fn link(&self) -> Option<&str> {
        match self {
            Piece::Employer(e) => e.link.as_deref(),
            Piece::Entry(e) => e.link.as_deref(),
            Piece::Section(_) | Piece::Skill(_) => None,
        }
    }

    pub(crate) fn set_link(&mut self, link: Option<String>) {
        match self {
            Piece::Employer(e) => e.link = link,
            Piece::Entry(e) => e.link = link,
            Piece::Section(_) | Piece::Skill(_) => {}
        }
    }

    pub fn title(&self) -> String {
        let (title, fallback) = match self {
            Piece::Section(s) => (one_line(&s.title), "Untitled section"),
            Piece::Employer(e) => match &e.roles[..] {
                [r] => (listed([&r.title, &e.company]), "Untitled job"),
                _ => (one_line(&e.company), "Untitled job"),
            },
            Piece::Entry(e) => (listed([&e.title, &e.organisation]), "Untitled item"),
            Piece::Skill(s) => (one_line(&s.label), "Untitled category"),
        };
        if title.is_empty() { fallback.into() } else { title }
    }

    /// Enough to tell it from another with the same title.
    pub fn summary(&self) -> String {
        let parts = match self {
            Piece::Section(s) => match &s.body {
                Body::Employment { employers } => vec![count(employers.len(), "employer", "employers")],
                Body::Entries { entries } => vec![count(entries.len(), "item", "items")],
                Body::Skills { skills, .. } => vec![listed(skills.iter().map(|s| &s.label))],
                Body::Text { text } => vec![one_line(text)],
            },
            Piece::Employer(e) => {
                let titles = if e.roles.len() > 1 { listed(e.roles.iter().map(|r| &r.title)) } else { String::new() };
                let (from, until) = (e.roles.last().map_or("", |r| &r.from), e.roles.first().map_or("", |r| &r.until));
                vec![titles, dates(from, until), bullets(e.roles.iter().flat_map(|r| r.bullets.iter()))]
            }
            Piece::Entry(e) => vec![dates(&e.from, &e.until), bullets(e.bullets.iter())],
            Piece::Skill(s) => vec![one_line(&s.items)],
        };
        parts.into_iter().filter(|p| !p.is_empty()).collect::<Vec<_>>().join(" · ")
    }
}

fn listed<'a>(parts: impl IntoIterator<Item = &'a String>) -> String {
    parts.into_iter().map(|p| one_line(p)).filter(|p| !p.is_empty()).collect::<Vec<_>>().join(", ")
}

fn count(n: usize, one: &str, many: &str) -> String {
    format!("{n} {}", if n == 1 { one } else { many })
}

fn bullets<'a>(bullets: impl IntoIterator<Item = &'a Bullet>) -> String {
    match bullets.into_iter().filter(|b| !b.text.trim().is_empty()).count() {
        0 => String::new(),
        n => count(n, "bullet", "bullets"),
    }
}

/// What each of the `others` has to copy to a place in `here`. Anything already
/// in `here` is left out, and what several have is offered once, from the first.
pub fn offer(here: &Cv, place: Place, others: &[Cv]) -> Vec<Vec<Piece>> {
    let wanted = match place {
        Place::Sections => None,
        Place::Section(i) => match here.sections.get(i) {
            Some(s) => Some(std::mem::discriminant(&s.body)),
            None => return vec![vec![]; others.len()],
        },
    };
    let pieces = |cv: &Cv| -> Vec<Piece> {
        let mut cv = cv.clone();
        links::unlink_all(&mut cv);
        let sections = cv.sections.iter().filter(|s| !s.is_empty());
        match wanted {
            None => sections.map(|s| Piece::Section(tidy(s))).collect(),
            Some(kind) => {
                sections.filter(|s| std::mem::discriminant(&s.body) == kind).flat_map(|s| items(&s.body)).collect()
            }
        }
    };
    let mut seen: Vec<Piece> = pieces(here).iter().map(Piece::plain).collect();
    let mut new = |piece: &Piece| {
        let plain = piece.plain();
        let new = !seen.contains(&plain);
        if new {
            seen.push(plain);
        }
        new
    };
    others.iter().map(|cv| pieces(cv).into_iter().filter(&mut new).collect()).collect()
}

/// Whether a CV has something that says the same.
pub fn has(cv: &Cv, piece: &Piece) -> bool {
    let wanted = piece.plain();
    cv.sections.iter().any(|s| match piece {
        Piece::Section(_) => Piece::Section(tidy(s)).plain() == wanted,
        _ => items(&s.body).iter().any(|p| p.plain() == wanted),
    })
}

/// What each of the `others` has that could be linked to a place in `here`, and
/// whether `here` already has the same thing. Items already linked with it are left
/// out, and those linked with each other are offered once, from the first.
pub fn offer_links(here: &Cv, place: Place, others: &[Cv]) -> Vec<Vec<(Piece, bool)>> {
    let kind = match place {
        Place::Section(i) => here.sections.get(i).map(|s| std::mem::discriminant(&s.body)),
        Place::Sections => None,
    };
    let mut seen: BTreeSet<String> = links::linked(here).into_keys().collect();
    let offer = |cv: &Cv| {
        let sections = cv.sections.iter().filter(|s| Some(std::mem::discriminant(&s.body)) == kind);
        let pieces = sections.flat_map(|s| items(&s.body)).filter(|p| !matches!(p, Piece::Skill(_)));
        let new = pieces.filter(|p| p.link().is_none_or(|l| seen.insert(l.to_owned())));
        new.map(|p| (links::find(here, &p).is_some(), p)).map(|(found, p)| (p, found)).collect()
    };
    others.iter().map(offer).collect()
}

fn tidy(section: &Section) -> Section {
    let mut section = Section { hidden: false, page_break: false, ..section.clone() };
    section.fold(false);
    section
}

fn items(body: &Body) -> Vec<Piece> {
    match body {
        Body::Employment { employers } => employers
            .iter()
            .filter(|e| !e.is_empty())
            .map(|e| Piece::Employer(Employer { hidden: false, collapsed: false, ..e.clone() }))
            .collect(),
        Body::Entries { entries } => entries
            .iter()
            .filter(|e| !e.is_empty())
            .map(|e| Piece::Entry(Entry { hidden: false, collapsed: false, ..e.clone() }))
            .collect(),
        Body::Skills { skills, .. } => {
            skills.iter().filter(|s| !s.is_empty()).map(|s| Piece::Skill(s.clone())).collect()
        }
        Body::Text { .. } => vec![],
    }
}

/// Add copies at the end of a place, using up any empty boxes there. Returns
/// the index of the first.
pub fn paste(cv: &mut Cv, place: Place, pieces: Vec<Piece>) -> Option<usize> {
    let Place::Section(i) = place else {
        let mut first = None;
        for piece in pieces {
            let Piece::Section(section) = piece else { continue };
            let at = cv.sections.iter().position(|s| s.is_empty() && s.is_like(&section));
            let at = match at {
                Some(at) => {
                    let page_break = cv.sections[at].page_break;
                    cv.sections[at] = Section { page_break, ..section };
                    at
                }
                None => {
                    cv.sections.push(section);
                    cv.sections.len() - 1
                }
            };
            first.get_or_insert(at);
        }
        return first;
    };
    fn add<T>(list: &mut Vec<T>, empty: fn(&T) -> bool, new: Vec<T>) -> Option<usize> {
        if new.is_empty() {
            return None;
        }
        list.retain(|t| !empty(t));
        let first = list.len();
        list.extend(new);
        Some(first)
    }
    macro_rules! only {
        ($kind:ident) => {
            pieces.into_iter().filter_map(|p| if let Piece::$kind(p) = p { Some(p) } else { None }).collect()
        };
    }
    match &mut cv.sections.get_mut(i)?.body {
        Body::Employment { employers } => add(employers, Employer::is_empty, only!(Employer)),
        Body::Entries { entries } => add(entries, Entry::is_empty, only!(Entry)),
        Body::Skills { skills, .. } => add(skills, Skill::is_empty, only!(Skill)),
        Body::Text { .. } => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn titles(offer: &[Vec<Piece>]) -> Vec<Vec<String>> {
        offer.iter().map(|o| o.iter().map(Piece::title).collect()).collect()
    }

    #[test]
    fn offers_what_is_new_once() {
        let example = Cv::example();
        let mut other = example.clone();
        let Body::Employment { employers } = &mut other.sections[0].body else { panic!() };
        employers[0].company = "Changed Ltd".into();
        // How they are shown makes no difference.
        employers[1].hidden = true;
        employers[2].collapsed = true;

        let got = offer(&Cv::blank(), Place::Section(0), &[example.clone(), other.clone()]);
        let all = ["Northwind Example Systems Ltd", "Research Software Engineer, University of Exampleton"];
        assert_eq!(titles(&got)[0][..2], all);
        assert_eq!(titles(&got)[1], ["Changed Ltd"]);
        let also: Vec<bool> = got[0].iter().map(|p| has(&other, p)).collect();
        assert_eq!(also, [false, true, true]);
        let sections = offer(&Cv::blank(), Place::Sections, std::slice::from_ref(&example)).remove(0);
        assert_eq!(sections.iter().filter(|p| !has(&other, p)).count(), 1);
        assert_eq!(got[0][0].summary(), "Senior Software Engineer, Software Engineer · Jan 2022 – Present · 7 bullets");
        assert_eq!(titles(&offer(&example, Place::Section(0), &[other.clone()])), [["Changed Ltd"]]);
        assert_eq!(titles(&offer(&example, Place::Sections, &[other.clone()])), [["Employment"]]);
        // Dated items come from every section that has them.
        assert!(titles(&offer(&Cv::blank(), Place::Section(1), &[example]))[0].len() > 3);
        // Nothing fits in text, or in a section that has gone.
        for i in [3, 99] {
            assert_eq!(offer(&Cv::blank(), Place::Section(i), &[other.clone()]), [vec![]]);
        }
        assert_eq!(offer(&other, Place::Sections, &[Cv::blank()]), [vec![]]);
    }

    #[test]
    fn offers_links() {
        let example = Cv::example();
        let mut other = example.clone();
        let Body::Employment { employers } = &mut other.sections[0].body else { panic!() };
        employers[0].company = "Changed Ltd".into();
        employers[1].roles[0].bullets[0].hidden = true;
        links::set_link(&mut other, (0, 2), Some("x".into()));
        let found = |here: &Cv| -> Vec<bool> {
            offer_links(here, Place::Section(0), std::slice::from_ref(&other)).remove(0).iter().map(|o| o.1).collect()
        };
        assert_eq!(found(&example), [false, true, true]);
        let mut linked = example.clone();
        links::set_link(&mut linked, (0, 2), Some("x".into()));
        assert_eq!(found(&linked), [false, true]);
        // Two that are linked with each other count as one, but not two that only match.
        let both = offer_links(&Cv::blank(), Place::Section(0), &[other.clone(), other.clone()]);
        assert_eq!(both.iter().map(Vec::len).collect::<Vec<_>>(), [3, 2]);
        // Skills, text and whole sections can't be linked.
        for place in [Place::Sections, Place::Section(4), Place::Section(5), Place::Section(99)] {
            assert_eq!(offer_links(&example, place, std::slice::from_ref(&other)), [vec![]], "{place:?}");
        }
        // Copies never are.
        assert!(offer(&Cv::blank(), Place::Section(0), &[other]).concat().iter().all(|p| p.link().is_none()));
    }

    #[test]
    fn copies_use_up_empty_boxes() {
        let example = Cv::example();
        let mut cv = Cv::blank();
        let jobs = offer(&cv, Place::Section(0), std::slice::from_ref(&example)).remove(0);
        assert_eq!(paste(&mut cv, Place::Section(0), jobs[..1].to_vec()), Some(0));
        assert_eq!(paste(&mut cv, Place::Section(0), jobs[1..].to_vec()), Some(1));
        assert_eq!(cv.sections[0].body, example.sections[0].body);
        assert_eq!(paste(&mut cv, Place::Section(0), vec![]), None);
        // The wrong kind, which the dialog never offers.
        assert_eq!(paste(&mut cv, Place::Section(1), jobs), None);
        assert_eq!(cv.sections[1], Cv::blank().sections[1]);

        let mut cv = Cv::blank();
        let sections = offer(&cv, Place::Sections, std::slice::from_ref(&example)).remove(0);
        assert_eq!(sections.len(), example.sections.len());
        assert_eq!(paste(&mut cv, Place::Sections, sections), Some(0));
        let got: Vec<&str> = cv.sections.iter().map(|s| s.title.as_str()).collect();
        assert_eq!(got, ["Employment", "Education", "Skills", "Interests", "Projects", "Publications & Talks"]);
    }
}
