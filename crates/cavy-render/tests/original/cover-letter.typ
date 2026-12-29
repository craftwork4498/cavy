#import "letter.typ"

// Copy this file for each application, e.g. cover-letter-acme.typ, and replace the [bracketed] text.

#show: letter.conf.with(
  name: "Sam Taylor",
  contact: ("sam.taylor@example.com", "+44 7700 900123", "Exampleton, England"),
  recipient: ("[Hiring Manager Name]", "[Company Name]", "[Address Line]", "[Town, Postcode]"),
  // date: "15 January 2030",  // defaults to today
  subject: "Application for [Job Title] – [Reference Number]",
  salutation: "Dear [Hiring Manager Name / Hiring Manager],",
  // Use "Yours faithfully," if you don't know the recipient's name.
  closing: "Yours sincerely,",
)

// Opening: the role, where you saw it, and a one-line hook.
I am writing to apply for the [Job Title] role at [Company Name], advertised on [source]. As a Senior Software Engineer with a research background in distributed systems, I am keen to bring that experience to [team / mission / product].

// Why you: two or three pieces of evidence matched to the job description.
In my current role at Northwind Example Systems, I lead a team building a high-throughput event-processing platform. [Evidence 1: match the first key requirement, e.g. a system you designed and its measurable result.] [Evidence 2: match a second requirement, e.g. research, publications or open-source work.] [Evidence 3: leadership, mentoring or working with stakeholders.]

// Why them: show you know what they do and why it appeals.
[What draws you to this organisation specifically: their work, mission or a recent project, and how it fits where you want to take your career.]

// Close: availability and a call to action.
I would welcome the opportunity to discuss how my experience could contribute to [Company Name]. Thank you for considering my application; my CV is attached for your reference.
