//! Jobs and dated items that are kept the same in several CVs.
//!
//! Linked items have the same `link` id, and each CV has a full copy. So a CV
//! never depends on another to be read, exported or shared. An edit is carried to
//! the other copies as it is made, while where an item is and which parts are
//! hidden stay with each CV.

use std::collections::BTreeMap;

use crate::copy::{Piece, Place, paste};
use crate::model::*;

/// Where an item is: its section, and its index there.
pub type Spot = (usize, usize);

/// Hidden parts that an edit elsewhere removed. If undoing the edit brings them
/// back, they are hidden again.
#[derive(Default)]
pub struct Forgotten {
    roles: Vec<Role>,
    bullets: Vec<Bullet>,
}

enum Item<'a> {
    Employer(&'a mut Employer),
    Entry(&'a mut Entry),
}

impl Item<'_> {
    fn link(&mut self) -> &mut Option<String> {
        match self {
            Item::Employer(e) => &mut e.link,
            Item::Entry(e) => &mut e.link,
        }
    }

    fn piece(&self) -> Piece {
        match self {
            Item::Employer(e) => Piece::Employer((*e).clone()),
            Item::Entry(e) => Piece::Entry((*e).clone()),
        }
    }
}

fn items(cv: &mut Cv) -> impl Iterator<Item = (Spot, Item<'_>)> {
    cv.sections.iter_mut().enumerate().flat_map(|(i, s)| {
        let items: Vec<Item> = match &mut s.body {
            Body::Employment { employers } => employers.iter_mut().map(Item::Employer).collect(),
            Body::Entries { entries } => entries.iter_mut().map(Item::Entry).collect(),
            Body::Skills { .. } | Body::Text { .. } => vec![],
        };
        items.into_iter().enumerate().map(move |(j, item)| ((i, j), item))
    })
}

fn pieces(cv: &Cv) -> impl Iterator<Item = (Spot, Piece)> {
    cv.sections.iter().enumerate().flat_map(|(i, s)| {
        let pieces: Vec<Piece> = match &s.body {
            Body::Employment { employers } => employers.iter().cloned().map(Piece::Employer).collect(),
            Body::Entries { entries } => entries.iter().cloned().map(Piece::Entry).collect(),
            Body::Skills { .. } | Body::Text { .. } => vec![],
        };
        pieces.into_iter().enumerate().map(move |(j, p)| ((i, j), p))
    })
}

/// The content of each linked item by its link, without what each CV decides.
pub fn linked(cv: &Cv) -> BTreeMap<String, Piece> {
    pieces(cv).filter_map(|(_, p)| Some((p.link()?.to_owned(), p.plain()))).collect()
}

/// Where a CV has something with the same content, linked or not.
pub fn find(cv: &Cv, piece: &Piece) -> Option<(Spot, Option<String>)> {
    let wanted = piece.plain();
    let (spot, found) = pieces(cv).find(|(_, p)| p.plain() == wanted)?;
    Some((spot, found.link().map(str::to_owned)))
}

pub fn set_link(cv: &mut Cv, spot: Spot, link: Option<String>) {
    if let Some((_, mut item)) = items(cv).find(|(s, _)| *s == spot) {
        *item.link() = link;
    }
}

pub fn unlink_all(cv: &mut Cv) {
    items(cv).for_each(|(_, mut item)| *item.link() = None);
}

/// Give items with one link another instead. Returns whether there were any.
pub fn rename(cv: &mut Cv, from: &str, to: &str) -> bool {
    let mut any = false;
    for (_, mut item) in items(cv) {
        if item.link().as_deref() == Some(from) {
            *item.link() = Some(to.to_owned());
            any = true;
        }
    }
    any
}

/// Take the linked items from another version of the same CV, with what it hides.
pub fn take_items(cv: &mut Cv, from: &Cv) {
    let theirs: BTreeMap<String, Piece> = pieces(from).filter_map(|(_, p)| Some((p.link()?.to_owned(), p))).collect();
    for (_, mut item) in items(cv) {
        let Some(theirs) = item.link().as_ref().and_then(|l| theirs.get(l)) else { continue };
        match (item, theirs) {
            (Item::Employer(mine), Piece::Employer(e)) => *mine = Employer { collapsed: mine.collapsed, ..e.clone() },
            (Item::Entry(mine), Piece::Entry(e)) => *mine = Entry { collapsed: mine.collapsed, ..e.clone() },
            _ => {}
        }
    }
}

/// Take the links from another version of the same CV.
pub fn take_links(cv: &mut Cv, from: &Cv) {
    for ((_, mut item), (_, theirs)) in items(cv).zip(pieces(from)) {
        *item.link() = theirs.link().map(str::to_owned);
    }
}

/// Link a piece to something with the same content in a CV, or add it to `place`.
pub fn join(cv: &mut Cv, place: Place, mut piece: Piece, link: &str) -> Option<Spot> {
    if let Some((spot, _)) = find(cv, &piece) {
        set_link(cv, spot, Some(link.to_owned()));
        return Some(spot);
    }
    let Place::Section(i) = place else { return None };
    piece.set_link(Some(link.to_owned()));
    paste(cv, place, vec![piece]).map(|j| (i, j))
}

/// Bring the items with a link up to date. Returns whether that changed anything.
pub fn follow(cv: &mut Cv, link: &str, to: &Piece, forgotten: &mut Forgotten) -> bool {
    let mut changed = false;
    for (_, mut item) in items(cv) {
        if item.link().as_deref() != Some(link) || item.piece().plain() == to.plain() {
            continue;
        }
        match (item, to) {
            (Item::Employer(mine), Piece::Employer(theirs)) => {
                let Forgotten { roles, bullets } = forgotten;
                let merged = merge(&mine.roles, &theirs.roles, roles, hides_any, same_role, |mine, theirs| Role {
                    hidden: mine.hidden,
                    bullets: merge_bullets(&mine.bullets, &theirs.bullets, bullets),
                    ..theirs.clone()
                });
                mine.company.clone_from(&theirs.company);
                mine.roles = merged;
            }
            (Item::Entry(mine), Piece::Entry(theirs)) => {
                *mine = Entry {
                    link: mine.link.take(),
                    hidden: mine.hidden,
                    collapsed: mine.collapsed,
                    bullets: merge_bullets(&mine.bullets, &theirs.bullets, &mut forgotten.bullets),
                    ..theirs.clone()
                };
            }
            _ => continue,
        }
        changed = true;
    }
    changed
}

fn hides_any(role: &Role) -> bool {
    role.hidden || role.bullets.iter().any(|b| b.hidden)
}

fn same_role(a: &Role, b: &Role) -> bool {
    a.plain() == b.plain()
}

fn merge_bullets(mine: &[Bullet], theirs: &[Bullet], forgotten: &mut Vec<Bullet>) -> Bullets {
    let hides = |b: &Bullet| b.hidden && !b.text.trim().is_empty();
    let take = |mine: &Bullet, theirs: &Bullet| Bullet { hidden: mine.hidden, text: theirs.text.clone() };
    Bullets(merge(mine, theirs, forgotten, hides, |a, b| a.text == b.text, take))
}

/// Their list, with `take` applied to each pair that are the same thing. Edits
/// arrive one at a time, so whatever doesn't match exactly is the part being
/// edited, and is paired in order.
fn merge<T: Clone>(
    mine: &[T],
    theirs: &[T],
    forgotten: &mut Vec<T>,
    hides: impl Fn(&T) -> bool,
    same: impl Fn(&T, &T) -> bool,
    mut take: impl FnMut(&T, &T) -> T,
) -> Vec<T> {
    let mut left: Vec<Option<&T>> = mine.iter().map(Some).collect();
    let mut pairs: Vec<Option<T>> = theirs.iter().map(|_| None).collect();
    // The same place first, as two bullets can have the same text.
    for (i, new) in theirs.iter().enumerate() {
        if let Some(old) = left.get_mut(i).and_then(|old| old.take_if(|old| same(old, new))) {
            pairs[i] = Some(old.clone());
        }
    }
    for (new, pair) in theirs.iter().zip(&mut pairs).filter(|(_, pair)| pair.is_none()) {
        *pair = left.iter_mut().find_map(|old| old.take_if(|old| same(old, new))).cloned();
    }
    for (new, pair) in theirs.iter().zip(&mut pairs).filter(|(_, pair)| pair.is_none()) {
        *pair = forgotten.iter().position(|old| same(old, new)).map(|i| forgotten.remove(i));
    }
    let mut left = left.into_iter().flatten();
    for pair in pairs.iter_mut().filter(|pair| pair.is_none()) {
        *pair = left.next().cloned();
    }
    forgotten.extend(left.filter(|old| hides(old)).cloned());
    theirs.iter().zip(pairs).map(|(new, old)| old.map_or_else(|| new.clone(), |old| take(&old, new))).collect()
}

/// Before adding CVs from a backup: where an item has the same link as one in
/// `here` but other content, one of them was edited since. Keep both as they are
/// by giving the one from the backup, and any it matches there, a link of its own.
pub fn separate(here: &[Cv], added: &mut [&mut Cv], mut new_id: impl FnMut() -> String) {
    let mut seen: BTreeMap<String, Piece> = here.iter().flat_map(linked).collect();
    let mut renamed: BTreeMap<String, String> = BTreeMap::new();
    for cv in added {
        for (link, piece) in linked(cv) {
            let now = renamed.get(&link).unwrap_or(&link).clone();
            let now = if seen.get(&now).is_none_or(|p| *p == piece) { now } else { new_id() };
            if now != link {
                rename(cv, &link, &now);
                renamed.insert(link, now.clone());
            }
            seen.insert(now, piece);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn jobs(cv: &mut Cv) -> &mut Vec<Employer> {
        let Body::Employment { employers } = &mut cv.sections[0].body else { panic!() };
        employers
    }

    /// Two CVs sharing the example's first job.
    fn pair() -> (Cv, Cv) {
        let mut a = Cv::example();
        jobs(&mut a)[0].link = Some("x".into());
        (a.clone(), a)
    }

    /// Edit one, and carry it to the other.
    fn edit(a: &mut Cv, b: &mut Cv, forgotten: &mut Forgotten, f: impl FnOnce(&mut Employer)) {
        f(&mut jobs(a)[0]);
        for (link, piece) in linked(a) {
            follow(b, &link, &piece, forgotten);
        }
        assert_eq!(linked(a), linked(b));
    }

    fn hidden(cv: &mut Cv) -> Vec<String> {
        let roles = &jobs(cv)[0].roles;
        roles.iter().flat_map(|r| r.bullets.iter()).filter(|b| b.hidden).map(|b| b.text[..8].to_owned()).collect()
    }

    #[test]
    fn edits_reach_the_other_cv_but_hiding_does_not() {
        let (mut a, mut b) = pair();
        jobs(&mut b)[0].hidden = true;
        jobs(&mut b)[0].roles[0].bullets[1].hidden = true;
        jobs(&mut b)[0].roles[1].hidden = true;
        let f = &mut Forgotten::default();
        edit(&mut a, &mut b, f, |e| e.company = "New name".into());
        edit(&mut a, &mut b, f, |e| e.roles[0].bullets[3].hidden = true);
        edit(&mut a, &mut b, f, |e| e.roles[0].bullets[1].text.push('!'));
        edit(&mut a, &mut b, f, |e| e.roles[0].bullets.swap(1, 2));
        edit(&mut a, &mut b, f, |e| e.roles[0].bullets.insert(0, Bullet::default()));
        edit(&mut a, &mut b, f, |e| e.roles[0].bullets[0].text = "Brand new".into());
        edit(&mut a, &mut b, f, |e| e.roles[1].title = "Changed".into());
        edit(&mut a, &mut b, f, |e| e.roles.insert(0, Role::blank()));
        edit(&mut a, &mut b, f, |e| e.roles.swap(1, 2));
        assert_eq!(hidden(&mut a), ["Mentor t"]);
        assert_eq!(hidden(&mut b), ["Cut infr"]);
        let job = &jobs(&mut b)[0];
        assert!(job.hidden && job.company == "New name");
        assert_eq!(job.roles.iter().map(|r| r.hidden).collect::<Vec<_>>(), [false, true, false]);
        // Nothing else changed.
        assert_eq!(b.sections[1..], Cv::example().sections[1..]);
        assert_eq!(jobs(&mut b)[1..], jobs(&mut Cv::example())[1..]);
    }

    #[test]
    fn undoing_a_deletion_hides_again() {
        let (mut a, mut b) = pair();
        jobs(&mut b)[0].roles[0].bullets[1].hidden = true;
        jobs(&mut b)[0].roles[1].bullets[0].hidden = true;
        let (before, want) = (jobs(&mut a)[0].clone(), b.clone());
        let f = &mut Forgotten::default();
        // Remove a bullet, join two, and remove a role.
        edit(&mut a, &mut b, f, |e| drop(e.roles[0].bullets.remove(1)));
        edit(&mut a, &mut b, f, |e| *e = before.clone());
        assert_eq!(b, want);
        edit(&mut a, &mut b, f, |e| {
            let joined = e.roles[0].bullets.remove(1);
            e.roles[0].bullets[0].text.push_str(&joined.text);
        });
        edit(&mut a, &mut b, f, |e| *e = before.clone());
        assert_eq!(b, want);
        edit(&mut a, &mut b, f, |e| drop(e.roles.remove(1)));
        edit(&mut a, &mut b, f, |e| *e = before.clone());
        assert_eq!(b, want);
    }

    #[test]
    fn links_join_or_add() {
        let (a, _) = pair();
        let piece = pieces(&a).next().unwrap().1;
        let mut blank = Cv::blank();
        assert_eq!(join(&mut blank, Place::Section(0), piece.clone(), "y"), Some((0, 0)));
        assert_eq!(linked(&blank).keys().collect::<Vec<_>>(), ["y"]);
        let mut same = Cv::example();
        assert_eq!(join(&mut same, Place::Section(0), piece, "y"), Some((0, 0)));
        assert_eq!(jobs(&mut same).len(), jobs(&mut Cv::example()).len());
        assert!(rename(&mut same, "y", "z") && !rename(&mut same, "y", "z"));
        take_links(&mut same, &a);
        assert_eq!(same, a);
        let mut newer = a.clone();
        jobs(&mut newer)[0].roles[0].bullets[0] = Bullet { text: "New".into(), hidden: true };
        let mut updated = same.clone();
        take_items(&mut updated, &newer);
        assert_eq!(updated, newer);
        unlink_all(&mut same);
        assert_eq!(same, Cv::example());
    }

    #[test]
    fn links_stay_in_this_browser() {
        let (a, _) = pair();
        assert!(a.to_json().contains("link\""));
        assert_eq!(Cv::from_json(&a.to_json()), Ok(a.clone()));
        assert!(!a.to_json_pretty().contains("link\""));
        assert_eq!(a.for_sharing(true), Cv::example());
        // Nor do they arrive in a share link.
        assert_eq!(crate::share::unpack(&crate::share::pack(&a)), Ok(Cv::example()));
    }

    #[test]
    fn backups_keep_what_they_hold() {
        let (old, mut now) = pair();
        jobs(&mut now)[0].company = "Edited since".into();
        let (mut first, mut second, mut same) = (old.clone(), old.clone(), now.clone());
        separate(std::slice::from_ref(&now), &mut [&mut first, &mut second, &mut same], || "new".into());
        assert_eq!(linked(&first).keys().collect::<Vec<_>>(), ["new"]);
        assert_eq!(first, second);
        assert_eq!(jobs(&mut first)[0].company, jobs(&mut old.clone())[0].company);
        // With nothing here, links in a backup still work.
        let (mut first, mut second) = (old.clone(), old.clone());
        separate(&[], &mut [&mut first, &mut second], || unreachable!());
        assert_eq!(first, old);
    }
}
