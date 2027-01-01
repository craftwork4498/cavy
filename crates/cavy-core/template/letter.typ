#import "cv.typ"

// Cover letter layout matching the CV: same name/contact header, and the same options
// for the font, margins and so on.
#let conf(
  name: "Joe Bloggs",
  contact: (),
  recipient: (),
  date: "",
  subject: "",
  salutation: "Dear Hiring Manager,",
  closing: "Yours sincerely,",
  ..look,
  doc,
) = {
  set par(spacing: 1.1em)
  show: cv.base.with(name: name, contact: contact, title: "Cover Letter", ..look)

  v(8pt)

  grid(
    columns: (1fr, auto),
    align(left)[#recipient.join(linebreak())],
    align(right)[#date],
  )
  v(8pt)

  if subject != "" {
    [*#subject*]
    v(4pt)
  }

  [#salutation]
  doc

  v(8pt)
  [#closing]
  v(18pt)
  [*#name*]
}
