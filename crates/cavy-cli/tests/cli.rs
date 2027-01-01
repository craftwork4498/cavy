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
        // Not the settings of whoever is running the tests.
        .env("XDG_CONFIG_HOME", dir.join("own"))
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
fn reads_and_writes_json_resume() {
    let dir = folder("resume");
    let (code, _, err) = cavy(&dir, "build cv.cavy.json -f json-resume", "");
    assert_eq!((code, err.as_str()), (0, "wrote cv.resume.json\n"));
    let (code, _, err) = cavy(&dir, "build cv.resume.json", "");
    assert_eq!((code, err.as_str()), (0, "wrote cv.pdf (1 page)\n"));
    let (code, _, err) = cavy(&dir, "build cv.resume.json -f json-resume", "");
    assert!(code == 1 && err.contains("its own output"), "{err}");
    let (code, _, err) = cavy(&dir, "build letter.cavy.json -o letter.resume.json", "");
    assert!(code == 1 && err.contains("only for CVs"), "{err}");
    assert!(!dir.join("letter.resume.json").exists());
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

/// A folder with a CV that has two clear mistakes and one that isn't.
fn mistakes(name: &str) -> PathBuf {
    let dir = folder(name);
    // Laid out in a way that Cavy wouldn't, with a key that it doesn't know.
    let json = "{\"format\": \"cavy\", \"version\": 1, \"mine\": 7,\n  \"profile\": \"Caf\\u00e9 \\\"owner\\\", recieved teh zorblax.\"}\n";
    std::fs::write(dir.join("bad.json"), json).unwrap();
    dir
}

fn text(out: Vec<u8>) -> String {
    String::from_utf8(out).unwrap()
}

#[test]
fn checks_spelling() {
    let dir = mistakes("check");
    let (code, out, err) = cavy(&dir, "check cv.cavy.json letter.cavy.json", "");
    assert_eq!((code, text(out).as_str(), err.as_str()), (0, "Nothing looks wrong.\n", ""));

    let before = std::fs::read(dir.join("bad.json")).unwrap();
    for command in ["check", "lint"] {
        let (code, out, err) = cavy(&dir, &format!("{command} cv.cavy.json bad.json"), "");
        let out = text(out);
        assert_eq!((code, err.as_str()), (1, ""));
        for part in [
            "bad.json:2:36: spelling: Not in the dictionary [SpellCheck] [*]\n    Profile\n",
            "\n    |               ^^^^^^^^\n    = change to \"received\"",
            "bad.json:2:45: grammar: ",
            "Found 3 problems in 1 file.\n2 can be fixed with --fix.\n",
        ] {
            assert!(out.contains(part), "no {part:?} in {out}");
        }
    }
    assert_eq!(std::fs::read(dir.join("bad.json")).unwrap(), before);
}

#[test]
fn fixes_spelling_and_nothing_else() {
    let dir = mistakes("fix");
    std::fs::write(dir.join("cavy.toml"), "[check]\nwords = [\"Zorblax\"]").unwrap();
    let before = std::fs::read_to_string(dir.join("bad.json")).unwrap();
    let after = before.replace("recieved teh", "received the");

    let (code, out, err) = cavy(&dir, "check --fix -", &format!("\u{feff}{before}"));
    assert_eq!((code, text(out)), (0, format!("\u{feff}{after}")));
    assert!(err.contains("fixed standard input:2:36: \"recieved\" to \"received\""), "{err}");

    let (code, out, _) = cavy(&dir, "check --fix bad.json", "");
    assert_eq!((code, text(out).as_str()), (0, "Fixed 2 problems.\nNothing else looks wrong.\n"));
    assert_eq!(std::fs::read_to_string(dir.join("bad.json")).unwrap(), after);
}

#[test]
fn checks_for_other_programs() {
    let dir = mistakes("check-json");
    let (code, out, _) = cavy(&dir, "check bad.json --format json --ignore The", "");
    let found: serde_json::Value = serde_json::from_slice(&out).unwrap();
    assert_eq!((code, found.as_array().unwrap().len()), (1, 2));
    assert_eq!(found[0]["text"], "recieved");
    assert_eq!(found[0]["suggestions"][0], "received");
    assert_eq!((&found[0]["line"], &found[0]["fixable"]), (&2.into(), &true.into()));
    let (code, out, _) = cavy(&dir, "check bad.json -f json -i spelling,grammar", "");
    assert_eq!((code, text(out).as_str()), (0, "[]\n"));
}

#[test]
fn reads_settings() {
    let dir = mistakes("settings");
    std::fs::create_dir_all(dir.join("own/cavy")).unwrap();
    let write = |file: &str, text: &str| std::fs::write(dir.join(file), text).unwrap();
    let check = |args: &str| {
        let (code, out, err) = cavy(&dir, &format!("check bad.json -f json {args}"), "");
        if code == 2 {
            return vec![err];
        }
        let found: Vec<serde_json::Value> = serde_json::from_slice(&out).unwrap();
        found.iter().map(|f| f["text"].as_str().unwrap().to_owned()).collect()
    };
    write("own/cavy/config.toml", "[check]\nwords = ['zorblax']\nenglish = 'american'");
    assert_eq!(check(""), ["recieved", "teh"]);
    // Lists add up.
    write("cavy.toml", "# Ours\n[check]\nwords = ['Recieved']\nenglish = 'british'");
    assert_eq!(check(""), ["teh"]);
    write("cavy.toml", "[check]\nignore = ['grammar']");
    assert_eq!(check(""), ["recieved"]);
    assert_eq!(check("-i spelling"), [""; 0]);
    // One given by name is used alone.
    write("other.toml", "");
    assert_eq!(check("-c other.toml"), ["recieved", "teh", "zorblax"]);

    // The nearest choice of English wins.
    write("us.json", r#"{"format":"cavy","version":1,"profile":"Worked in the city center."}"#);
    let count = |args: &str| cavy(&dir, &format!("check us.json {args}"), "").0;
    assert_eq!(count(""), 0);
    write("cavy.toml", "[check]\nenglish = 'british'");
    assert_eq!((count(""), count("-e american")), (1, 0));

    for (text, want) in
        [("[check]\nword = []", "word"), ("[check", "cavy.toml"), ("[check]\nenglish = 'x'", "one of british")]
    {
        write("cavy.toml", text);
        let said = check("");
        assert!(said[0].contains("cavy.toml") && said[0].contains(want), "{said:?}");
    }
    // Building doesn't need them.
    assert_eq!(cavy(&dir, "build cv.cavy.json", "").0, 0);
}

#[test]
fn explains_what_it_cannot_check() {
    let dir = mistakes("check-errors");
    let (code, out, err) = cavy(&dir, "check missing.json bad.json", "");
    assert_eq!(code, 2);
    assert!(err.contains("missing.json: couldn't read") && text(out).contains("Found 3 problems"), "{err}");
    for (args, want) in [
        ("- -", "only be read once"),
        ("- --fix -f json", "can't be used"),
        ("bad.json -i Nonsense", "no rule called Nonsense"),
        ("bad.json -c missing.toml", "couldn't find missing.toml"),
        ("bad.json -e klingon", "british"),
    ] {
        let (code, out, err) = cavy(&dir, &format!("check {args}"), "");
        assert_eq!((code, out.len()), (2, 0), "{args}: {err}");
        assert!(err.contains(want), "{args}: {err}");
    }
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
