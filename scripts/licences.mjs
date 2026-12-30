// Write the licences of everything we ship, or with --check, see that the file is
// up to date and that every licence is one we allow. See licences/README.md.
import { execFileSync } from "node:child_process";
import { readFileSync, readdirSync, writeFileSync } from "node:fs";
import { dirname, join } from "node:path";

const root = new URL("..", import.meta.url).pathname;
const output = join(root, "crates/cavy-cli/THIRD-PARTY-LICENSES.txt");

// All let us ship the library inside an MIT program, if its notice comes too. Where
// there is a choice, the first here is used. Each has words that identify its text.
const ALLOWED = {
  "MIT": /Permission is hereby granted, free of charge/i,
  "MIT-0": /MIT No Attribution/i,
  "0BSD": /Permission to use, copy, modify, and\/or distribute/i,
  "Zlib": /provided .as-is., without any express or implied/i,
  "BSD-2-Clause": /Redistribution and use in source and binary forms/i,
  "BSD-3-Clause": /Redistribution and use in source and binary forms/i,
  "Unicode-3.0": /UNICODE LICENSE V3/i,
  "BSL-1.0": /Boost Software License/i,
  "Unlicense": /free and unencumbered software/i,
  "CC0-1.0": /CC0 1\.0/i,
  "Apache-2.0": /Apache License\s+Version 2\.0/i,
  "Apache-2.0 WITH LLVM-exception": /LLVM Exceptions/i,
  // Changes to these libraries would have to be published. We make none, and say where
  // to find them.
  "MPL-2.0": /Mozilla Public License,? Version 2\.0/i,
};
const order = Object.keys(ALLOWED);

// What we ship, and where it runs.
const SHIPPED = {
  "cavy-web": ["wasm32-unknown-unknown"],
  "cavy-worker": ["wasm32-unknown-unknown"],
  "cavy-speller": ["wasm32-unknown-unknown"],
  "cavy": ["x86_64-unknown-linux-musl", "aarch64-unknown-linux-musl", "aarch64-apple-darwin", "x86_64-apple-darwin", "x86_64-pc-windows-msvc"],
};

const problems = [];
const cargo = (...args) => execFileSync("cargo", args, { cwd: root, encoding: "utf8", maxBuffer: 1e9 });
const read = (path) => readFileSync(path, "utf8").replace(/^\ufeff/, "").replace(/\r\n?/g, "\n").replace(/[ \t]+$/gm, "").replace(/^\n+|\n+$/g, "");
const compare = (a, b) => (a < b ? -1 : a > b ? 1 : 0);

const metadata = JSON.parse(cargo("metadata", "--format-version", "1", "--locked"));
const known = new Map(metadata.packages.map((p) => [`${p.name} ${p.version}`, p]));
const index = JSON.parse(read(join(root, "licences/index.json")));

const shipped = new Set();
for (const [name, targets] of Object.entries(SHIPPED)) {
  const tree = cargo("tree", "--locked", "-p", name, "-e", "normal", "--prefix", "none", "-f", "{p}", ...targets.flatMap((t) => ["--target", t]));
  for (const line of tree.split("\n").filter(Boolean)) {
    const [crate, version] = line.split(" ");
    shipped.add(`${crate} ${version.slice(1)}`);
  }
}
const packages = [...shipped].map((id) => known.get(id)).filter((p) => !metadata.workspace_members.includes(p.id));
packages.sort((a, b) => compare(a.name, b.name) || compare(a.version, b.version));

// The ways to meet an expression such as "(MIT OR Apache-2.0) AND Unicode-3.0", each a
// list of licences.
function choices(expression) {
  const tokens = expression.replaceAll("/", " OR ").match(/\(|\)|[^\s()]+/g) ?? [];
  const any = () => {
    let found = all();
    while (tokens[0] === "OR") found = (tokens.shift(), found.concat(all()));
    return found;
  };
  const all = () => {
    let found = one();
    while (tokens[0] === "AND") {
      tokens.shift();
      const next = one();
      found = found.flatMap((a) => next.map((b) => [...new Set([...a, ...b])]));
    }
    return found;
  };
  const one = () => {
    const token = tokens.shift();
    if (token === "(") {
      const found = any();
      tokens.shift();
      return found;
    }
    return [[tokens[0] === "WITH" ? `${token} ${tokens.shift()} ${tokens.shift()}` : token]];
  };
  return any();
}

// Files that look like licences or notices, but not those of tests and examples.
function notices(folder, below = "") {
  return readdirSync(join(folder, below), { withFileTypes: true }).flatMap((entry) => {
    const path = join(below, entry.name);
    if (entry.isDirectory()) return /^(\..*|tests?|examples?|benche?s?|fuzz|docs?|src|target)$/.test(entry.name) ? [] : notices(folder, path);
    return /(^|[_-])(un)?licen[cs]e|^copying|^copyright|^notice/i.test(entry.name) && !/\.(rs|html|json|toml|py|sh)$/i.test(entry.name) ? [path] : [];
  }).sort(compare);
}

const rows = [];
const texts = new Map(); // text -> the packages it is for
const add = (text, id) => texts.set(text, [...(texts.get(text) ?? []), id]);
const used = new Set();

for (const p of packages) {
  const id = `${p.name} ${p.version}`;
  const options = choices(p.license ?? "").filter((o) => o.every((l) => ALLOWED[l]));
  if (!options.length) {
    problems.push(`${id}: the licence "${p.license ?? "none"}" isn't allowed`);
    continue;
  }
  const folder = dirname(p.manifest_path);
  const files = notices(folder).map((path) => ({ path, text: read(join(folder, path)) })).filter((f) => f.text);
  const own = files.filter((f) => dirname(f.path) === "." && !/^notice/i.test(f.path));
  const key = p.name in index.crates ? p.name : p.repository in index.repositories ? p.repository : null;
  const stored = index.crates[p.name] ?? index.repositories[p.repository];

  // Prefer a licence whose text is in the package, then the order above.
  const has = (l) => own.some((f) => ALLOWED[l].test(f.text));
  const missing = (o) => o.filter((l) => !has(l)).length;
  const rank = (o) => Math.max(...o.map((l) => order.indexOf(l)));
  options.sort((a, b) => missing(a) - missing(b) || rank(a) - rank(b));
  const chosen = options[0];

  if (!missing(chosen)) {
    // Not the texts of licences we didn't choose, but keep anything unrecognised.
    const wanted = (f) => chosen.some((l) => ALLOWED[l].test(f.text)) || !order.some((l) => ALLOWED[l].test(f.text));
    own.filter(wanted).forEach((f) => add(f.text, id));
  } else if (stored) {
    used.add(key);
    add(stored === "MIT" ? mit(p) : read(join(root, "licences", stored)), id);
  } else if (own.length) {
    // Written in a way we don't recognise, so keep it all.
    own.forEach((f) => add(f.text, id));
  } else if (options.some((o) => o.join() === "Apache-2.0")) {
    // This one is the same for everyone, with no names to include.
    chosen.splice(0, chosen.length, "Apache-2.0");
    add(read(join(root, "licences/Apache-2.0.txt")), id);
  } else {
    problems.push(`${id}: no licence file (${p.license}). Add it to licences/index.json, from ${p.repository}`);
  }
  // Notices, and licences of data in folders below.
  files.filter((f) => !own.includes(f)).forEach((f) => add(f.text, `${id} (${f.path})`));
  rows.push(`${id}  ${chosen.join(" and ")}  ${p.repository ?? `https://crates.io/crates/${p.name}`}`);
}

function mit(p) {
  if (!p.authors.length) problems.push(`${p.name}: no authors to name in the licence`);
  const text = read(join(root, "licences/leptos.txt"));
  return text.replace(/^Copyright .*$/m, `Copyright (c) ${p.authors.join(", ")}`);
}

// Typst's own fonts have other licences, one of them the GPL.
const assets = metadata.resolve.nodes.find((n) => /typst-assets/.test(n.id));
if (assets?.features.includes("fonts")) problems.push("typst-assets: its fonts are now included, so their licences need checking");

const extras = index.extras.map((e) => {
  const versions = packages.filter((p) => p.name === e.crate).map((p) => p.version);
  if (e.crate && versions.join() !== e.version) {
    problems.push(`${e.crate}: is now ${versions.join(", ") || "gone"}, but licences/index.json has the notices of ${e.version}`);
  }
  let text = e.file ? read(join(root, "licences", e.file)) : "";
  // Only the marks that fold parts away on GitHub.
  if (e.file?.endsWith(".md")) text = text.replace(/^<\/?details>\n?/gm, "").replace(/<summary>(.*)<\/summary>/g, "From $1:");
  return { ...e, text };
});
for (const key of [...Object.keys(index.crates), ...Object.keys(index.repositories)]) {
  if (!used.has(key)) problems.push(`${key}: no longer needed in licences/index.json`);
}

const line = "=".repeat(80);
const wrap = (text) => text.replace(/(?![^\n]{1,88}$)([^\n]{1,88})\s/g, "$1\n");
const heading = (text) => `${line}\n${text}\n${line}`;
const parts = [
  heading("OPEN SOURCE LICENCES"),
  wrap("Cavy is free and open source, and built from the work of many other people. This lists what is in the website and in the cavy command, with the licences. Your own CVs and letters are yours. None of this applies to them."),
  "Parts:\n\n1. Cavy\n2. Fonts, data and other parts\n3. Libraries\n4. Licences of the libraries",
  heading("1. CAVY"),
  `https://github.com/craftwork4498/cavy\n\n${read(join(root, "LICENSE"))}`,
  heading("2. FONTS, DATA AND OTHER PARTS"),
  ...extras.map((e) => [`--- ${e.title} ---`, e.about && wrap(e.about), e.text].filter(Boolean).join("\n\n")),
  heading("3. LIBRARIES"),
  wrap("Each with the licence we use it under. A few only help to build the others. None has been changed, and the address beside each, or https://crates.io, has its source code."),
  rows.join("\n"),
  heading("4. LICENCES OF THE LIBRARIES"),
  wrap("Typst's own fonts (Libertinus, New Computer Modern and DejaVu) are mentioned in one of its notices, but are not included in Cavy."),
  ...[...texts].map(([text, ids]) => `--- ${wrap(ids.join(", "))} ---\n\n${text}`),
];
const result = parts.join("\n\n") + "\n";

if (process.argv.includes("--check")) {
  let current = "";
  try {
    current = readFileSync(output, "utf8").replace(/\r\n/g, "\n");
  } catch {}
  if (!problems.length && current !== result) problems.push("THIRD-PARTY-LICENSES.txt is out of date. Run: mise run licences");
} else if (!problems.length) {
  writeFileSync(output, result);
  console.log(`${packages.length} libraries, ${texts.size} texts, ${Math.round(result.length / 1000)} kB`);
}
if (problems.length) {
  console.error(problems.map((p) => `error: ${p}`).join("\n") + "\nSee licences/README.md");
  process.exit(1);
}
