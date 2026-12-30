//! The small Markdown subset allowed in descriptions, and Typst escaping.
//!
//! Users may write `**bold**`, `*italic*` and `[text](https://...)`. All other
//! text is literal, whatever it would mean to Typst.

#[derive(Clone, Debug, PartialEq)]
pub enum Inline {
    Text(String),
    Strong(Vec<Inline>),
    Emph(Vec<Inline>),
    Link(String, Vec<Inline>),
}

pub fn parse(text: &str) -> Vec<Inline> {
    parse_with(text, ALL, 0, &mut vec![])
}

/// The text as it appears, without the marks: each character, and where it is in
/// `text`.
pub fn plain(text: &str) -> Vec<(usize, char)> {
    let mut at = vec![];
    parse_with(text, ALL, 0, &mut at);
    at.into_iter().map(|i| (i, text[i..].chars().next().expect("starts a character"))).collect()
}

/// What may still be opened here. Nothing nests inside itself, which also
/// limits the depth of recursion on hostile input.
#[derive(Clone, Copy)]
struct Allowed {
    strong: bool,
    emph: bool,
    link: bool,
}

const ALL: Allowed = Allowed { strong: true, emph: true, link: true };

/// `base` is where `text` starts in the whole. Adds the place of each character that
/// ends up as text to `at`, in order.
fn parse_with(text: &str, ok: Allowed, base: usize, at: &mut Vec<usize>) -> Vec<Inline> {
    let mut out = Vec::new();
    let mut plain = String::new();
    let mut rest = text;
    // Once a delimiter has no closing partner, later ones don't either. Without
    // this, a long run of openers would take quadratic time.
    let (mut strong, mut emph) = (ok.strong, ok.emph);
    while let Some(c) = rest.chars().next() {
        let here = base + text.len() - rest.len();
        if c == '\\' && rest[1..].starts_with(['*', '[']) {
            plain.push_str(&rest[1..2]);
            at.push(here + 1);
            rest = &rest[2..];
            continue;
        }
        let mut found = None;
        if rest.starts_with("**") {
            if strong {
                match closing(&rest[2..], "**") {
                    Some(end) => {
                        let inner = parse_with(&rest[2..2 + end], Allowed { strong: false, ..ok }, here + 2, at);
                        found = Some((Inline::Strong(inner), end + 4));
                    }
                    None => strong = false,
                }
            }
            if found.is_none() {
                plain.push_str("**");
                at.extend([here, here + 1]);
                rest = &rest[2..];
                continue;
            }
        } else if c == '*' && emph {
            match closing(&rest[1..], "*") {
                Some(end) => {
                    let inner = parse_with(&rest[1..1 + end], Allowed { emph: false, ..ok }, here + 1, at);
                    found = Some((Inline::Emph(inner), end + 2));
                }
                None => emph = false,
            }
        } else if c == '[' && ok.link {
            found = link(rest).map(|(label, url, len)| {
                (Inline::Link(url.into(), parse_with(label, Allowed { link: false, ..ok }, here + 1, at)), len)
            });
        }
        match found {
            Some((node, len)) => {
                if !plain.is_empty() {
                    out.push(Inline::Text(std::mem::take(&mut plain)));
                }
                out.push(node);
                rest = &rest[len..];
            }
            None => {
                plain.push(c);
                at.push(here);
                rest = &rest[c.len_utf8()..];
            }
        }
    }
    if !plain.is_empty() {
        out.push(Inline::Text(plain));
    }
    out
}

/// Split `[label](url)` at the start of `s` into its label, URL and total
/// length. Both parts have a maximum length, so that many unfinished links
/// can't take quadratic time.
fn link(s: &str) -> Option<(&str, &str, usize)> {
    const MAX: usize = 2000;
    let within = |from: usize| &s.as_bytes()[from..s.len().min(from + MAX)];
    let mid = within(0).windows(2).position(|w| w == b"](").filter(|&mid| mid > 1)?;
    // Two pairs of brackets, of which only the second may be a link: `[a], [b](url)`.
    let mut depth = 0;
    let crosses = |b: &u8| {
        depth += i32::from(*b == b'[') - i32::from(*b == b']');
        depth < 0
    };
    if s.as_bytes()[1..mid].iter().any(crosses) {
        return None;
    }
    let start = mid + 2;
    let end = start + within(start).iter().position(|b| matches!(b, b')' | b' ' | b'\n'))?;
    let url = &s[start..end];
    (s.as_bytes()[end] == b')' && is_safe_url(url)).then_some((&s[1..mid], url, end + 1))
}

/// Where `mark` closes, if text opened before `s` is non-empty and hugs its
/// delimiters, so that `2 * 3 * 4` stays as typed.
fn closing(s: &str, mark: &str) -> Option<usize> {
    if s.starts_with(char::is_whitespace) || s.is_empty() {
        return None;
    }
    let bytes = s.as_bytes();
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'\\' {
            i += 2;
            continue;
        }
        if bytes[i] == b'*' {
            let run = bytes[i..].iter().take_while(|&&b| b == b'*').count();
            let fits = if mark == "**" { run >= 2 } else { run != 2 };
            if fits && i > 0 && !bytes[i - 1].is_ascii_whitespace() {
                // In `***`, the inner emphasis closes first.
                return Some(if mark == "**" { i + run - 2 } else { i });
            }
            i += run;
            continue;
        }
        i += 1;
    }
    None
}

fn is_safe_url(url: &str) -> bool {
    let lower = url.to_ascii_lowercase();
    ["https://", "http://", "mailto:"].iter().any(|p| lower.starts_with(p) && lower.len() > p.len())
        && !url.chars().any(char::is_control)
}

/// Turn user text into Typst markup on one line.
pub fn to_typst(text: &str) -> String {
    let mut out = String::new();
    write(&parse(&one_line(text)), &mut out, None);
    out
}

/// `next` is the first character after these nodes, which decides whether the
/// short forms `*bold*` and `_italic_` are safe: Typst ignores them mid-word.
fn write(nodes: &[Inline], out: &mut String, next: Option<char>) {
    for (i, node) in nodes.iter().enumerate() {
        let next = nodes.get(i + 1).map_or(next, first_char);
        match node {
            Inline::Text(t) => escape_into(t, out),
            Inline::Strong(inner) => write_marked('*', "#strong", inner, out, next),
            Inline::Emph(inner) => write_marked('_', "#emph", inner, out, next),
            Inline::Link(url, inner) => {
                out.push_str("#link(");
                out.push_str(&string(url));
                out.push_str(")[");
                write(inner, out, None);
                out.push(']');
                end_call(out, next);
            }
        }
    }
}

fn write_marked(mark: char, call: &str, inner: &[Inline], out: &mut String, next: Option<char>) {
    let prev = out.chars().next_back();
    let in_word = prev.is_some_and(char::is_alphanumeric) || next.is_some_and(char::is_alphanumeric);
    if in_word || prev == Some(mark) {
        out.push_str(call);
        out.push('[');
        write(inner, out, None);
        out.push(']');
        end_call(out, next);
    } else {
        out.push(mark);
        write(inner, out, Some(mark));
        out.push(mark);
    }
}

/// Stop Typst reading the following text as part of the call.
fn end_call(out: &mut String, next: Option<char>) {
    if next.is_some_and(|c| matches!(c, '(' | '[' | '.' | ';')) {
        out.push(';');
    }
}

fn first_char(node: &Inline) -> Option<char> {
    match node {
        Inline::Text(t) => t.chars().next(),
        Inline::Strong(n) | Inline::Emph(n) | Inline::Link(_, n) => n.first().and_then(first_char),
    }
}

/// Escape literal text. Quotes are left for Typst to make curly; everything
/// else appears as typed.
fn escape_into(text: &str, out: &mut String) {
    let mut chars = text.chars().peekable();
    while let Some(c) = chars.next() {
        let next = chars.peek().copied();
        let prev = out.chars().next_back();
        let at_start = prev.is_none_or(|p| p.is_whitespace() || p == '[');
        let special = match c {
            '\\' | '#' | '$' | '*' | '_' | '`' | '<' | '>' | '@' | '[' | ']' | '~' => true,
            // Comments and, after a colon, automatic links.
            '/' => at_start || matches!(next, Some('/' | '*')) || prev == Some('/'),
            // Lists and headings at the start; dashes, soft hyphens and minus signs elsewhere.
            '-' => {
                let minus = next.is_some_and(|c| c.is_numeric()) && !prev.is_some_and(char::is_alphanumeric);
                at_start || minus || matches!(next, Some('-' | '?')) || prev == Some('-')
            }
            '=' | '+' => at_start,
            // Ellipses and numbered lists.
            '.' => next == Some('.') || prev == Some('.') || prev.is_some_and(|p| p.is_ascii_digit()),
            _ => false,
        };
        if special {
            out.push('\\');
        }
        out.push(c);
    }
}

/// A Typst string literal.
pub fn string(text: &str) -> String {
    let mut out = String::from("\"");
    for c in one_line(text).chars() {
        if matches!(c, '"' | '\\') {
            out.push('\\');
        }
        out.push(c);
    }
    out.push('"');
    out
}

/// Collapse all whitespace, including line breaks, and drop control characters.
pub fn one_line(text: &str) -> String {
    let words: Vec<String> = text.split_whitespace().map(|w| w.chars().filter(|c| !c.is_control()).collect()).collect();
    words.join(" ").trim().to_owned()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn formatting() {
        for (input, typst) in [
            ("**S. Taylor**, J. Doe", "*S. Taylor*, J. Doe"),
            ("an *open* book", "an _open_ book"),
            ("***both***", "*_both_*"),
            ("**a *b* c**", "*a _b_ c*"),
            ("un**bold**ed", "un#strong[bold]ed"),
            ("*x*.y", "_x_.y"),
            ("a*x*.y", "a#emph[x];.y"),
            ("[site](https://example.com/a_b)(x)", "#link(\"https://example.com/a_b\")[site];(x)"),
            ("[a], [b](https://c.d)", "\\[a\\], #link(\"https://c.d\")[b]"),
            ("[see [1]](https://c.d)", "#link(\"https://c.d\")[see \\[1\\]]"),
            ("line one\n  line two", "line one line two"),
        ] {
            assert_eq!(to_typst(input), typst, "{input}");
        }
    }

    #[test]
    fn everything_else_is_literal() {
        for (input, typst) in [
            ("C# for $5 at a_b", "C\\# for \\$5 at a\\_b"),
            ("2 * 3 * 4", "2 \\* 3 \\* 4"),
            ("- not a list", "\\- not a list"),
            ("2019. A year", "2019\\. A year"),
            ("https://x.org // no", "https:\\/\\/x.org \\/\\/ no"),
            ("#panic(\"x\")", "\\#panic(\"x\")"),
            ("[x](javascript:alert(1))", "\\[x\\](javascript:alert(1))"),
            ("**open", "\\*\\*open"),
            ("a \\* b", "a \\* b"),
            ("end\\", "end\\\\"),
        ] {
            assert_eq!(to_typst(input), typst, "{input}");
        }
    }

    #[test]
    fn plain_text() {
        let text = "é **a *b* c** [d **e**](https://f.g) \\*h **i";
        let plain = plain(text);
        assert_eq!(plain.iter().map(|(_, c)| c).collect::<String>(), "é a b c d e *h **i");
        assert!(plain.iter().all(|(i, c)| text[*i..].starts_with(*c)));
        assert!(plain.is_sorted_by(|a, b| a.0 < b.0));
    }

    #[test]
    fn strings() {
        assert_eq!(string("a \"b\" \\ c\nd"), r#""a \"b\" \\ c d""#);
    }

    #[test]
    fn hostile_input_is_fast() {
        for unit in ["*", "**a", "*a ", "[", "[a](", "\\", "***a", "[a](x ", "[*a"] {
            to_typst(&unit.repeat(50_000));
        }
    }
}
