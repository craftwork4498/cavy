#import "cv.typ"

// Your details. `contact` is a list, so add or remove items as you like.
#show: cv.conf.with(
  name: "Sam Taylor",
  contact: ("sam.taylor@example.com", "+44 7700 900123", "Exampleton, England"),
  // Two or three sentences: what you do, what you are good at, what you have delivered.
  // Delete this line if you don't want a profile.
  profile: [Senior Software Engineer with a research background in distributed systems. Experienced in turning research prototypes into reliable production services and leading small teams.],
)

// Reorder, remove or add sections here. Most are files in content/.
// To start a section on a new page, put #pagebreak() before its heading.

== Employment

#include "content/employment.typ"

== Projects

#include "content/projects.typ"

== Publications & Talks

#include "content/publications.typ"

== Education

#include "content/education.typ"

== Skills

#include "content/skills.typ"

== Interests

Bouldering, baking sourdough, and restoring vintage synthesisers
