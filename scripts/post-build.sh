#!/usr/bin/env bash
# Run by trunk after each build, from crates/cavy-web. Adds to the site:
#   engine-<hash>.wasm  the Typst compiler, loaded by worker.js
#   speller-<hash>.wasm the spelling checker, loaded by worker.js when asked for
#   share/index.html    the same app, for share links on a static host
#   licences.html       the licences of what we include
#   sw.js               keeps the site's files for use offline (released pages only)
set -euo pipefail
out=${TRUNK_STAGING_DIR:?run by trunk}

# Build a wasm module, unless the file in $3 is there, and add it to the site.
#   add <name> <crate> <kept file, or nothing>
# Always optimised: an unoptimised Typst is too slow and large to use, and
# cargo only rebuilds it when it changes.
# Their own target directories avoid waiting for other cargo commands, and building
# everything again when the flags differ.
add() {
	local name=$1 crate=$2 file=$3 target=../../target/$1 built hash
	if [[ ! -s $file ]]; then
		cargo build --quiet -p "$crate" --profile wasm-release --target wasm32-unknown-unknown --target-dir "$target"
		built=$target/wasm32-unknown-unknown/wasm-release/${crate//-/_}.wasm
		if [[ -n $file ]]; then cp "$built" "$file"; else file=$built; fi
	fi
	hash=$(sha256sum "$file" | cut -c1-16)
	cp "$file" "$out/$name-$hash.wasm"
	# The page needs the name, and the size to show progress: browsers don't
	# reveal the unpacked size of a compressed download.
	sed -i "s|name=\"cavy-$name\" content=\"[^\"]*\"|name=\"cavy-$name\" content=\"$name-$hash.wasm $(stat -c %s "$file")\"|" "$out/index.html"
	grep -q "$name-$hash.wasm" "$out/index.html"
}

# CI sets these to files that it keeps between runs.
add engine cavy-worker "${CAVY_ENGINE:-}"
# The flag is explained in crates/cavy-speller/src/lib.rs.
RUSTFLAGS='--cfg getrandom_backend="custom"' add speller cavy-speller "${CAVY_SPELLER:-}"

# Allow only our own files, and only the one inline script that trunk adds. A
# meta tag because GitHub Pages can't send headers. Not while developing, as
# trunk's reload script changes. The fonts are data for Typst, not web fonts.
if [[ ${TRUNK_PROFILE:-} == release ]]; then
	script=$(node -e '
		const html = require("fs").readFileSync(process.argv[1], "utf8");
		const inline = [...html.matchAll(/<script type="module">([^]*?)<\/script>/g)];
		if (inline.length !== 1) throw new Error(`expected 1 inline script, found ${inline.length}`);
		console.log(require("crypto").createHash("sha256").update(inline[0][1]).digest("base64"));
	' "$out/index.html")
	policy="default-src 'none'; script-src 'self' 'wasm-unsafe-eval' 'sha256-$script'; style-src 'self'; img-src 'self' blob:; connect-src 'self'; worker-src 'self'; base-uri 'self'; form-action 'none'"
	sed -i "s|<meta charset=\"utf-8\" />|&\n    <meta http-equiv=\"Content-Security-Policy\" content=\"$policy\" />|" "$out/index.html"
	grep -q "sha256-$script" "$out/index.html"
fi

mkdir -p "$out/share"
sed 's|<head>|<head><base href="../" />|' "$out/index.html" > "$out/share/index.html"
grep -q '<base href="../" />' "$out/share/index.html"

# A page rather than the text file, which phones would show in tiny letters.
{
	cat <<-'HTML'
		<!doctype html>
		<html lang="en-GB">
		<head>
		<meta charset="utf-8" />
		<meta http-equiv="Content-Security-Policy" content="default-src 'none'; style-src 'unsafe-inline'; img-src 'self'" />
		<meta name="viewport" content="width=device-width, initial-scale=1" />
		<meta name="color-scheme" content="light dark" />
		<title>Open source licences: Cavy</title>
		<link rel="icon" type="image/svg+xml" href="assets/logo.svg" />
		<style>
		main { max-width: 90ch; margin: 0 auto; padding: 16px; font: 16px/1.5 system-ui, sans-serif; }
		pre { font: 13px/1.5 ui-monospace, monospace; white-space: pre-wrap; overflow-wrap: anywhere; }
		</style>
		</head>
		<body>
		<main>
		<p><a href="./">Back to Cavy</a></p>
		<h1>Open source licences</h1>
		<pre>
	HTML
	# Without the title, which is above.
	sed -e '1,/^OPEN SOURCE/d' -e 's/&/\&amp;/g; s/</\&lt;/g; s/>/\&gt;/g' ../cavy-cli/THIRD-PARTY-LICENSES.txt | sed '1,2d'
	printf '</pre>\n</main>\n</body>\n</html>\n'
} > "$out/licences.html"
grep -q 'Carlito' "$out/licences.html"

# Last, as it lists the finished files. Not while developing, where old copies would confuse.
if [[ ${TRUNK_PROFILE:-} == release ]]; then
	sed -i 's|name="cavy-offline" content=""|name="cavy-offline" content="sw.js"|' "$out/index.html" "$out/share/index.html"
	node - "$out" sw.js <<-'JS'
		const fs = require("fs");
		const { join } = require("path");
		const [out, template] = process.argv.slice(2);
		const names = fs.readdirSync(out, { recursive: true, withFileTypes: true })
			.filter((f) => f.isFile() && !f.name.startsWith(".") && f.name !== "sw.js" && !/^OFL.*txt$/.test(f.name))
			.map((f) => join(f.parentPath, f.name).slice(out.length + 1).replaceAll("\\", "/"))
			.sort();
		const hash = require("crypto").createHash("sha256").update(fs.readFileSync(template));
		for (const name of names) hash.update(name).update(fs.readFileSync(join(out, name)));
		const extra = (name) => name.startsWith("speller-") || (name.startsWith("fonts/") && !name.includes("Carlito"));
		const page = (name) => name.replace(/^index\.html$/, "./").replace(/\/index\.html$/, "/");
		const values = {
			VERSION: hash.digest("hex").slice(0, 16),
			FILES: names.filter((n) => !extra(n)).map(page),
			EXTRAS: names.filter(extra),
		};
		let script = fs.readFileSync(template, "utf8");
		for (const [name, value] of Object.entries(values)) {
			const line = new RegExp(`^const ${name} = .*?;`, "m");
			if (!line.test(script)) throw new Error(`no ${name} in ${template}`);
			script = script.replace(line, `const ${name} = ${JSON.stringify(value)};`);
		}
		fs.writeFileSync(join(out, "sw.js"), script);
	JS
	grep -q 'engine-.*Carlito-Regular' "$out/sw.js"
fi
