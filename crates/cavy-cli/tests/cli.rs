//! Runs the program as people do.

use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use cavy_core::letter::Letter;
use cavy_core::{Backup, Cv, Doc};

/// An empty folder with a CV and an unfinished letter in it.
fn folder(name: &str) -> PathBuf {
    let dir = Path::new(env!("CARGO_TARGET_TMPDIR")).join(name);
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("cv.cavy.json"), Cv::example().to_json_pretty()).unwrap();
    std::fs::write(dir.join("letter.cavy.json"), Letter::starter().to_json_pretty()).unwrap();
    dir
}

/// The exit code, standard output and standard error.
fn cavy(dir: &Path, args: &str, input: &str) -> (i32, Vec<u8>, String) {
    let mut child = Command::new(env!("CARGO_BIN_EXE_cavy"))
        .args(args.split_whitespace())
        .current_dir(dir)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    // It may stop before reading this.
    let _ = child.stdin.take().unwrap().write_all(input.as_bytes());
    let out = child.wait_with_output().unwrap();
    (out.status.code().unwrap(), out.stdout, String::from_utf8(out.stderr).unwrap())
}

fn files(dir: &Path) -> Vec<String> {
    let mut names: Vec<_> =
        std::fs::read_dir(dir).unwrap().map(|f| f.unwrap().file_name().into_string().unwrap()).collect();
    names.sort();
    names
}

#[test]
fn makes_a_pdf_beside_the_file() {
    let dir = folder("beside");
    let (code, out, err) = cavy(&dir, "build cv.cavy.json", "");
    assert_eq!((code, out.as_slice(), err.as_str()), (0, &b""[..], "wrote cv.pdf (1 page)\n"));
    let first = std::fs::read(dir.join("cv.pdf")).unwrap();
    assert!(first.starts_with(b"%PDF"));
    // The same input gives the same file.
    cavy(&dir, "build cv.cavy.json", "");
    assert_eq!(std::fs::read(dir.join("cv.pdf")).unwrap(), first);
}

#[test]
fn makes_every_format_in_a_folder() {
    let dir = folder("formats");
    let (code, _, err) = cavy(&dir, "build cv.cavy.json letter.cavy.json -f pdf,docx,zip,pdf -o out/new", "");
    assert_eq!(code, 0, "{err}");
    assert_eq!(files(&dir.join("out/new")), ["cv.docx", "cv.pdf", "cv.zip", "letter.docx", "letter.pdf", "letter.zip"]);
    assert_eq!(std::fs::read(dir.join("out/new/cv.docx")).unwrap(), Cv::example().docx(""));
    // One warning, not one for each format.
    assert_eq!(err.matches("still has prompts").count(), 1);
}

#[test]
fn chooses_the_format_from_the_name() {
    let dir = folder("name");
    let (code, _, err) = cavy(&dir, "build cv.cavy.json -o My.DOCX", "");
    assert_eq!(code, 0, "{err}");
    assert!(std::fs::read(dir.join("My.DOCX")).unwrap().starts_with(b"PK"));
}

#[test]
fn dates_letters() {
    let dir = folder("date");
    let docx = |date: &str| Letter::starter().docx(date);
    cavy(&dir, "build letter.cavy.json -o letter.docx --date Someday", "");
    assert_eq!(std::fs::read(dir.join("letter.docx")).unwrap(), docx("Someday"));
    cavy(&dir, "build letter.cavy.json -o letter.docx", "");
    let today = jiff::Zoned::now().strftime("%-d %B %Y").to_string();
    assert_eq!(std::fs::read(dir.join("letter.docx")).unwrap(), docx(&today));
}

#[test]
fn works_in_a_pipe() {
    let dir = folder("pipe");
    // With the mark that some Windows editors add.
    let json = format!("\u{feff}{}", Cv::example().to_json_pretty());
    let (code, out, err) = cavy(&dir, "build -", &json);
    assert_eq!((code, err.as_str()), (0, ""));
    assert!(out.starts_with(b"%PDF"));
    cavy(&dir, "build - -o out/", &json);
    assert_eq!(files(&dir.join("out")), ["Sam-Taylor-CV.pdf"]);
}

#[test]
fn builds_the_rest_when_one_fails() {
    let dir = folder("rest");
    std::fs::write(dir.join("bad.json"), "hello").unwrap();
    let backup = Backup::new(Cv::example().details(), vec![]).to_json_pretty();
    std::fs::write(dir.join("backup.json"), backup).unwrap();
    std::fs::write(dir.join("new.json"), r#"{"format":"cavy","version":99}"#).unwrap();
    let (code, _, err) = cavy(&dir, "build bad.json backup.json new.json missing.json cv.cavy.json", "");
    assert_eq!(code, 1);
    for part in [
        "bad.json: this isn't",
        "backup.json: this is a backup",
        "new.json: this was made with a newer",
        "missing.json: couldn't read",
    ] {
        assert!(err.contains(part), "no {part:?} in {err}");
    }
    assert!(dir.join("cv.pdf").exists());
}

#[test]
fn refuses_what_would_lose_or_confuse() {
    let dir = folder("refuses");
    std::fs::create_dir(dir.join("other")).unwrap();
    std::fs::copy(dir.join("cv.cavy.json"), dir.join("other/cv.cavy.json")).unwrap();
    let before = files(&dir);
    for (args, want) in [
        ("cv.cavy.json -f pdf -o cv.cavy.json", "its own output"),
        ("cv.cavy.json -f docx -o cv.pdf", "doesn't match"),
        ("cv.cavy.json -f pdf,docx -o cv.pdf", "there are 2 to write"),
        ("cv.cavy.json letter.cavy.json -o cv.pdf", "there are 2 to write"),
        ("cv.cavy.json -o out", "can't tell what to make"),
        ("cv.cavy.json -f pdf,docx -o -", "only take one"),
        ("- -", "only be read once"),
        ("- cv.cavy.json", "no name"),
    ] {
        let (code, out, err) = cavy(&dir, &format!("build {args}"), "");
        assert_eq!((code, out.len()), (2, 0), "{args}: {err}");
        assert!(err.contains(want), "{args}: {err}");
    }
    assert_eq!(files(&dir), before);
    let (code, _, err) = cavy(&dir, "build cv.cavy.json other/cv.cavy.json -o out/", "");
    assert_eq!(code, 1);
    assert!(err.contains("already written"), "{err}");
}

#[test]
fn shows_licences() {
    for command in ["licenses", "licences"] {
        let (code, out, err) = cavy(Path::new("."), command, "");
        assert_eq!((code, err.as_str()), (0, ""));
        let text = String::from_utf8(out).unwrap();
        for part in ["craftwork4498", "SIL OPEN FONT LICENSE", "citationstyles.org", "Apache License", "typst 0."] {
            assert!(text.contains(part), "{part} is missing");
        }
    }
}
