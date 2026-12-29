#import "../cv.typ"

// #cv.entry is for any single dated item: a project, award, course or volunteer role.
// Use `until:` for an end date, or `current: true` to show "Present".

#cv.entry("Tidepool", "Open source (Rust)", cv.date(2023, 2), current: true, desc: [
  - Command-line tool for replaying and inspecting message-queue traffic, with a plugin system for custom formats.
  - Maintain the project, review contributions and publish releases. #link("https://example.com/tidepool")[example.com/tidepool]
])
