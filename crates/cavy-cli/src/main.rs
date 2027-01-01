//! `cavy`: builds CVs and cover letters from Cavy files, without a browser.

mod check;
mod config;
mod json;

use std::collections::HashSet;
use std::io::{IsTerminal, Read, Write};
use std::path::{Path, PathBuf};
use std::process::ExitCode;

use cavy_core::{Backup, Content, Doc, json_resume, look::Font, model::LoadError, project};
use cavy_render::{Renderer, pdf};
use clap::{Args, Parser, Subcommand, ValueEnum};

#[derive(Parser)]
#[command(version, about = "Build CVs and cover letters from Cavy files")]
#[command(after_help = "Make Cavy files at https://craftwork4498.github.io/cavy/ with File, Save as a Cavy file.")]
struct Cli {
    #[command(subcommand)]
    command: Command,
}

#[derive(Subcommand)]
enum Command {
    /// Turn Cavy files into PDF, Word or Typst
    #[command(after_help = "Examples:
  cavy build cv.cavy.json                      cv.pdf, beside it
  cavy build cv.cavy.json -o cv.docx           a Word file
  cavy build *.cavy.json -f pdf,docx -o out/   several, into a folder")]
    Build(Build),
    /// Look for spelling and grammar mistakes
    #[command(visible_alias = "lint")]
    #[command(after_help = r#"Examples:
  cavy check cv.cavy.json                      list what looks wrong
  cavy check cv.cavy.json --fix                correct the clear mistakes
  cavy check *.cavy.json --format json         a report for other programs

Settings, such as words to accept, come from cavy.toml in this folder and from
cavy/config.toml in your own settings folder, usually ~/.config:

  [check]
  words = ["Keycloak", "Wireshark"]
  english = "british"
  ignore = ["style"]

The exit code is 0 if nothing is wrong, 1 if something is, and 2 if a file couldn't be checked."#)]
    Check(check::Check),
    /// Show the open source licences of what this program includes
    #[command(visible_alias = "licences")]
    Licenses,
}

#[derive(Args)]
struct Build {
    /// Cavy or JSON Resume files to build, or - for standard input
    #[arg(required = true, value_name = "FILE")]
    files: Vec<PathBuf>,

    /// What to make, separated by commas [default: from the name in --output, or pdf]
    #[arg(short, long, value_enum, value_delimiter = ',')]
    format: Vec<Format>,

    /// A file, a folder, or - for standard output [default: beside each file]
    #[arg(short, long, value_name = "PATH")]
    output: Option<PathBuf>,

    /// The date for letters that don't have one [default: today]
    #[arg(long, value_name = "TEXT")]
    date: Option<String>,
}

#[derive(Clone, Copy, PartialEq, ValueEnum)]
enum Format {
    /// The finished document
    Pdf,
    /// An editable Word file, with a simpler layout
    Docx,
    /// A Typst project, with the fonts
    Zip,
    /// A CV for other tools that read JSON Resume
    JsonResume,
}

impl Format {
    fn extension(self) -> &'static str {
        match self {
            Format::Pdf => "pdf",
            Format::Docx => "docx",
            Format::Zip => "zip",
            Format::JsonResume => "resume.json",
        }
    }

    fn of(path: &Path) -> Option<Format> {
        let name = path.file_name()?.to_str()?.to_ascii_lowercase();
        let ends = |f: &Format| name.strip_suffix(f.extension()).is_some_and(|stem| stem.ends_with('.'));
        [Format::Pdf, Format::Docx, Format::Zip, Format::JsonResume].into_iter().find(ends)
    }
}

/// Where the results go.
enum Output {
    Stdout,
    File(PathBuf),
    Folder(PathBuf),
    Beside,
}

fn main() -> ExitCode {
    let result = match Cli::parse().command {
        Command::Build(build) => run(build),
        Command::Check(options) => check::run(&options),
        Command::Licenses => licenses(),
    };
    match result {
        Ok(true) => ExitCode::SUCCESS,
        Ok(false) => ExitCode::FAILURE,
        Err(e) => {
            eprintln!("error: {e}");
            ExitCode::from(2)
        }
    }
}

/// Written by `mise run licences`.
const LICENSES: &str = include_str!("../THIRD-PARTY-LICENSES.txt");

fn licenses() -> Result<bool, String> {
    print(LICENSES).map(|()| true)
}

fn print(text: &str) -> Result<(), String> {
    match std::io::stdout().write_all(text.as_bytes()) {
        // The reader has seen enough, as with `cavy licenses | head`.
        Err(e) if e.kind() == std::io::ErrorKind::BrokenPipe => Ok(()),
        written => written.map_err(|e| format!("couldn't write to standard output: {e}")),
    }
}

/// Returns whether every file was built, or what is wrong with the request.
fn run(build: Build) -> Result<bool, String> {
    let (formats, output) = plan(&build)?;
    let mut builder = Builder {
        formats,
        output,
        date: build.date.unwrap_or_else(|| jiff::Zoned::now().strftime("%-d %B %Y").to_string()),
        renderer: None,
        written: HashSet::new(),
    };
    let mut all = true;
    for file in &build.files {
        if let Err(e) = builder.build(file) {
            eprintln!("error: {}: {e}", shown(file));
            all = false;
        }
    }
    Ok(all)
}

fn is_dash(path: &Path) -> bool {
    path.as_os_str() == "-"
}

fn shown(file: &Path) -> String {
    if is_dash(file) { "standard input".into() } else { file.display().to_string() }
}

/// Work out the formats and the output, before doing anything.
fn plan(build: &Build) -> Result<(Vec<Format>, Output), String> {
    let mut formats: Vec<Format> = vec![];
    for f in &build.format {
        if !formats.contains(f) {
            formats.push(*f);
        }
    }
    let count = build.files.len() * formats.len().max(1);
    let from_stdin = build.files.iter().filter(|f| is_dash(f)).count();
    if from_stdin > 1 {
        return Err("standard input can only be read once".into());
    }
    let output = match &build.output {
        None if from_stdin == 0 => Output::Beside,
        None if build.files.len() == 1 => Output::Stdout,
        None => return Err("standard input has no name to use. Choose a folder with --output".into()),
        Some(path) if is_dash(path) => Output::Stdout,
        Some(path) if path.is_dir() || path.as_os_str().to_string_lossy().ends_with(std::path::is_separator) => {
            Output::Folder(path.clone())
        }
        Some(path) => {
            let named = Format::of(path);
            if build.files.contains(path) {
                return Err(format!("{} would be replaced by its own output", path.display()));
            }
            match (named, count) {
                (Some(_), 2..) => {
                    return Err(format!(
                        "{} is one file, but there are {count} to write. Choose a folder",
                        path.display()
                    ));
                }
                (None, 2..) => Output::Folder(path.clone()),
                (Some(named), _) if formats.iter().any(|f| *f != named) => {
                    return Err(format!("{} doesn't match --format {}", path.display(), formats[0].extension()));
                }
                (None, _) if formats.is_empty() => {
                    return Err(format!(
                        "can't tell what to make from the name {0}. Add --format, or use {0}/ for a folder",
                        path.display()
                    ));
                }
                _ => {
                    formats = formats.into_iter().chain(named).take(1).collect();
                    Output::File(path.clone())
                }
            }
        }
    };
    if formats.is_empty() {
        formats.push(Format::Pdf);
    }
    if matches!(output, Output::Stdout) {
        if count > 1 {
            return Err(format!("standard output can only take one file, but there are {count}"));
        }
        if std::io::stdout().is_terminal() {
            return Err("this would fill the terminal with binary data. Choose a file with --output".into());
        }
    }
    Ok((formats, output))
}

struct Builder {
    formats: Vec<Format>,
    output: Output,
    date: String,
    /// Made when first needed, as Word files don't need it.
    renderer: Option<Renderer>,
    written: HashSet<PathBuf>,
}

impl Builder {
    fn build(&mut self, file: &Path) -> Result<(), String> {
        match parse(&read(file)?, Content::open)? {
            Content::Cv(cv) => {
                if self.formats.contains(&Format::JsonResume) {
                    for title in json_resume::write(&cv).1 {
                        eprintln!("warning: {}: JSON Resume has no place for “{title}”", shown(file));
                    }
                }
                self.make(file, &cv)
            }
            Content::Letter(letter) => {
                let prompts = letter.prompts();
                if !prompts.is_empty() {
                    eprintln!("warning: {}: still has prompts to replace: {}", file.display(), prompts.join(", "));
                }
                self.make(file, &letter)
            }
        }
    }

    fn make(&mut self, file: &Path, doc: &impl Doc) -> Result<(), String> {
        for format in self.formats.clone() {
            let (data, note) = match format {
                Format::Pdf => self.pdf(doc)?,
                Format::Docx => (doc.docx(&self.date), String::new()),
                Format::JsonResume => match doc.clone().as_cv() {
                    Some(cv) => (json_resume::write(cv).0.into_bytes(), String::new()),
                    None => return Err("JSON Resume is only for CVs, and this is a letter".into()),
                },
                Format::Zip => (project::zip(doc, &self.date, &project::fonts(&doc.look().fonts())), String::new()),
            };
            let path = match &self.output {
                Output::Stdout => {
                    let written = std::io::stdout().write_all(&data);
                    return written.map_err(|e| format!("couldn't write to standard output: {e}"));
                }
                Output::File(path) => path.clone(),
                Output::Folder(folder) => folder.join(name(file, doc, format)),
                Output::Beside => file.with_file_name(name(file, doc, format)),
            };
            if path == file {
                return Err("this would be replaced by its own output. Choose another place with --output".into());
            }
            if !self.written.insert(path.clone()) {
                return Err(format!("another file here was already written to {}", path.display()));
            }
            if let Some(folder) = path.parent() {
                std::fs::create_dir_all(folder).map_err(|e| format!("couldn't create {}: {e}", folder.display()))?;
            }
            std::fs::write(&path, data).map_err(|e| format!("couldn't write {}: {e}", path.display()))?;
            eprintln!("wrote {}{note}", path.display());
        }
        Ok(())
    }

    fn pdf(&mut self, doc: &impl Doc) -> Result<(Vec<u8>, String), String> {
        let fonts = || Renderer::new(project::fonts(&Font::ALL).into_iter().map(|(_, data)| data));
        let files = doc.typst_files(&self.date);
        let files = files.iter().map(|f| (f.path.as_str(), f.text.as_str()));
        let document = self.renderer.get_or_insert_with(fonts).compile(files)?;
        let pages = document.pages().len();
        Ok((pdf(&document)?, format!(" ({pages} page{})", if pages == 1 { "" } else { "s" })))
    }
}

fn read(file: &Path) -> Result<String, String> {
    let json = if is_dash(file) {
        let mut json = String::new();
        std::io::stdin().read_to_string(&mut json).map(|_| json)
    } else {
        std::fs::read_to_string(file)
    };
    json.map_err(|e| format!("couldn't read it: {e}"))
}

/// Windows editors may add this, and JSON doesn't allow it.
const BYTE_ORDER_MARK: char = '\u{feff}';

/// `read` is [`Content::from_json`], or [`Content::open`] to allow other formats too.
fn parse(json: &str, read: fn(&str) -> Result<Content, LoadError>) -> Result<Content, String> {
    let json = json.trim_start_matches(BYTE_ORDER_MARK);
    read(json).map_err(|e| match e {
        LoadError::NotCavy if Backup::is_backup(json) => {
            "this is a backup of several documents. Open it in Cavy and save the one you want as a Cavy file".into()
        }
        LoadError::NotCavy => "this isn't a Cavy file".into(),
        LoadError::TooNew => {
            "this was made with a newer version of Cavy. Update with: cargo install cavy --locked".into()
        }
        LoadError::Damaged(e) => format!("this file is damaged ({e})"),
    })
}

/// `cv.cavy.json` becomes `cv.pdf`. Standard input is named after the person.
fn name(file: &Path, doc: &impl Doc, format: Format) -> String {
    let stem = match file.file_name() {
        Some(name) if !is_dash(file) => {
            let name = name.to_string_lossy();
            let name = name.strip_suffix(".json").unwrap_or(&name);
            name.strip_suffix(".cavy").or_else(|| name.strip_suffix(".resume")).unwrap_or(name).to_owned()
        }
        _ => doc.export_name(),
    };
    format!("{stem}.{}", format.extension())
}
