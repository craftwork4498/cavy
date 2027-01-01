//! `cavy check`: reports spelling and grammar, as code linters do.

use std::collections::HashSet;
use std::fmt::Write;
use std::path::{Path, PathBuf};

use cavy_core::prose::{Passage, Problem};
use cavy_core::spell::{Checker, ENGLISH};
use clap::{Args, ValueEnum, builder::PossibleValuesParser};

use crate::config::Config;
use crate::json::strings;
use crate::{BYTE_ORDER_MARK, is_dash, parse, print, read, shown};

#[derive(Args)]
pub struct Check {
    /// Files to check, or - for standard input
    #[arg(required = true, value_name = "FILE")]
    files: Vec<PathBuf>,

    /// Correct the clear mistakes, marked [*], and list the rest
    #[arg(long)]
    fix: bool,

    /// How to list what was found
    #[arg(short, long, value_enum, default_value = "text")]
    format: Format,

    /// Which English to expect [default: from the settings, or british]
    #[arg(short, long, value_parser = PossibleValuesParser::new(ENGLISH))]
    english: Option<String>,

    /// Read the settings from this file only
    #[arg(short, long, value_name = "FILE")]
    config: Option<PathBuf>,

    /// Rules to leave out, separated by commas, or a kind: spelling, grammar or style
    #[arg(short, long, value_name = "RULE", value_delimiter = ',')]
    ignore: Vec<String>,
}

#[derive(Clone, Copy, PartialEq, ValueEnum)]
enum Format {
    /// For people, starting with the file and line, which many editors understand
    Text,
    /// For other programs
    Json,
}

/// A problem, and where it is.
struct Found {
    passage: Passage,
    problem: Problem,
    /// Both count from 1, in characters.
    line: usize,
    column: usize,
}

struct Work<'a> {
    options: &'a Check,
    checker: Checker,
    words: HashSet<String>,
    ignore: Vec<String>,
}

/// Returns whether there is nothing left to correct.
pub fn run(options: &Check) -> Result<bool, String> {
    if options.files.iter().filter(|f| is_dash(f)).count() > 1 {
        return Err("standard input can only be read once".into());
    }
    // Two things can't both go to standard output.
    if options.fix && options.format == Format::Json && options.files.iter().any(|f| is_dash(f)) {
        return Err("--fix writes standard input to standard output, so it can't be used with --format json".into());
    }
    let settings = Config::load(options.config.as_deref())?.check;
    let words = settings.words.iter().map(|w| w.trim().to_lowercase()).collect();
    let ignore = [settings.ignore, options.ignore.clone()].concat();
    let checker = Checker::new(options.english.as_ref().or(settings.english.as_ref()).map_or("british", |e| e));
    if let Some(rule) = ignore.iter().find(|r| !is_kind(r) && !checker.has_rule(r)) {
        return Err(format!("there is no rule called {rule}. The names are in brackets in the list of problems"));
    }

    let mut work = Work { options, checker, words, ignore };
    let (mut report, mut list) = (String::new(), vec![]);
    let (mut count, mut clear, mut files) = (0, 0, 0);
    let (mut fixed, mut failed) = (0, false);
    let mut filtered = None;
    for file in &options.files {
        let (found, fixes) = match work.check(file, &mut filtered) {
            Ok(done) => done,
            Err(e) => {
                eprintln!("error: {}: {e}", shown(file));
                failed = true;
                continue;
            }
        };
        count += found.len();
        clear += found.iter().filter(|f| f.problem.sure).count();
        files += usize::from(!found.is_empty());
        fixed += fixes;
        for f in &found {
            match options.format {
                Format::Text => describe(&mut report, file, f),
                Format::Json => list.push(entry(file, f)),
            }
        }
    }

    if options.format == Format::Json {
        report = serde_json::to_string_pretty(&list).expect("a report always serialises") + "\n";
    } else {
        if fixed > 0 {
            let _ = writeln!(report, "Fixed {}.", some(fixed, "problem"));
        }
        if count > 0 {
            let _ = writeln!(report, "Found {} in {}.", some(count, "problem"), some(files, "file"));
        } else if !failed {
            report.push_str(if fixed > 0 { "Nothing else looks wrong.\n" } else { "Nothing looks wrong.\n" });
        }
        if clear > 0 {
            let _ = writeln!(report, "{clear} can be fixed with --fix.");
        }
    }
    match filtered {
        Some(json) => {
            eprint!("{report}");
            print(&json)?;
        }
        None => print(&report)?,
    }
    if failed { Err("not everything could be checked".into()) } else { Ok(count == 0) }
}

fn is_kind(name: &str) -> bool {
    ["spelling", "grammar", "style"].contains(&name)
}

fn some(n: usize, what: &str) -> String {
    format!("{n} {what}{}", if n == 1 { "" } else { "s" })
}

impl Work<'_> {
    /// The problems left in a file, and how many were fixed. Standard input, once fixed,
    /// goes in `filtered`.
    fn check(&mut self, file: &Path, filtered: &mut Option<String>) -> Result<(Vec<Found>, usize), String> {
        // Putting one thing right can reveal another, but not for ever.
        const ROUNDS: usize = 5;
        let original = read(file)?;
        let mut json = original.clone();
        let mut found = self.find(&json)?;
        let mut fixed = 0;
        for _ in 0..if self.options.fix { ROUNDS } else { 0 } {
            if !found.iter().any(|f| f.problem.sure) {
                break;
            }
            fixed += fix(&mut json, &found, file)?;
            found = self.find(&json)?;
        }
        if self.options.fix && is_dash(file) {
            *filtered = Some(json);
        } else if json != original {
            std::fs::write(file, json).map_err(|e| format!("couldn't write it: {e}"))?;
        }
        Ok((found, fixed))
    }

    fn find(&mut self, json: &str) -> Result<Vec<Found>, String> {
        let doc = parse(json, cavy_core::Content::from_json)?;
        let texts = strings(json.trim_start_matches(BYTE_ORDER_MARK));
        let skipped = json.len() - json.trim_start_matches(BYTE_ORDER_MARK).len();
        let mut found = vec![];
        for passage in doc.passages() {
            for problem in self.checker.check(&passage.text, &self.words) {
                if self.ignore.iter().any(|i| *i == problem.rule || *i == problem.kind) {
                    continue;
                }
                // It could only be missing if a key is there twice.
                let text = texts.get(&passage.spot.path).filter(|t| t.value == passage.text);
                let before = &json[..text.map_or(0, |t| skipped + t.place(problem.start))];
                let line_start = before.rfind('\n').map_or(0, |i| i + 1);
                let column = before[line_start..].trim_start_matches(BYTE_ORDER_MARK).chars().count() + 1;
                let line = before.matches('\n').count() + 1;
                found.push(Found { passage: passage.clone(), problem, line, column });
            }
        }
        Ok(found)
    }
}

/// Make the clear corrections, changing nothing else in the file.
fn fix(json: &mut String, found: &[Found], file: &Path) -> Result<usize, String> {
    let skipped = json.len() - json.trim_start_matches(BYTE_ORDER_MARK).len();
    let texts = strings(&json[skipped..]);
    let mut edits = vec![];
    for Found { passage, problem, line, column } in found.iter().filter(|f| f.problem.sure) {
        let text = texts.get(&passage.spot.path).filter(|t| t.value == passage.text);
        let text = text.ok_or("part of it is there twice, so it can't be fixed")?;
        let mut edit = text.edit(&problem.fixes[0]);
        edit.start += skipped;
        edit.end += skipped;
        edits.push(edit);
        let (wrong, right) = change(passage, problem, 0);
        eprintln!("fixed {}:{line}:{column}: {wrong} to {right}", shown(file));
    }
    // From the end, so that the others stay where they are.
    edits.sort_by_key(|e| std::cmp::Reverse(e.start));
    for edit in &edits {
        edit.apply(json);
    }
    Ok(edits.len())
}

/// The words to change and what to, with enough around them to make sense.
fn change(passage: &Passage, problem: &Problem, fix: usize) -> (String, String) {
    let wrong = &passage.text[problem.start..problem.end];
    (quote(wrong), quote(&problem.after(&passage.text, &problem.fixes[fix])))
}

fn quote(text: &str) -> String {
    if text.is_empty() { "nothing".into() } else { format!("\"{}\"", text.replace('\n', " ")) }
}

fn describe(out: &mut String, file: &Path, Found { passage, problem, line, column }: &Found) {
    let Problem { rule, kind, message, start, end, fixes, sure } = problem;
    let mark = if *sure { " [*]" } else { "" };
    let _ = writeln!(out, "{}:{line}:{column}: {kind}: {message} [{rule}]{mark}", shown(file));
    let _ = writeln!(out, "    {}", passage.spot.place);

    // The words around it, on one line.
    const AROUND: usize = 40;
    let (before, rest) = passage.text.split_at(*start);
    let (wrong, after) = rest.split_at(end - start);
    let before: Vec<char> = before.chars().rev().take_while(|c| *c != '\n').collect();
    let cut = before.len() > AROUND;
    let before: String = before.into_iter().take(AROUND).collect::<Vec<_>>().into_iter().rev().collect();
    let line: String = after.chars().take_while(|c| *c != '\n').collect();
    let after: String = line.chars().take(AROUND).collect();
    let (dots, more) = (if cut { "..." } else { "" }, if after.len() < line.len() { "..." } else { "" });
    let wrong = wrong.replace('\n', " ");
    let _ = writeln!(out, "    | {dots}{before}{wrong}{after}{more}");
    let indent = " ".repeat(dots.len() + before.chars().count());
    let _ = writeln!(out, "    | {indent}{}", "^".repeat(wrong.chars().count().max(1)));
    if !fixes.is_empty() {
        let options: Vec<String> = (0..fixes.len()).map(|i| change(passage, problem, i).1).collect();
        let _ = writeln!(out, "    = change to {}", options.join(" or "));
    }
    out.push('\n');
}

fn entry(file: &Path, Found { passage, problem, line, column }: &Found) -> serde_json::Value {
    serde_json::json!({
        "file": shown(file),
        "line": line,
        "column": column,
        "place": passage.spot.place,
        "kind": problem.kind,
        "rule": problem.rule,
        "message": problem.message,
        "text": passage.text[problem.start..problem.end],
        "suggestions": problem.fixes.iter().map(|f| problem.after(&passage.text, f)).collect::<Vec<_>>(),
        "fixable": problem.sure,
    })
}
