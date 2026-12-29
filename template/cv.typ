#let date(year, month, day: 1) = {
  datetime(year: year, month: month, day: day).display("[month repr:short] [year]")
}

// "from – until", leaving out whichever is missing.
#let dates(from, until) = (from, until).filter(d => d not in (none, "")).join(" – ")

// Heading on the left, dates in italics on the right.
#let title-row(title, dates) = block(below: 8pt, grid(columns: (1fr, auto), title, if dates != none { emph(dates) }))

// A single dated item. `current` shows the end date as "Present"; `date2` adds a second date or note.
#let entry(role, company, from, until: none, current: false, desc: none, date2: none) = {
  let until = if current { "Present" } else { until }
  title-row(
    if role == "" [=== #company] else {
      grid(columns: 2, [=== #role], if company != "" [, #company])
    },
    (dates(from, until), date2).filter(d => d not in (none, "")).join(", "),
  )
  text(9pt, desc)
}

// A role for use inside `employer`. Leave out `until` if it is current.
#let role(title, from, until: "Present", desc) = (title: title, from: from, until: until, desc: desc)

// One employer with one or more roles, newest first.
// Several roles share a company heading with the overall dates.
#let employer(company, ..roles) = {
  let roles = roles.pos()
  let body = if roles.len() == 0 {
    [=== #company]
  } else if roles.len() == 1 {
    let r = roles.first()
    entry(r.title, company, r.from, until: r.until, desc: r.desc)
  } else {
    title-row([=== #company], dates(roles.last().from, roles.first().until))
    for r in roles {
      block(inset: (left: 8pt), {
        title-row([==== #r.title], dates(r.from, r.until))
        text(9pt, r.desc)
      })
    }
  }
  block(above: 16pt, below: 16pt, body)
}

// Skills, as one "*Label:* items" paragraph per category.
#let skills(doc) = block(above: 8pt, {
  set text(9pt)
  set par(spacing: 0.7em, hanging-indent: 1em)
  doc
})

// One category of skills for `skill-columns`: a heading and a bulleted list.
#let skill(label, items) = {
  if label != "" [=== #label]
  text(9pt, items)
}

// Skills side by side, `count` across. Some software that reads CVs
// mixes up the text of columns, so `skills` is the safer choice.
#let skill-columns(count, ..groups) = {
  let groups = groups.pos()
  block(above: 8pt, grid(
    columns: (1fr,) * calc.min(count, groups.len()),
    column-gutter: 12pt,
    row-gutter: 12pt,
    ..groups,
  ))
}

// Page setup and name/contact header, shared by the CV and cover letters.
#let base(name: "", contact: (), title: "", margin: 18mm, doc) = {
  set document(title: name + " – " + title, author: name)
  set page(margin: margin)
  set text(font: "Noto Sans", size: 10pt)
  grid(
    columns: (auto, 1fr),
    text(12pt)[= #name],
    align(right + bottom, contact.join(" / ")),
  )
  doc
}

#let conf(name: "Joe Bloggs", contact: (), profile: none, doc) = {
  show: base.with(name: name, contact: contact, title: "CV")
  if profile != none { emph(profile) }

  // Section headings, with a line from the end of the text to the right margin.
  show heading.where(level: 2): it => {
    v(4pt)
    block(sticky: true, grid(
      columns: (auto, 1fr),
      column-gutter: 8pt,
      align: horizon,
      it, line(length: 100%, stroke: 0.5pt + luma(150)),
    ))
    v(4pt)
  }
  doc
}
