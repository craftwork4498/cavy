//! Cover letters.

use serde::{Deserialize, Serialize};

use crate::hints::Hint;
use crate::library::Content;
use crate::look::Look;
use crate::markup::one_line;
use crate::model::{Details, Doc, LoadError, VERSION, file_stem};
use crate::prose::Spot;
use crate::typst::File;

pub const FORMAT: &str = "cavy-letter";

/// Prompts for a new letter. `[company]` and `[job title]` are filled in from
/// the letter's own fields.
const STARTER: &str = "\
I am writing to apply for the [job title] role at [company], advertised on [where you saw it]. \
[One sentence on who you are and why this role suits you.]

[Why you: two or three pieces of evidence that match the job description, such as something you built and its measurable result.]

[Why them: what draws you to this organisation, such as its work, its mission or a recent project.]

I would welcome the chance to discuss how my experience could help [company]. \
Thank you for considering my application. My CV is attached.";

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Letter {
    pub format: String,
    pub version: u32,
    #[serde(default)]
    pub name: String,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub contact: Vec<String>,
    #[serde(default)]
    pub company: String,
    #[serde(default)]
    pub job_title: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub reference: String,
    /// Who it is to, such as "Ms Jane Smith".
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub recipient: String,
    /// Several lines, without the recipient or company.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub address: String,
    /// Empty for today, so that it is right on the day it is sent.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub date: String,
    /// Empty to follow from the recipient.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub greeting: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub closing: String,
    #[serde(default)]
    pub body: String,
    /// How it looks, if that was changed.
    #[serde(default, skip_serializing_if = "Look::is_default")]
    pub look: Look,
    /// As [`crate::Cv::own_details`].
    #[serde(skip)]
    pub own_details: bool,
}

impl Letter {
    pub fn starter() -> Letter {
        Letter {
            format: FORMAT.into(),
            version: VERSION,
            name: String::new(),
            contact: vec![String::new(); 3],
            company: String::new(),
            job_title: String::new(),
            reference: String::new(),
            recipient: String::new(),
            address: String::new(),
            date: String::new(),
            greeting: String::new(),
            closing: String::new(),
            body: STARTER.into(),
            look: Look::default(),
            own_details: false,
        }
    }

    pub(crate) fn from_value(json: serde_json::Value) -> Result<Letter, LoadError> {
        serde_json::from_value(json).map_err(|e| LoadError::Damaged(e.to_string()))
    }

    /// The greeting to use when none is given.
    pub fn default_greeting(&self) -> String {
        const TITLES: [&str; 11] = ["mr", "mrs", "ms", "miss", "mx", "dr", "prof", "professor", "sir", "dame", "rev"];
        let words: Vec<&str> = self.recipient.split_whitespace().collect();
        let title = |w: &str| TITLES.contains(&w.trim_end_matches('.').to_lowercase().as_str());
        match words[..] {
            [] => "Dear Hiring Manager,".into(),
            // Knights are "Sir John", never "Sir Smith".
            [first, second, ..] if matches!(first.to_lowercase().as_str(), "sir" | "dame") => {
                format!("Dear {first} {second},")
            }
            [first, .., last] if title(first) => format!("Dear {first} {last},"),
            _ => format!("Dear {},", words.join(" ")),
        }
    }

    pub fn greeting(&self) -> String {
        or(&self.greeting, self.default_greeting())
    }

    /// "Yours sincerely" to someone named, and otherwise "Yours faithfully".
    pub fn default_closing(&self) -> String {
        let greeting = self.greeting().to_lowercase();
        let unnamed = ["sir or madam", "sir/madam", "sir / madam", "madam", "hiring", "recruit", "team", "whom"];
        let faithful = greeting.trim_end_matches(',') == "dear sir" || unnamed.iter().any(|w| greeting.contains(w));
        if faithful { "Yours faithfully,".into() } else { "Yours sincerely,".into() }
    }

    pub fn closing(&self) -> String {
        or(&self.closing, self.default_closing())
    }

    pub fn subject(&self) -> String {
        match (self.job_title.trim(), self.reference.trim()) {
            ("", "") => String::new(),
            ("", reference) => format!("Reference: {reference}"),
            (job, "") => format!("Application for {job}"),
            (job, reference) => format!("Application for {job} – {reference}"),
        }
    }

    /// A name for the document, made from what the letter is about.
    pub fn suggested_title(&self) -> String {
        match (self.company.trim(), self.job_title.trim()) {
            ("", "") => "Cover letter".into(),
            ("", job) => format!("Letter: {job}"),
            (company, "") => format!("Letter to {company}"),
            (company, job) => format!("{company}: {job}"),
        }
    }

    /// The body with `[company]` and `[job title]` filled in, where known.
    pub fn filled_body(&self) -> String {
        let mut out = String::with_capacity(self.body.len());
        let mut rest = self.body.as_str();
        while let Some((before, prompt, after)) = next_prompt(rest) {
            out.push_str(before);
            let value = match prompt.to_lowercase().as_str() {
                "[company]" => &self.company,
                "[job title]" => &self.job_title,
                _ => "",
            };
            if value.trim().is_empty() {
                out.push_str(prompt);
            } else {
                // Plain text, whatever characters are in it.
                out.push_str(&one_line(value).replace('*', "\\*").replace('[', "\\["));
            }
            rest = after;
        }
        out.push_str(rest);
        out
    }

    /// The prompts still to be replaced, each once.
    pub fn prompts(&self) -> Vec<String> {
        let body = self.filled_body();
        let mut found: Vec<String> = vec![];
        let mut rest = body.as_str();
        while let Some((_, prompt, after)) = next_prompt(rest) {
            if !found.iter().any(|f| f == prompt) {
                found.push(prompt.to_owned());
            }
            rest = after;
        }
        found
    }
}

/// Find the next `[prompt]`, and the text on each side. Links are not prompts,
/// nor is anything over a line long.
pub(crate) fn next_prompt(text: &str) -> Option<(&str, &str, &str)> {
    let mut open = None;
    let mut escaped = false;
    for (i, c) in text.char_indices() {
        match c {
            '\\' => {
                escaped = !escaped;
                continue;
            }
            '[' if !escaped => open = Some(i),
            '\n' => open = None,
            ']' => {
                if let Some(start) = open.take()
                    && i > start + 1
                    && !text[i + 1..].starts_with('(')
                {
                    return Some((&text[..start], &text[start..=i], &text[i + 1..]));
                }
            }
            _ => {}
        }
        escaped = false;
    }
    None
}

fn or(text: &str, fallback: String) -> String {
    if text.trim().is_empty() { fallback } else { text.trim().into() }
}

impl Doc for Letter {
    fn name(&mut self) -> &mut String {
        &mut self.name
    }

    fn contact(&mut self) -> &mut Vec<String> {
        &mut self.contact
    }

    fn details(&self) -> Details {
        Details { name: self.name.clone(), contact: self.contact.clone() }
    }

    fn look(&self) -> &Look {
        &self.look
    }

    fn look_mut(&mut self) -> &mut Look {
        &mut self.look
    }

    fn own_details(&self) -> bool {
        self.own_details
    }

    fn set_own_details(&mut self, own: bool) {
        self.own_details = own;
    }

    fn into_content(self) -> Content {
        Content::Letter(self)
    }

    fn prose(&mut self, visit: &mut dyn FnMut(Spot, &mut String)) {
        let spot = Spot { field: "body".into(), path: vec!["body".into()], place: "Letter".into() };
        visit(spot, &mut self.body);
    }

    fn hints(&self, pages: usize) -> Vec<Hint> {
        crate::hints::letter(self, pages)
    }

    fn typst_files(&self, today: &str) -> Vec<File> {
        crate::typst::letter_files(self, today)
    }

    fn docx(&self, today: &str) -> Vec<u8> {
        crate::docx::letter(self, today)
    }

    fn export_name(&self) -> String {
        let name = file_stem(&self.name, "My");
        match self.company.trim() {
            "" => format!("{name}-Cover-Letter"),
            company => format!("{name}-Cover-Letter-{}", file_stem(company, "Company")),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn to(recipient: &str) -> Letter {
        Letter { recipient: recipient.into(), ..Letter::starter() }
    }

    #[test]
    fn greetings() {
        for (recipient, greeting, closing) in [
            ("", "Dear Hiring Manager,", "Yours faithfully,"),
            ("Ms Jane Smith", "Dear Ms Smith,", "Yours sincerely,"),
            ("Dr. Jane van Smith", "Dear Dr. Smith,", "Yours sincerely,"),
            ("Jane Smith", "Dear Jane Smith,", "Yours sincerely,"),
            ("Jane", "Dear Jane,", "Yours sincerely,"),
            ("Sir John Smith", "Dear Sir John,", "Yours sincerely,"),
            ("The Recruitment Team", "Dear The Recruitment Team,", "Yours faithfully,"),
        ] {
            assert_eq!((to(recipient).greeting(), to(recipient).closing()), (greeting.into(), closing.into()));
        }
        let mut letter = Letter { greeting: "Dear Sir or Madam,".into(), ..to("Jane") };
        assert_eq!(letter.closing(), "Yours faithfully,");
        letter.closing = "Best wishes,".into();
        assert_eq!(letter.closing(), "Best wishes,");
    }

    #[test]
    fn fills_in_prompts() {
        let mut letter = Letter::starter();
        assert_eq!(letter.prompts().len(), 6);
        letter.company = "A*b [c] Ltd".into();
        letter.job_title = "Engineer".into();
        letter.body = "The [Job title] at [company]. See [this](https://a.b) or [that]. [that] \\[no] [] [a\nb]".into();
        assert_eq!(
            letter.filled_body(),
            "The Engineer at A\\*b \\[c] Ltd. See [this](https://a.b) or [that]. [that] \\[no] [] [a\nb]"
        );
        assert_eq!(letter.prompts(), ["[that]"]);
    }

    #[test]
    fn names() {
        let mut letter = Letter { name: "Ada Example".into(), ..Letter::starter() };
        assert_eq!(
            (letter.suggested_title(), letter.export_name()),
            ("Cover letter".into(), "Ada-Example-Cover-Letter".into())
        );
        letter.company = "Acme & Co".into();
        letter.job_title = "Engineer".into();
        letter.reference = "R/1".into();
        assert_eq!(letter.suggested_title(), "Acme & Co: Engineer");
        assert_eq!(letter.export_name(), "Ada-Example-Cover-Letter-Acme-Co");
        assert_eq!(letter.subject(), "Application for Engineer – R/1");
    }

    #[test]
    fn hostile_input_is_fast() {
        for unit in ["[", "[a]", "\\", "[a](", "]", "[company]"] {
            let letter = Letter { body: unit.repeat(50_000), ..Letter::starter() };
            letter.filled_body();
            letter.prompts();
        }
    }
}
