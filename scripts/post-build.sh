#!/usr/bin/env bash
# Run by trunk after each build, from crates/cavy-web. Adds to the site:
#   engine-<hash>.wasm  the Typst compiler, loaded by worker.js
#   share/index.html    the same app, for share links on a static host
#   licences.html       the licences of what we include
set -euo pipefail
out=${TRUNK_STAGING_DIR:?run by trunk}

# Always optimised: an unoptimised Typst is too slow and large to use, and
# cargo only rebuilds it when it changes.
# Its own target directory avoids waiting for other cargo commands.
# CI sets CAVY_ENGINE to a file kept between runs, used if it is there.
engine=${CAVY_ENGINE:-}
if [[ ! -s $engine ]]; then
	target=../../target/engine
	cargo build --quiet -p cavy-worker --profile wasm-release --target wasm32-unknown-unknown --target-dir "$target"
	built=$target/wasm32-unknown-unknown/wasm-release/cavy_worker.wasm
	if [[ -n $engine ]]; then cp "$built" "$engine"; else engine=$built; fi
fi

hash=$(sha256sum "$engine" | cut -c1-16)
cp "$engine" "$out/engine-$hash.wasm"

# The page needs the name, and the size to show progress: browsers don't
# reveal the unpacked size of a compressed download.
sed -i "s|name=\"cavy-engine\" content=\"[^\"]*\"|name=\"cavy-engine\" content=\"engine-$hash.wasm $(stat -c %s "$engine")\"|" "$out/index.html"
grep -q "engine-$hash.wasm" "$out/index.html"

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
grep -q 'Noto Sans' "$out/licences.html"
