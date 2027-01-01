// Browser checks of the built site in dist/, or $DIST. Run with `mise run e2e`.
// For one browser and some tests: `BROWSER=webkit node run.mjs share`.
// Screenshots go to e2e/shots/.
import assert from "node:assert/strict";
import { AsyncLocalStorage } from "node:async_hooks";
import { execFileSync } from "node:child_process";
import { createDecipheriv, pbkdf2Sync } from "node:crypto";
import { createReadStream, existsSync, mkdirSync, mkdtempSync, readFileSync, rmSync, statSync, writeFileSync } from "node:fs";
import { createServer } from "node:http";
import { createRequire } from "node:module";
import { tmpdir } from "node:os";
import { join, normalize, resolve } from "node:path";
import { inflateRawSync } from "node:zlib";
import * as playwright from "playwright";

const root = new URL("..", import.meta.url).pathname;
const shots = join(root, "e2e/shots");
const dist = resolve(process.env.DIST || join(root, "dist"));
const temp = mkdtempSync(join(tmpdir(), "cavy-e2e-"));
mkdirSync(shots, { recursive: true });

// Serve under a sub-path, like GitHub Pages, and record what is asked for.
const types = { html: "text/html", js: "text/javascript", wasm: "application/wasm", css: "text/css", svg: "image/svg+xml", ttf: "font/ttf" };
const requests = [];
let cutShort = false;
const handler = (req, res) => {
  requests.push(req.url);
  let path = new URL(req.url, "http://x").pathname;
  if (path.endsWith("/")) path += "index.html";
  const file = join(dist, normalize(path.replace(/^\/cavy\//, "/")));
  if (!path.startsWith("/cavy/") || !existsSync(file) || !statSync(file).isFile()) return res.writeHead(404).end();
  res.writeHead(200, { "Content-Type": types[file.split(".").pop()] ?? "application/octet-stream" });
  if (file.includes("engine-") && !cutShort) {
    // Drop the first download halfway, which the app must recover from.
    cutShort = true;
    return res.write(readFileSync(file).subarray(0, 5e6), () => res.destroy());
  }
  createReadStream(file).pipe(res);
};
const server = createServer(handler);
await new Promise((done) => server.listen(0, "127.0.0.1", done));
const site = `http://127.0.0.1:${server.address().port}/cavy/`;

const engine = process.env.BROWSER || "firefox";
const browser = await playwright[engine].launch();
const problems = [];
// Reloading cancels downloads, which Firefox reports as an error. The others
// are about the download we cut short.
const expected = [/NS_BINDING_ABORTED/, /Connection terminated unexpectedly/, /Error in input stream/, /ERR_INCOMPLETE_CHUNKED_ENCODING/];
let failed = 0;

// The browser contexts of the running test.
const opened = new AsyncLocalStorage();

async function open(options = {}, url = site) {
  const context = await browser.newContext({ viewport: { width: 1400, height: 900 }, colorScheme: "dark", acceptDownloads: true, serviceWorkers: "block", ...options });
  opened.getStore().push(context);
  const page = await context.newPage();
  // Generous, as the tests share the processor and CI machines are slow.
  page.setDefaultTimeout(30000);
  const report = (text) => problems.push(text);
  page.on("pageerror", (e) => report(String(e)));
  page.on("console", (m) => m.type() === "error" && report(m.text()));
  await page.goto(url);
  return page;
}

const choose = async (page, name) => {
  await page.locator(".choices").getByRole("button", { name }).click();
  // The others open the editor straight away.
  if (!/file/.test(name)) await page.locator("main.editor").waitFor();
};
const rendered = (page) => page.locator(".page").first().waitFor();
const saved = (page) => page.evaluate(() => JSON.parse(localStorage.getItem("cavy.doc." + location.hash.slice(6)) ?? "null")).then((d) => d?.cv ?? d?.letter ?? null);
const toDocuments = async (page) => {
  await page.getByRole("link", { name: "Documents" }).click();
  await page.locator("main.library").waitFor();
};
const openDocument = async (page, name) => {
  await page.getByRole("link", { name }).click();
  await page.locator("main.editor").waitFor();
};
const titles = (page) => page.locator(".doc-open strong").allTextContents();
const more = async (page, title, action) => {
  await page.getByLabel(`More for ${title}`, { exact: true }).click();
  await page.locator(".menu[open]").getByRole("button", { name: action }).click();
};

// Check the page as it is now against WCAG 2.2 AA, in both themes and narrow.
const axe = readFileSync(createRequire(import.meta.url).resolve("axe-core/axe.min.js"), "utf8");
// `part` limits it to some of the page.
async function audit(page, screen, part) {
  await page.evaluate(axe);
  const found = [];
  for (const colorScheme of ["dark", "light"]) {
    for (const width of [1400, 320]) {
      await page.emulateMedia({ colorScheme });
      await page.setViewportSize({ width, height: 900 });
      const issues = await page.evaluate(async (part) => {
        const { violations } = await window.axe.run(part ?? document, { runOnly: ["wcag2a", "wcag2aa", "wcag21a", "wcag21aa", "wcag22aa", "best-practice"] });
        const wide = document.documentElement.scrollWidth > innerWidth ? ["the page scrolls sideways"] : [];
        return wide.concat(violations.flatMap((v) => v.nodes.map((n) => `${v.id}: ${n.target} ${n.failureSummary.split("\n")[1]}`)));
      }, part);
      found.push(...issues.map((i) => `${screen}, ${colorScheme}, ${width}px: ${i}`));
    }
  }
  await page.setViewportSize({ width: 1400, height: 900 });
  return found;
}
const file = (page, name) => page.locator(".menu summary").click().then(() => page.locator(".menu-items").getByRole("button", { name }).click());

async function download(page, action) {
  const [d] = await Promise.all([page.waitForEvent("download"), action()]);
  // Tests run together, and often download files of the same name.
  const path = join(mkdtempSync(join(temp, "download-")), d.suggestedFilename());
  await d.saveAs(path);
  return path;
}

// The text of the preview can't be read from an image, so read it from the PDF.
async function pdfText(page) {
  const path = await download(page, () => page.locator("#download-pdf").click());
  // Screen readers need the tags, and the preview is only pictures.
  assert.match(execFileSync("pdfinfo", [path], { encoding: "utf8" }), /Tagged: +yes/);
  return execFileSync("pdftotext", ["-layout", path, "-"], { encoding: "utf8" });
}

// A Word file's paragraphs, one per line, with tabs before the dates.
async function wordText(path) {
  const xml = execFileSync("unzip", ["-p", path, "word/document.xml"], { encoding: "utf8" });
  const text = xml.replace(/<w:tab\/>/g, "\t").replace(/<w:br\/>|<\/w:p>/g, "\n").replace(/<[^>]*>/g, "");
  return text.replace(/&lt;/g, "<").replace(/&gt;/g, ">").replace(/&quot;/g, '"').replace(/&amp;/g, "&");
}

const tests = {
  async "start from the example and download a PDF"() {
    const page = await open();
    const start = Date.now();
    await page.screenshot({ path: join(shots, "start.png") });
    await choose(page, "Start from the example");
    await rendered(page);
    console.log(`   first preview after ${Date.now() - start} ms`);
    await page.getByText("1 page", { exact: true }).waitFor();
    await page.waitForTimeout(300);
    await page.screenshot({ path: join(shots, "editor-dark.png") });
    await page.getByLabel("Start on a new page").first().check();
    await page.getByText("2 pages", { exact: true }).waitFor();
    await page.getByLabel("Start on a new page").first().uncheck();
    await page.getByText("1 page", { exact: true }).waitFor();
    await page.locator("#form").evaluate((el) => el.scrollTo(0, 0));
    await page.emulateMedia({ colorScheme: "light" });
    await page.screenshot({ path: join(shots, "editor-light.png") });
    assert.match(await pdfText(page), /Sam Taylor[\s\S]*Employment[\s\S]*Northwind Example Systems/);
  },

  async "typing updates the preview, saves and undoes"() {
    const page = await open();
    await choose(page, "Start from the example");
    await rendered(page);
    const image = page.locator(".page").first();
    const before = await image.getAttribute("src");
    await page.locator("#name").fill("");
    await page.locator("#name").pressSequentially("Zoë #1 *Test*");
    await page.waitForFunction((old) => document.querySelector(".page").src !== old, before);
    assert.match(await pdfText(page), /Zoë #1 \*Test\*/);
    await page.reload();
    assert.equal(await page.locator("#name").inputValue(), "Zoë #1 *Test*");
    await page.locator("#name").press("End");
    await page.keyboard.type("abc");
    await page.keyboard.press("Control+z");
    await page.waitForFunction(() => document.querySelector("#name")?.value === "Zoë #1 *Test*");
    await page.keyboard.press("Control+Shift+z");
    await page.waitForFunction(() => document.querySelector("#name")?.value === "Zoë #1 *Test*abc");
  },

  async "bullets split, join, paste and format"() {
    const page = await open();
    await choose(page, "Start blank");
    const bullets = async () => (await saved(page)).sections[0].employers[0].roles[0].bullets;
    await page.locator("#s0-e0-r0-b0").fill("one two");
    for (let i = 0; i < 3; i++) await page.keyboard.press("ArrowLeft");
    await page.keyboard.press("Enter");
    await page.waitForFunction(() => document.activeElement.id === "s0-e0-r0-b1");
    assert.deepEqual(await bullets(), ["one ", "two"]);
    await page.keyboard.type("X");
    assert.deepEqual(await bullets(), ["one ", "Xtwo"]);
    await page.keyboard.press("Backspace");
    await page.keyboard.press("Backspace");
    await page.waitForFunction(() => document.activeElement.id === "s0-e0-r0-b0");
    await page.keyboard.type("&");
    assert.deepEqual(await bullets(), ["one &two"]);
    await page.keyboard.press("End");
    // Firefox ignores clipboard data in simulated events, so really copy.
    await page.evaluate(() => {
      const from = document.createElement("textarea");
      from.id = "copy-from";
      from.value = " three\n• four\n\n- five";
      document.body.append(from);
      from.select();
    });
    await page.keyboard.press("Control+c");
    await page.locator("#s0-e0-r0-b0").focus();
    await page.keyboard.press("End");
    await page.keyboard.press("Control+v");
    // The focus moves a frame after the list changes, and would undo the selection below.
    await page.waitForFunction(() => document.activeElement.id === "s0-e0-r0-b2");
    assert.deepEqual(await bullets(), ["one &twothree", "four", "five"]);
    await page.locator("#s0-e0-r0-b1").selectText();
    await page.keyboard.press("Control+b");
    assert.equal((await bullets())[1], "**four**");
  },

  async "choose a design"() {
    const page = await open();
    await choose(page, "Start from the example");
    await rendered(page);
    await page.locator("#look").click();
    await page.locator("#look-banner").check();
    await page.locator("#look-teal").check();
    await page.locator("#look-size").selectOption("11");
    await page.locator("#look-margin").selectOption("13");
    assert.ok(!requests.some((r) => r.includes("LibertinusSerif")), "fetched a font nobody chose");
    await page.locator("#look-font").selectOption("libertinus-serif");
    assert.deepEqual((await saved(page)).look, { layout: "banner", accent: "#0f766e", size: 11, margin: 13, font: "libertinus-serif" });
    const fontsIn = (pdf) => execFileSync("pdffonts", [pdf], { encoding: "utf8" });
    let pdf = await download(page, () => page.getByRole("button", { name: "Download PDF" }).click());
    assert.match(fontsIn(pdf), /LibertinusSerif/);
    assert.ok(requests.some((r) => r.includes("fonts/LibertinusSerif-Regular.otf")));
    await page.waitForFunction(() => !document.querySelector(".preview .problem"));
    await page.waitForTimeout(500);
    assert.deepEqual(await audit(page, "design"), []);
    await page.screenshot({ path: join(shots, "design.png") });

    // The zip has the font and its licence.
    const zip = await download(page, () => file(page, "Download Typst project"));
    const names = execFileSync("unzip", ["-Z1", zip], { encoding: "utf8" });
    for (const name of ["LibertinusSerif-Regular.otf", "OFL-Libertinus.txt", "Carlito-Regular.ttf"]) assert.ok(names.includes(name), name);

    // Undoing keeps the card open. A colour of your own, then back to the start.
    await page.getByRole("button", { name: "Undo" }).click();
    await page.waitForFunction(() => document.querySelector("#look-font").value === "carlito");
    assert.ok(await page.locator("#look-font").isVisible());
    await page.locator("#look-own").check();
    await page.locator("#look-accent").fill("#ffff00");
    assert.equal((await saved(page)).look.accent, "#ffff00");
    // A letter started from here looks the same.
    await file(page, "Write a cover letter");
    await page.locator("#company").waitFor();
    assert.equal((await saved(page)).look.layout, "banner");
    await page.locator("#look").click();
    await page.locator("#look-reset").click();
    await page.waitForFunction(() => document.activeElement.id === "look");
    assert.equal((await saved(page)).look, undefined);
    assert.ok(await page.locator("#look-classic").isChecked());
  },

  async "gives writing hints"() {
    const page = await open();
    await choose(page, "Start from the example");
    await rendered(page);
    assert.equal(await page.locator(".hints").isVisible(), false);
    await page.locator("#s0-e0-r0-b2").fill("Responsible for the design reviews.");
    await page.getByText("1 writing hint", { exact: true }).click();
    await page.getByText("Start with what you did").waitFor();
    assert.deepEqual(await audit(page, "hints"), []);
    await page.screenshot({ path: join(shots, "hints.png") });
    // It leads to the field, even in a folded section.
    await page.locator("#s0-fold").click();
    await page.getByRole("button", { name: "bullet 3" }).click();
    await page.waitForFunction(() => document.activeElement.id === "s0-e0-r0-b2");
    await page.locator("#s0-e0-r0-b2").fill("Introduced design reviews.");
    await page.locator(".hints").waitFor({ state: "hidden" });
  },

  async "hide single bullets"() {
    const page = await open();
    await choose(page, "Start from the example");
    await page.locator("#s0-e0-r0-b1").hover();
    await page.locator("#s0-e0-r0-b1-hide").click();
    await page.waitForFunction(() => document.activeElement.id === "s0-e0-r0-b1-hide" && document.activeElement.textContent === "Show");
    const role = async () => (await saved(page)).sections[0].employers[0].roles[0];
    assert.deepEqual((await role()).hidden_bullets, [1]);
    let text = await pdfText(page);
    assert.match(text, /Lead a team/);
    assert.doesNotMatch(text, /Cut infrastructure/);
    // It stays hidden when it moves, and when it is split.
    await page.locator("#s0-e0-r0-b1-up").click();
    await page.waitForFunction(() => document.activeElement.id === "s0-e0-r0-b0-down");
    await page.locator("#s0-e0-r0-b0").evaluate((el) => { el.focus(); el.setSelectionRange(3, 3); });
    await page.keyboard.press("Enter");
    assert.deepEqual((await role()).hidden_bullets, [0, 1]);
    assert.deepEqual((await role()).bullets.slice(0, 3).map((b) => b.slice(0, 9)), ["Cut", " infrastr", "Lead a te"]);
    assert.deepEqual(await audit(page, "hidden bullets"), []);
    await page.screenshot({ path: join(shots, "hidden-bullet.png") });
    await page.setViewportSize({ width: 390, height: 844 });
    await page.locator("#s0-e0-r0-title").evaluate((el) => el.scrollIntoView());
    await page.screenshot({ path: join(shots, "hidden-bullet-phone.png") });
    await page.locator("#s0-e0-r0-b0-hide").click();
    assert.deepEqual((await role()).hidden_bullets, [1]);
  },

  async "sections, dates and roles"() {
    const page = await open();
    await choose(page, "Start blank");
    await page.locator("#name").fill("Ada Example");
    await page.locator("#s0-e0-company").fill("Acme");
    await page.locator("#s0-e0-r0-title").fill("Engineer");
    await page.getByLabel("From: month").first().selectOption("4");
    await page.locator("#s0-e0-r0-from").fill("2024");
    await page.getByRole("button", { name: "+ Older role here" }).click();
    await page.waitForFunction(() => document.activeElement.id === "s0-e0-r1-title");
    await page.keyboard.type("Junior");
    let cv = await saved(page);
    assert.deepEqual(cv.sections[0].employers[0].roles.map((r) => [r.title, r.from, r.until]), [["Engineer", "2024-04", "present"], ["Junior", undefined, undefined]]);

    // Moving keeps the focus on the button that was used.
    await page.locator("#s3-up").click();
    await page.waitForFunction(() => document.activeElement.id === "s2-up");
    assert.deepEqual((await saved(page)).sections.map((s) => s.title), ["Employment", "Education", "Interests", "Skills"]);
    // Step by step, like a person: Chromium's drags start only once the mouse moves.
    await page.locator("section.card:not(.nested)").nth(4).locator(".grip").first().hover();
    await page.mouse.down();
    await page.mouse.move(300, 450, { steps: 5 });
    const target = page.locator("section.card:not(.nested)").nth(1).locator(".section-title");
    await target.scrollIntoViewIfNeeded();
    const box = await target.boundingBox();
    await page.mouse.move(box.x + 50, box.y + 10, { steps: 5 });
    await page.mouse.up();
    await page.waitForFunction(() => document.querySelector("#s0-title")?.value === "Skills");

    await page.locator("#s1-hide").click();
    await page.getByText("Hidden", { exact: true }).waitFor();
    const text = await pdfText(page);
    assert.match(text, /Ada Example/);
    assert.doesNotMatch(text, /Acme/);
  },

  async "skills in columns"() {
    const page = await open();
    await choose(page, "Start from the example");
    await rendered(page);
    const before = await page.locator(".page").first().getAttribute("src");
    await page.getByLabel("Layout").selectOption("3 columns");
    await page.waitForFunction((old) => document.querySelector(".page").src !== old, before);
    assert.equal((await saved(page)).sections[4].columns, 3);
    assert.match(await pdfText(page), /Languages +Systems & Infrastructure +Research/);
    await page.getByLabel("Layout").selectOption("2 columns");
    const text = await pdfText(page);
    // Two of the labels, and the first skill of each, share lines.
    assert.match(text, /Languages +Systems & Infrastructure\n[^\n]*Rust[^\n]*Linux/);
    assert.match(text, /Research +Professional\n/);
    await page.reload();
    assert.equal(await page.getByLabel("Layout").inputValue(), "2");
    await rendered(page);
    await page.locator(".preview").evaluate((el) => el.scrollTo(0, el.querySelector(".page").offsetHeight - 650));
    await page.waitForTimeout(300);
    await page.screenshot({ path: join(shots, "skill-columns.png") });
  },

  async "save as a file and open it again"() {
    const page = await open();
    await choose(page, "Start from the example");
    await page.locator("#name").fill("Round Trip");
    const path = await download(page, () => file(page, "Save as a Cavy file"));
    assert.match(path, /My-CV\.cavy\.json$/);
    const other = await open();
    const [chooser] = await Promise.all([other.waitForEvent("filechooser"), choose(other, "Open a file")]);
    await chooser.setFiles(path);
    await other.waitForFunction(() => document.querySelector("#name")?.value === "Round Trip");
    assert.deepEqual(await saved(other), JSON.parse(readFileSync(path, "utf8")));

    // To another tool's format and back.
    await page.getByRole("button", { name: "Text", exact: true }).click();
    await page.locator("#s6-title").fill("Notes");
    await page.locator("#s6-text").fill("Something");
    const resume = await download(page, () => file(page, "Download as JSON Resume"));
    assert.match(resume, /\.resume\.json$/);
    assert.equal(JSON.parse(readFileSync(resume, "utf8")).basics.name, "Round Trip");
    await page.getByText("left out: Notes.").waitFor();
    await other.locator("input[type=file]").setInputFiles(resume);
    await other.waitForFunction(() => document.querySelector("#doc-title")?.value !== "My CV");
    assert.equal(await other.locator("#name").inputValue(), "Round Trip");

    const bad = join(temp, "bad.json");
    writeFileSync(bad, "{}");
    await other.locator("input[type=file]").setInputFiles(bad);
    await other.getByText("This isn't a Cavy CV file.").waitFor();
    assert.equal(await other.locator("#name").inputValue(), "Round Trip");
  },

  async "the zip builds with the Typst command line"() {
    const page = await open();
    await choose(page, "Start from the example");
    const path = await download(page, () => file(page, "Download Typst project"));
    execFileSync("unzip", ["-q", path, "-d", temp]);
    const dir = join(temp, "Sam-Taylor-CV");
    execFileSync("typst", ["compile", "--ignore-system-fonts", "--font-path", "fonts", "main.typ", "CV.pdf"], { cwd: dir });
    const text = execFileSync("pdftotext", ["-layout", join(dir, "CV.pdf"), "-"], { encoding: "utf8" });
    assert.equal(text, await pdfText(page));
  },

  async "download for Word"() {
    const page = await open();
    await choose(page, "Start from the example");
    await page.locator("#name").fill('Ada <b> & "Example"');
    // It doesn't need Typst, so there is no wait for the preview.
    const path = await download(page, () => file(page, "Download for Word"));
    assert.match(path, /CV\.docx$/);
    const text = await wordText(path);
    for (const part of ['Ada <b> & "Example"\n', "Employment\n", "Senior Software Engineer\tApr 2024 – Present\n", "Languages: Rust, Go,"]) {
      assert.ok(text.includes(part), `${part} is missing from:\n${text}`);
    }
  },

  async "copy from another CV, and collapse all"() {
    const page = await open();
    await choose(page, "Start from the example");
    // With one CV there is nothing to copy from.
    assert.equal(await page.getByRole("button", { name: "Copy from another CV" }).count(), 0);
    await toDocuments(page);
    await page.getByRole("button", { name: "New CV" }).click();
    await choose(page, "Start blank");
    const dialog = page.locator("dialog[open]");

    await page.locator("#s0-copy").click();
    assert.ok(await dialog.getByRole("button", { name: "Copy", exact: true }).isDisabled());
    await dialog.getByLabel("Northwind Example Systems Ltd").check();
    await dialog.getByLabel("Software Engineering Intern").check();
    await page.screenshot({ path: join(shots, "copy.png") });
    assert.deepEqual(await audit(page, "copy dialog"), []);
    await dialog.getByRole("button", { name: "Copy 2" }).click();
    // They replace the empty job.
    await page.waitForFunction(() => document.activeElement.id === "s0-e0-company");
    const companies = async () => (await saved(page)).sections[0].employers.map((e) => e.company);
    assert.deepEqual(await companies(), ["Northwind Example Systems Ltd", "Placeholder Analytics"]);
    // What is here already isn't offered again, and one undo removes both.
    await page.locator("#s0-copy").click();
    await dialog.locator(".pick").first().waitFor();
    assert.equal(await dialog.locator(".pick").count(), 1);
    await page.keyboard.press("Escape");
    await dialog.waitFor({ state: "detached" });
    await page.getByRole("button", { name: "Undo" }).click();
    assert.deepEqual(await companies(), [""]);
    await page.getByRole("button", { name: "Redo" }).click();

    await page.locator("#copy-sections").click();
    await dialog.getByLabel("Projects").check();
    await dialog.getByRole("button", { name: "Copy 1" }).click();
    await page.waitForFunction(() => document.activeElement.id === "s4-title");
    // The copy is separate.
    await page.locator("#s4-e0-title").fill("Changed");
    await page.waitForFunction(() => Object.values(localStorage).join().includes("Changed"));
    const stored = await page.evaluate(() => Object.keys(localStorage).filter((k) => k.startsWith("cavy.doc.") && localStorage[k].includes("Tidepool")).length);
    assert.equal(stored, 1);

    const fields = page.locator("#form .card-body");
    await page.getByRole("button", { name: "Collapse all" }).click();
    assert.equal(await fields.count(), 0);
    await page.waitForFunction(() => document.activeElement.textContent === "Expand all");
    await page.screenshot({ path: join(shots, "collapsed.png") });
    // Opening one shows its jobs, still folded.
    await page.locator("#s0-fold").click();
    assert.equal(await fields.count(), 1);
    await page.getByRole("button", { name: "Collapse all" }).click();
    await page.getByRole("button", { name: "Expand all" }).click();
    assert.equal(await page.locator("#form .collapsed").count(), 0);
  },

  async "linked items stay the same in every CV"() {
    const page = await open();
    await choose(page, "Start from the example");
    const first = await page.evaluate(() => location.hash);
    await toDocuments(page);
    await page.getByRole("button", { name: "New CV" }).click();
    await choose(page, "Start blank");
    const second = await page.evaluate(() => location.hash);
    const stored = (hash) => page.evaluate((h) => JSON.parse(localStorage.getItem("cavy.doc." + h.slice(6))).cv, hash);
    const job = async (hash) => (await stored(hash)).sections[0].employers[0];
    const dialog = page.locator("dialog[open]");

    await page.locator("#s0-copy").click();
    // Ticks stay when switching between copying and linking, and still count.
    await dialog.getByLabel("Northwind Example Systems Ltd").check();
    await dialog.getByLabel("Keep them in sync").check();
    await dialog.getByRole("button", { name: "Link 1" }).click({ trial: true, timeout: 3000 });
    await dialog.getByLabel("Keep them in sync").uncheck();
    await dialog.getByRole("button", { name: "Copy 1" }).click({ trial: true, timeout: 3000 });
    await dialog.getByLabel("Northwind Example Systems Ltd").uncheck();
    await dialog.getByLabel("Keep them in sync").check();
    assert.ok(await dialog.getByRole("button", { name: "Link", exact: true }).isDisabled());
    assert.ok(!(await dialog.getByLabel("Northwind Example Systems Ltd").isChecked()));
    await dialog.getByLabel("Northwind Example Systems Ltd").check();
    await page.screenshot({ path: join(shots, "link.png") });
    assert.deepEqual(await audit(page, "link dialog"), []);
    await dialog.getByRole("button", { name: "Link 1" }).click();
    await page.waitForFunction(() => document.activeElement.id === "s0-e0-company");
    await page.getByText("Linked with “My CV”.").waitFor();
    assert.ok((await job(first)).link);
    assert.equal((await job(first)).link, (await job(second)).link);
    // It can't be linked twice.
    await page.locator("#s0-copy").click();
    await dialog.getByLabel("Keep them in sync").check();
    assert.equal(await dialog.getByLabel("Northwind").count(), 0);
    await dialog.getByRole("button", { name: "Cancel" }).click();

    // Text follows, and what is hidden doesn't, whichever is edited.
    const tab = await page.context().newPage();
    await tab.goto(site + first);
    await rendered(tab);
    await tab.locator("#s0-e0-r0-b1").hover();
    await tab.locator("#s0-e0-r0-b1-hide").click();
    await page.locator("#s0-e0-company").fill("Renamed Ltd");
    await page.locator("#s0-e0-r0-b1").fill("Cut costs in half.");
    await tab.waitForFunction(() => document.querySelector("#s0-e0-r0-b1")?.value === "Cut costs in half.");
    assert.equal(await tab.locator("#s0-e0-company").inputValue(), "Renamed Ltd");
    assert.equal(await tab.locator(".notice").count(), 0);
    assert.deepEqual((await job(first)).roles[0].hidden_bullets, [1]);
    assert.equal((await job(second)).roles[0].hidden_bullets, undefined);
    await page.locator("#s0-e0-fold").evaluate((el) => el.scrollIntoView());
    await page.screenshot({ path: join(shots, "linked.png") });
    // Undoing in one undoes it in both, and what was hidden still is.
    await page.locator("#s0-e0-r0-b1").focus();
    await page.locator("#s0-e0-r0-b1").locator("..").getByRole("button", { name: "Remove bullet" }).click();
    await tab.waitForFunction(() => document.querySelector("#s0-e0-r0-b1")?.value.startsWith("Introduced"));
    assert.equal((await job(first)).roles[0].hidden_bullets, undefined);
    await page.getByRole("button", { name: "Undo" }).click();
    await tab.waitForFunction(() => document.querySelector("#s0-e0-r0-b1")?.value === "Cut costs in half.");
    assert.deepEqual((await job(first)).roles[0].hidden_bullets, [1]);
    // Undoing something else in the other tab leaves the new text alone.
    await tab.getByRole("button", { name: "Undo" }).click();
    await tab.locator("#s0-e0-r0-b1-hide", { hasText: "Hide" }).waitFor();
    assert.equal((await job(second)).company, "Renamed Ltd");
    assert.equal((await job(first)).company, "Renamed Ltd");
    // Both tabs agree, so neither warned about the other.
    for (const p of [page, tab]) assert.equal(await p.locator(".notice").count(), 0);
    await tab.close();

    // Files don't mention links.
    const path = await download(page, () => file(page, "Save as a Cavy file"));
    assert.doesNotMatch(readFileSync(path, "utf8"), /"link"/);

    // A CV that was deleted for a while catches up when it is put back.
    await toDocuments(page);
    await more(page, "My CV", "Delete");
    await openDocument(page, "My CV 2");
    assert.equal(await page.getByText("Linked with").count(), 0);
    await page.locator("#s0-e0-company").fill("Changed while away");
    await page.locator("#notice-action").click();
    await page.waitForFunction((h) => localStorage.getItem("cavy.doc." + h.slice(6)), first);
    assert.equal((await job(first)).company, "Changed while away");

    // Not during a download, which WebKit would report as an error.
    await rendered(page);
    await page.reload();
    await page.locator("#s0-e0-unlink").click();
    await page.getByText("Linked with").waitFor({ state: "detached" });
    await page.locator("#s0-e0-company").fill("On its own");
    assert.equal((await job(first)).company, "Changed while away");
    // Undo that, and the job is the same again.
    await page.getByRole("button", { name: "Undo" }).click();
    await page.getByRole("button", { name: "Undo" }).click();
    await page.getByText("Linked with “My CV”.").waitFor();
    // Two that are already the same can be linked where they are.
    await page.locator("#s0-e0-unlink").click();
    await page.locator("#s0-copy").click();
    await dialog.getByLabel("Keep them in sync").check();
    await dialog.getByLabel("Changed while away").check();
    await dialog.getByText("Already in this CV").waitFor();
    await dialog.getByRole("button", { name: "Link 1" }).click();
    await page.getByText("Linked with “My CV”.").waitFor();
    assert.equal((await stored(second)).sections[0].employers.length, 1);

    // A third CV is offered the linked job once, to copy or to link.
    await toDocuments(page);
    await page.getByRole("button", { name: "New CV" }).click();
    await choose(page, "Start blank");
    await page.locator("#s0-copy").click();
    await dialog.getByText(/^Also in “My CV( 2)?” · /).waitFor();
    assert.equal(await dialog.getByLabel("Changed while away").count(), 1);
    await dialog.getByLabel("Keep them in sync").check();
    assert.equal(await dialog.getByLabel("Changed while away").count(), 1);
    await dialog.getByText(/^Also in “My CV( 2)?” · /).waitFor();
    await page.screenshot({ path: join(shots, "link-group.png") });
    await dialog.getByLabel("Changed while away").check();
    await dialog.getByRole("button", { name: "Link 1" }).click();
    await page.getByText(/Linked with “My CV( 2)?” and “My CV( 2)?”\./).waitFor();
  },

  async "a share link opens read-only and can be copied"() {
    const page = await open();
    await choose(page, "Start from the example");
    await page.locator("#s1-hide").click();
    await page.getByRole("button", { name: "Share", exact: true }).click();
    const link = await page.locator("#share-link").inputValue();
    console.log(`   the example's link has ${link.length} characters`);
    await page.screenshot({ path: join(shots, "share.png") });
    assert.ok(link.startsWith(`${site}share/#1.`), link.slice(0, 80));
    await page.getByLabel("Leave out email").uncheck();
    assert.notEqual(await page.locator("#share-link").inputValue(), link);

    const other = await open({}, link);
    await rendered(other);
    await other.screenshot({ path: join(shots, "shared.png") });
    const text = await pdfText(other);
    assert.match(text, /Sam Taylor/);
    assert.doesNotMatch(text, /@example\.com|7700|Tidepool/);
    assert.equal(await other.evaluate(() => localStorage.length), 0);
    await other.getByRole("button", { name: "Edit a copy" }).click();
    await other.waitForURL(`${site}#edit-*`);
    assert.equal(await other.locator("#name").inputValue(), "Sam Taylor");
    assert.equal(await other.locator("#doc-title").inputValue(), "Copy of Sam Taylor's CV");
    // Someone else's CV must not become the reader's own details.
    assert.equal(await other.evaluate(() => localStorage.getItem("cavy.details")), null);
    await other.goto(link);
    await other.getByRole("button", { name: "Edit a copy" }).click();
    await other.waitForURL(`${site}#edit-*`);
    await toDocuments(other);
    assert.equal(await other.locator(".documents li").count(), 2);

    const broken = await open({}, link.slice(0, 200));
    await broken.getByText("This link is incomplete").waitFor();
    assert.ok(requests.every((r) => !r.includes(link.slice(-40))), "CV data reached the server");
  },

  async "a share link can need a password"() {
    const page = await open();
    await choose(page, "Start from the example");
    await page.getByRole("button", { name: "Share", exact: true }).click();
    const field = page.locator("#share-link");
    const plain = await field.inputValue();
    const ready = async (not) => {
      await page.waitForFunction((not) => document.querySelector("#share-link")?.value.includes("/share/#2.") && document.querySelector("#share-link")?.value !== not, not);
      return field.inputValue();
    };
    await page.getByLabel("Protect with a password").check();
    const start = Date.now();
    const first = await ready();
    console.log(`   encrypted after ${Date.now() - start} ms, ${first.length} characters against ${plain.length}`);
    assert.match(await page.locator("#share-password").inputValue(), /^[a-z2-9]{4}-[a-z2-9]{4}-[a-z2-9]{4}$/);
    await page.screenshot({ path: join(shots, "share-password.png") });

    await page.locator("#share-password").fill(" ");
    await page.waitForFunction(() => document.querySelector("#share-link")?.value === "");
    assert.ok(await page.getByRole("button", { name: "Copy link" }).isDisabled());
    // The last letter is e and a separate accent, as some keyboards type it.
    await page.locator("#share-password").fill("Short cafe\u0301");
    await page.getByText("This is short").waitFor();
    const link = await ready(first);
    await page.getByLabel("Leave out email").uncheck();
    const withContact = await ready(link);
    await page.getByLabel("Protect with a password").uncheck();
    assert.ok((await field.inputValue()).includes("/share/#1."));

    // Read it without our code, to check that it is the encryption we say it is.
    const read = (link, password) => {
      const bytes = Buffer.from(link.split("#2.")[1], "base64url");
      const [salt, nonce, data, tag] = [bytes.subarray(4, 20), bytes.subarray(20, 32), bytes.subarray(32, -16), bytes.subarray(-16)];
      const cipher = createDecipheriv("aes-256-gcm", pbkdf2Sync(password, salt, 600_000, 32, "sha256"), nonce).setAuthTag(tag);
      return JSON.parse(inflateRawSync(Buffer.concat([cipher.update(data), cipher.final()])));
    };
    assert.doesNotMatch(JSON.stringify(read(link, "Short café")), /@example\.com/);
    assert.match(JSON.stringify(read(withContact, "Short café")), /@example\.com/);
    assert.throws(() => read(link, "short café"));

    const other = await open({}, link);
    await other.getByText("This CV needs a password").waitFor();
    assert.doesNotMatch(await other.title(), /Sam/);
    await other.locator("#password").fill("short café");
    await other.keyboard.press("Enter");
    await other.getByText("That password doesn't open this CV").waitFor();
    await other.screenshot({ path: join(shots, "locked.png") });
    await other.locator("#password").fill("Short café ");
    await other.keyboard.press("Enter");
    await rendered(other);
    assert.match(await pdfText(other), /Sam Taylor/);
    assert.equal(await other.evaluate(() => localStorage.length), 0);
    await other.getByRole("button", { name: "Edit a copy" }).click();
    await other.waitForURL(`${site}#edit-*`);

    const cut = await open({ viewport: { width: 390, height: 844 } }, link.slice(0, -40));
    await cut.getByText("This link is incomplete").waitFor();
    const phone = await open({ viewport: { width: 390, height: 844 }, colorScheme: "light" }, link);
    await phone.locator("#password").waitFor();
    await phone.screenshot({ path: join(shots, "phone-locked.png") });
  },

  async "several documents share your details"() {
    const page = await open();
    await choose(page, "Start blank");
    await page.locator("#name").fill("Ada Example");
    await page.locator("#contact-0").fill("ada@example.com");
    await page.locator("#doc-title").fill("Engineer");
    await rendered(page);
    await file(page, "Duplicate");
    await page.waitForFunction(() => document.querySelector("#doc-title")?.value === "Engineer copy");
    await page.locator("#doc-title").fill("Research");
    // A change in one shows in the other.
    await page.locator("#contact-1").fill("01234 567890");
    await toDocuments(page);
    assert.deepEqual(await titles(page), ["Research", "Engineer"]);
    assert.equal(await page.locator("#contact-1").inputValue(), "01234 567890");
    await page.screenshot({ path: join(shots, "documents.png") });
    await openDocument(page, "Engineer");
    assert.match(await pdfText(page), /Ada Example +ada@example\.com \/ 01234 567890/);

    // Its own details stay its own.
    await page.getByRole("button", { name: "Use different ones here" }).click();
    await page.getByText("only for this CV").waitFor();
    await page.locator("#name").fill("A. Example");
    await page.screenshot({ path: join(shots, "own-details.png") });
    await toDocuments(page);
    await page.getByText("As A. Example").waitFor();
    assert.equal(await page.locator("#name").inputValue(), "Ada Example");
    await page.locator("#name").fill("Ada B. Example");
    await openDocument(page, "Engineer");
    assert.equal(await page.locator("#name").inputValue(), "A. Example");
    await page.getByRole("button", { name: "Use my shared details" }).click();
    await page.waitForFunction(() => document.querySelector("#name")?.value === "Ada B. Example");
    await page.keyboard.press("Control+z");
    await page.waitForFunction(() => document.querySelector("#name")?.value === "A. Example");

    // Back works, and the last document reopens by itself.
    await toDocuments(page);
    await page.goBack();
    await page.locator("main.editor").waitFor();
    assert.equal(await page.locator("#doc-title").inputValue(), "Engineer");
    await page.goto("about:blank");
    await page.goto(site);
    assert.equal(await page.locator("#doc-title").inputValue(), "Engineer");
  },

  async "write a cover letter"() {
    const page = await open();
    await choose(page, "Start blank");
    await page.locator("#name").fill("Ada Example");
    await page.locator("#contact-0").fill("ada@example.com");
    await file(page, "Write a cover letter");
    await page.locator("#company").fill("Acme & Co");
    await page.locator("#job-title").fill("Engineer");
    // The name follows the job until it is changed.
    await page.waitForFunction(() => document.querySelector("#doc-title")?.value === "Acme & Co: Engineer");
    assert.equal(await page.getByRole("button", { name: "Share", exact: true }).count(), 0);
    assert.equal(await page.locator("#name").inputValue(), "Ada Example");
    assert.equal(await page.locator("#greeting").getAttribute("placeholder"), "Dear Hiring Manager,");
    await page.locator("#recipient").fill("Ms Jane Smith");
    await page.waitForFunction(() => document.querySelector("#greeting").placeholder === "Dear Ms Smith,");
    await page.locator("#address").fill("1 Example Road\nExampleton");
    await rendered(page);
    await page.waitForTimeout(500);
    await page.locator("#form").evaluate((el) => el.scrollTo(0, 0));
    await page.screenshot({ path: join(shots, "letter.png") });

    // Unfinished letters need a second thought.
    assert.equal(await page.locator(".prompts li").count(), 4);
    await page.locator("#download-pdf").click();
    await page.getByText("Your letter isn't finished").waitFor();
    await page.screenshot({ path: join(shots, "letter-unfinished.png") });
    await page.getByRole("button", { name: "Keep editing" }).click();
    // The warning remembers which download it was for.
    await file(page, "Download for Word");
    await page.getByText("Your letter isn't finished").waitFor();
    const draft = await download(page, () => page.getByRole("button", { name: "Download anyway" }).click());
    assert.match(draft, /Ada-Example-Cover-Letter-Acme-Co\.docx$/);
    assert.match(await wordText(draft), /Dear Ms Smith,\n/);
    await page.locator("#body").fill("I would like the [job title] role at [company].\n\nThank you, *really*.");
    await page.locator(".prompts li").first().waitFor({ state: "detached" });
    const path = await download(page, () => page.locator("#download-pdf").click());
    assert.match(path, /Ada-Example-Cover-Letter-Acme-Co\.pdf$/);
    const text = execFileSync("pdftotext", ["-layout", path, "-"], { encoding: "utf8" });
    const today = new Date().toLocaleDateString("en-GB", { day: "numeric", month: "long", year: "numeric" });
    for (const part of ["ada@example.com", "Ms Jane Smith", "1 Example Road", today, "Application for Engineer", "Dear Ms Smith,", "the Engineer role at Acme & Co.", "Thank you, really.", "Yours sincerely,"]) {
      assert.ok(text.includes(part), `${part} is missing from:\n${text}`);
    }

    // A copy for another job: change the boxes and the text follows.
    await page.locator("#doc-title").fill("My letter");
    await file(page, "Duplicate");
    await page.waitForFunction(() => document.querySelector("#doc-title")?.value === "My letter copy");
    await page.locator("#company").fill("Other Ltd");
    assert.match(await pdfText(page), /role at Other Ltd\./);
    assert.equal(await page.locator("#doc-title").inputValue(), "My letter copy");

    const zip = await download(page, () => file(page, "Download Typst project"));
    execFileSync("unzip", ["-q", zip, "-d", temp]);
    const dir = join(temp, "Ada-Example-Cover-Letter-Other-Ltd");
    execFileSync("typst", ["compile", "--ignore-system-fonts", "--font-path", "fonts", "main.typ"], { cwd: dir });
    assert.equal(execFileSync("pdftotext", ["-layout", join(dir, "main.pdf"), "-"], { encoding: "utf8" }), await pdfText(page));

    const saveFile = await download(page, () => file(page, "Save as a Cavy file"));
    await toDocuments(page);
    assert.deepEqual(await titles(page), ["My CV", "My letter copy", "My letter"]);
    await page.screenshot({ path: join(shots, "documents-letters.png") });
    const before = await page.locator(".documents li").count();
    await page.locator("input[type=file]").setInputFiles(saveFile);
    await page.waitForFunction(() => document.querySelector("#company")?.value === "Other Ltd");
    await toDocuments(page);
    assert.equal(await page.locator(".documents li").count(), before + 1);
  },

  async "rename, delete, undo, back up and restore"() {
    const page = await open();
    await choose(page, "Start from the example");
    await page.locator("#name").fill("Ada Example");
    await toDocuments(page);
    await page.getByRole("button", { name: "New CV" }).click();
    await choose(page, "Start from the example");
    assert.equal(await page.locator("#name").inputValue(), "Ada Example");
    await toDocuments(page);
    assert.deepEqual(await titles(page), ["My CV 2", "My CV"]);
    await more(page, "My CV 2", "Rename");
    await page.locator("#new-title").fill("Second");
    await page.keyboard.press("Enter");
    await page.getByText("Second", { exact: true }).waitFor();
    await more(page, "Second", "Delete");
    await page.getByText("Deleted “Second”.").waitFor();
    assert.deepEqual(await titles(page), ["My CV"]);
    await page.locator(".notice").getByRole("button", { name: "Undo" }).click();
    await page.getByText("Second", { exact: true }).waitFor();

    const backup = await download(page, () => page.getByRole("button", { name: "Back up everything" }).click());
    await page.locator("input[type=file]").setInputFiles(backup);
    await page.getByText("already here").waitFor();
    const other = await open();
    const [chooser] = await Promise.all([other.waitForEvent("filechooser"), choose(other, "Open a file")]);
    await chooser.setFiles(backup);
    await other.getByText("Added 2 documents").waitFor();
    assert.deepEqual((await titles(other)).sort(), ["My CV", "Second"]);
    assert.equal(await other.locator("#name").inputValue(), "Ada Example");

    await other.getByRole("button", { name: "Clear my data" }).click();
    await other.locator("dialog").getByRole("button", { name: "Clear my data" }).click();
    await other.locator(".welcome").waitFor();
    assert.equal(await other.evaluate(() => localStorage.length), 0);
  },

  async "a CV from the first version is kept"() {
    const page = await open();
    await choose(page, "Start blank");
    await page.locator("#name").fill("Old Hand");
    await page.evaluate(() => {
      const { cv } = JSON.parse(localStorage.getItem("cavy.doc." + location.hash.slice(6)));
      localStorage.clear();
      localStorage.setItem("cavy.cv", JSON.stringify(cv));
      history.replaceState(null, "", location.pathname);
    });
    await page.reload();
    assert.equal(await page.locator("#name").inputValue(), "Old Hand");
    assert.equal(await page.locator("#doc-title").inputValue(), "My CV");
    assert.deepEqual(await page.evaluate(() => [localStorage.getItem("cavy.cv"), JSON.parse(localStorage.getItem("cavy.details")).name]), [null, "Old Hand"]);
  },

  async "two tabs don't overwrite each other unnoticed"() {
    const page = await open();
    await choose(page, "Start blank");
    await page.locator("#name").fill("Ada");
    const other = await page.context().newPage();
    await other.goto(page.url());
    await other.locator("#name").fill("Ada Example");
    await page.waitForFunction(() => document.querySelector("#name")?.value === "Ada Example");
    // Shared details reach both, so there is nothing to lose yet.
    assert.equal(await page.locator(".notice").count(), 0);
    await other.locator("#profile").fill("Hello");
    await page.getByText("changed in another tab").waitFor();
    assert.equal(await page.locator("#profile").inputValue(), "");
    await page.getByRole("button", { name: "Load the latest" }).click();
    await page.waitForFunction(() => document.querySelector("#profile")?.value === "Hello");
  },

  async "links and documents in the first formats open"() {
    const fixture = (name) => readFileSync(join(root, "crates/cavy-core/tests/fixtures/v1", name), "utf8").trim();
    const page = await open({}, `${site}share/#${fixture("link-with-password.txt")}`);
    await page.locator("#password").fill("Zoë's horse");
    await page.keyboard.press("Enter");
    await rendered(page);
    assert.match(await pdfText(page), /Sam Taylor[\s\S]*Northwind[\s\S]*Distinction/);
    await page.evaluate(([cv, letter]) => {
      localStorage.setItem("cavy.doc.1", cv);
      localStorage.setItem("cavy.doc.2", letter);
    }, [fixture("stored-cv.json"), fixture("stored-letter.json")]);
    await page.goto(`${site}#documents`);
    await page.locator("main.library").waitFor();
    assert.deepEqual(await titles(page), ["Engineer CV", "Acme & Co: Engineer"]);
    await openDocument(page, "Acme & Co");
    await page.waitForFunction(() => document.querySelector("#reference")?.value === "ABC/123");
  },

  async "only our own code can run"() {
    const page = await open();
    const blocked = await page.evaluate(async () => {
      const seen = [];
      document.addEventListener("securitypolicyviolation", (e) => seen.push(e.effectiveDirective));
      const script = document.createElement("script");
      script.textContent = "window.injected = true";
      document.body.append(script);
      new Image().src = "https://example.com/a.png";
      await fetch("https://example.com/").catch(() => {});
      await new Promise((done) => setTimeout(done, 200));
      return [window.injected, ...seen.sort()];
    });
    assert.deepEqual(blocked, [undefined, "connect-src", "img-src", "script-src-elem"]);
    // Those were on purpose.
    expected.push(/Content.Security.Policy|Refused to|blocked/i);
  },

  async "works offline after the first visit"() {
    // A server of its own, to turn off.
    let down = false;
    let newer = false;
    const asked = [];
    const own = createServer((req, res) => {
      if (down) return res.destroy();
      asked.push(req.url);
      if (newer && req.url.endsWith("/sw.js")) {
        const script = readFileSync(join(dist, "sw.js"), "utf8").replace(/^const VERSION = .*/m, 'const VERSION = "newer";');
        return res.writeHead(200, { "Content-Type": "text/javascript" }).end(script);
      }
      handler(req, res);
    });
    await new Promise((done) => own.listen(0, "127.0.0.1", done));
    const address = `http://127.0.0.1:${own.address().port}/cavy/`;
    const before = problems.length;
    try {
      const page = await open({ serviceWorkers: "allow" }, address);
      await choose(page, "Start from the example");
      await rendered(page);
      await page.locator("#name").fill("Ada Offline");
      const link = await page.evaluate(() => navigator.serviceWorker.ready.then(() => location.href));
      // Nobody has asked for these.
      assert.ok(!asked.some((r) => /speller-|Libertinus/.test(r)));
      down = true;
      await page.reload();
      await rendered(page);
      assert.equal(await page.locator("#name").inputValue(), "Ada Offline");
      assert.match(await pdfText(page), /Ada Offline/);
      // A share link is another page.
      await page.goto(address + "share/#1.broken");
      await page.getByText("This CV can't be opened").waitFor();
      // What was never used isn't there, and says so.
      await page.goto(link);
      await page.locator("#look").click();
      await page.locator("#look-font").selectOption("libertinus-serif");
      await page.getByText("the font couldn't be downloaded").waitFor();
      down = false;
      await page.locator("#name").fill("Ada Online");
      await page.waitForFunction(() => !document.querySelector(".preview .problem"));
      // A release replaces the old copy, without downloading the engine again.
      down = false;
      newer = true;
      asked.length = 0;
      const copies = (test) => page.waitForFunction(async (test) => new RegExp(test).test((await caches.keys()).sort().join()), test);
      await page.reload();
      await copies("cavy-files-newer");
      await page.goto("about:blank");
      await page.goto(link);
      await copies("^cavy-files-newer$");
      assert.ok(!asked.some((r) => r.includes("/engine-")), "downloaded the engine again");
      down = true;
      await page.reload();
      await rendered(page);
    } finally {
      // Losing the connection was on purpose, and so was leaving pages that were still loading.
      problems.splice(before, problems.length, ...problems.slice(before).filter((p) => !/Failed to|cannot load|network|ERR_|load failed|operation was aborted/i.test(p)));
      own.closeAllConnections();
      own.close();
    }
  },

  async "the page and the form follow each other"() {
    // Without smooth scrolling, places can be measured straight away.
    const page = await open({ reducedMotion: "reduce" });
    await choose(page, "Start from the example");
    await rendered(page);
    const focused = (id) => page.waitForFunction((id) => document.activeElement.id === id, id);
    const marked = async () => {
      // Scrolling to it happens on the next frame.
      await page.waitForTimeout(100);
      return page.locator(".here").evaluateAll((all) => all.map((el) => el.getBoundingClientRect().toJSON()));
    };
    // Click the middle of what a field marks, with the focus elsewhere.
    const clickMark = async (id) => {
      await page.locator(`#${id}`).focus();
      await page.locator(".here").first().waitFor();
      const [box] = await marked();
      await page.locator("#doc-title").focus();
      await page.mouse.click(box.x + box.width / 2, box.y + box.height / 2);
      await focused(id);
      return box;
    };
    for (const id of ["name", "contact-1", "profile", "s0-title", "s0-e0-company", "s0-e0-r1-title", "s0-e0-r1-b2", "s0-e2-company", "s3-e0-note", "s4-k1-items"]) {
      await clickMark(id);
    }
    // Dates, from either end.
    await page.locator("#s0-e1-r0-until").focus();
    await page.locator(".here").first().waitFor();
    const [dates] = await marked();
    await page.mouse.click(dates.x + dates.width / 2, dates.y + dates.height / 2);
    await focused("s0-e1-r0-from");
    await page.screenshot({ path: join(shots, "follow.png") });

    // It opens what is folded.
    const box = await clickMark("s0-e1-r0-b1");
    await page.locator("#s0-e1-fold").click();
    await page.locator("#s0-fold").click();
    await page.locator("#s0-e1-r0-b1").waitFor({ state: "detached" });
    await page.mouse.click(box.x + 20, box.y + box.height / 2);
    await focused("s0-e1-r0-b1");
    assert.ok(await page.locator("#s0-e1-r0-b1").evaluate((el) => el.getBoundingClientRect().top > 60 && el.getBoundingClientRect().bottom < innerHeight));

    // Going to a field on another page scrolls to it.
    await page.getByLabel("Start on a new page").last().check();
    await page.getByText("2 pages", { exact: true }).waitFor();
    await page.locator("#s5-text").focus();
    await page.waitForFunction(() => document.querySelector(".preview").scrollTop > 300);
    await page.locator("#name").focus();
    await page.waitForFunction(() => document.querySelector(".preview").scrollTop < 100);
    // Margins do nothing.
    const sheet = await page.locator(".sheet").first().boundingBox();
    await page.mouse.click(sheet.x + 10, sheet.y + 10);
    await page.waitForTimeout(100);
    assert.ok(await page.evaluate(() => document.activeElement.matches(".preview")));

    // A letter's text is one box, so the cursor goes to the paragraph.
    await file(page, "Write a cover letter");
    await page.waitForFunction(() => document.querySelector("#body"));
    await page.locator("#body").fill("First.\n\nSecond one.\n\nThird.");
    await page.keyboard.press("ArrowUp");
    await page.keyboard.press("ArrowUp");
    await page.waitForFunction(() => document.querySelectorAll(".here").length === 1);
    const [second] = await marked();
    await page.keyboard.press("ArrowUp");
    await page.keyboard.press("ArrowUp");
    await page.waitForFunction((y) => document.querySelector(".here")?.getBoundingClientRect().y < y - 5, second.y);
    await page.mouse.click(second.x + second.width / 2, second.y + second.height / 2);
    await page.waitForFunction(() => document.querySelector("#body").selectionStart === 8);
  },

  async "works from the keyboard"() {
    const page = await open();
    const focused = (test) => page.waitForFunction(test);
    // From nothing to a CV, and into its form.
    await page.locator(".choice").first().waitFor();
    await page.keyboard.press("Tab");
    await focused(() => document.activeElement === document.querySelector(".choice"));
    await page.keyboard.press("Enter");
    await rendered(page);
    await focused(() => document.activeElement.id === "page-heading");

    // Dialogs give the focus back, however they are closed.
    const share = page.getByRole("button", { name: "Share", exact: true });
    for (const close of [() => page.keyboard.press("Escape"), () => page.getByRole("button", { name: "Close" }).press("Enter")]) {
      await share.press("Enter");
      await page.locator("dialog[open]").waitFor();
      await close();
      await page.locator("dialog").waitFor({ state: "detached" });
      await focused(() => document.activeElement.textContent === "Share");
    }

    // Menus close when left, and Escape returns to their button.
    const menu = page.locator(".menu summary");
    await menu.focus();
    await page.keyboard.press("Enter");
    await page.keyboard.press("Tab");
    await focused(() => document.activeElement.textContent === "Write a cover letter");
    await page.keyboard.press("Escape");
    await focused(() => document.activeElement.tagName === "SUMMARY");
    await page.keyboard.press("Enter");
    await share.focus();
    await focused(() => !document.querySelector(".menu[open]"));

    // The preview scrolls.
    await page.getByLabel("Preview", { exact: true }).focus();
    await page.keyboard.press("PageDown");
    await focused(() => document.querySelector(".preview").scrollTop > 0);

    // Deleting moves to Undo, which puts it back.
    await toDocuments(page);
    await focused(() => document.activeElement.id === "page-heading");
    await page.getByLabel("More for My CV", { exact: true }).press("Enter");
    await page.locator(".menu[open]").getByRole("button", { name: "Delete" }).press("Enter");
    await focused(() => document.activeElement.textContent === "Undo");
    await page.keyboard.press("Enter");
    await page.getByRole("link", { name: "My CV" }).waitFor();

    await page.getByRole("button", { name: "Privacy" }).press("Enter");
    await page.getByText("They are never sent to us").waitFor();
    await page.screenshot({ path: join(shots, "privacy.png") });
    await page.keyboard.press("Escape");
    await focused(() => document.activeElement.textContent === "Privacy");
  },

  async "checks spelling and grammar"() {
    const page = await open();
    const asked = [];
    page.on("request", (r) => asked.push(r.url()));
    await choose(page, "Start from the example");
    await rendered(page);
    assert.ok(!asked.some((u) => u.includes("speller")), "the checker was fetched before it was needed");
    const profile = page.getByLabel("Profile", { exact: true });
    const dialog = page.locator("dialog[open]");
    const status = (text) => dialog.getByRole("status").filter({ hasText: text }).waitFor();
    const check = () => file(page, "Check spelling and grammar");
    const done = () => page.locator("#spelling-close").click();

    // The example has no mistakes, and nobody should see made-up ones in it.
    await check();
    await status("Nothing looks wrong");
    await done();

    await profile.fill("I 😀 **recieved** teh award.\nI use zorblax, and could of done more in the enviroment.");
    await page.locator("#s0-e0-r0-b0").fill("Responsible for the the release.");
    await check();
    await status("6 things to look at");
    await page.screenshot({ path: join(shots, "spelling.png") });
    assert.deepEqual(await dialog.locator("mark").allTextContents(), ["recieved", "teh", "zorblax", "could of", "enviroment", "the the"]);

    // One at a time, moving on to the next.
    await dialog.getByRole("button", { name: "Change “recieved” to “received”" }).press("Enter");
    await status("5 things to look at");
    await page.waitForFunction(() => document.activeElement.closest("#problem-0"));
    // The rest of the clear ones together, which undo as one.
    await dialog.getByRole("button", { name: "Fix the 3 clear mistakes" }).click();
    await status("2 things to look at");
    const fixed = "I 😀 **received** the award.\nI use zorblax, and could have done more in the enviroment.";
    assert.equal((await saved(page)).profile, fixed);
    assert.equal((await saved(page)).sections[0].employers[0].roles[0].bullets[0], "Responsible for the release.");

    // Going to one selects it.
    await dialog.locator("#problem-1").getByRole("button", { name: "Profile" }).click();
    await page.waitForFunction(() => {
      const e = document.activeElement;
      return e.id === "profile" && e.value.slice(e.selectionStart, e.selectionEnd) === "enviroment";
    });
    await page.getByRole("button", { name: "Undo" }).click();
    assert.match(await profile.inputValue(), /received\*\* teh award/);
    await page.getByRole("button", { name: "Redo" }).click();
    assert.equal(await profile.inputValue(), fixed);

    // What is ignored stays so, and the dictionary is for every document.
    await check();
    await status("2 things to look at");
    await dialog.getByRole("button", { name: "Ignore “enviroment”" }).click();
    await status("1 thing to look at");
    await dialog.getByRole("button", { name: "Add to dictionary: “zorblax”" }).click();
    await status("Nothing looks wrong");
    await done();
    await file(page, "Write a cover letter");
    await page.locator("#body").fill("I built Zorblax and zorblax at [company], in the city center.");
    await check();
    await status("1 thing to look at");
    // Another kind of English has its own spellings.
    await dialog.getByLabel("English").selectOption("american");
    await status("Nothing looks wrong");
    await dialog.getByText("Your dictionary (1)").click();
    await dialog.getByRole("button", { name: "Remove “zorblax” from your dictionary" }).click();
    await status("1 thing to look at");
    const found = await audit(page, "spelling dialog");
    await page.setViewportSize({ width: 390, height: 844 });
    await page.screenshot({ path: join(shots, "spelling-phone.png") });
    assert.deepEqual(found, []);
    // The text goes nowhere.
    assert.ok(asked.every((u) => !/zorblax|award/i.test(u)));
  },

  async "shows the licences of what it includes"() {
    const page = await open();
    await page.getByRole("link", { name: "Open source licences" }).click();
    await page.getByRole("heading", { name: "Open source licences" }).waitFor();
    const text = await page.locator("pre").textContent();
    for (const part of ["Carlito", "https://citationstyles.org/", "leptos 0.", "typst 0.", "<dave@rutrum.net>"]) assert.ok(text.includes(part), part);
    await page.screenshot({ path: join(shots, "licences.png") });
    await page.setViewportSize({ width: 320, height: 900 });
    assert.equal(await page.evaluate(() => document.documentElement.scrollWidth > innerWidth), false, "the page scrolls sideways");
    await page.screenshot({ path: join(shots, "licences-phone.png") });

    // From the editor it opens beside the document.
    await page.setViewportSize({ width: 1400, height: 900 });
    await page.getByRole("link", { name: "Back to Cavy" }).click();
    await choose(page, "Start from the example");
    await page.locator("summary", { hasText: "File" }).click();
    await page.screenshot({ path: join(shots, "file-menu.png") });
    const [tab] = await Promise.all([page.waitForEvent("popup"), page.getByRole("link", { name: "Open source licences" }).click()]);
    await tab.getByRole("heading", { name: "Open source licences" }).waitFor();
    await page.locator("main.editor").waitFor();
  },

  async "meets accessibility rules"() {
    const page = await open();
    const found = await audit(page, "first visit");
    await choose(page, "Start from the example");
    await rendered(page);
    found.push(...(await audit(page, "CV")));
    await page.locator("#s1-hide").click();
    await page.locator("#s1-title").scrollIntoViewIfNeeded();
    await page.screenshot({ path: join(shots, "hidden-section.png") });
    found.push(...(await audit(page, "CV with a hidden section")));
    // The open menu covers the form, as it should, but not the header's own buttons.
    await page.locator(".menu summary").click();
    found.push(...(await audit(page, "CV with the menu open", "header")));
    // Some systems have wide fonts, which wrap the buttons. Spacing does the same anywhere.
    for (const spacing of ["", "2px"]) {
      for (const width of [320, 390, 768, 1400]) {
        await page.setViewportSize({ width, height: 900 });
        const wrong = await page.evaluate((spacing) => {
          for (const e of document.querySelectorAll("header, header button, header summary")) e.style.letterSpacing = spacing;
          const box = (e) => e.getBoundingClientRect();
          const menu = box(document.querySelector(".menu-items"));
          const covered = [...document.querySelectorAll("header button, header a, header input")]
            .filter((e) => !e.closest(".menu") && box(e).width > 0)
            .filter((e) => box(e).right > menu.left && box(e).left < menu.right && box(e).bottom > menu.top && box(e).top < menu.bottom);
          const off = menu.left < 0 || menu.right > innerWidth ? ["the menu is off the screen"] : [];
          return off.concat(covered.map((e) => `the menu covers ${e.id || e.textContent}`));
        }, spacing);
        found.push(...wrong.map((w) => `${width}px, spacing "${spacing}": ${w}`));
        if (width === 320) await page.screenshot({ path: join(shots, `menu-narrow${spacing && "-wrapped"}.png`) });
      }
    }
    await page.evaluate(() => document.querySelectorAll("header, header *").forEach((e) => e.style.removeProperty("letter-spacing")));
    await page.keyboard.press("Escape");
    await page.getByRole("button", { name: "Share", exact: true }).click();
    const plainLink = (await page.locator("#share-link").inputValue()).split("share/")[1];
    await page.getByLabel("Protect with a password").check();
    await page.waitForFunction(() => document.querySelector("#share-link")?.value.includes("#2."));
    const link = await page.locator("#share-link").inputValue();
    found.push(...(await audit(page, "share dialog")));
    await page.keyboard.press("Escape");
    await file(page, "Write a cover letter");
    await page.locator("#company").fill("Acme");
    await rendered(page);
    found.push(...(await audit(page, "letter")));
    await toDocuments(page);
    found.push(...(await audit(page, "documents")));
    await page.getByLabel("More for My CV", { exact: true }).click();
    await page.locator(".menu[open]").getByRole("button", { name: "Delete" }).click();
    await page.locator(".notice").waitFor();
    found.push(...(await audit(page, "after deleting")));
    const locked = await open({}, link);
    await locked.locator("#password").fill("wrong");
    await locked.keyboard.press("Enter");
    await locked.locator("#password-problem").waitFor();
    found.push(...(await audit(locked, "locked CV")));
    const shared = await open({}, site + "share/" + plainLink);
    await rendered(shared);
    found.push(...(await audit(shared, "shared CV")));
    assert.deepEqual([...new Set(found)], []);
  },

  async "works on a phone"() {
    // Firefox can only imitate the size.
    const touch = engine === "firefox" ? {} : { isMobile: true, hasTouch: true, deviceScaleFactor: 2 };
    const page = await open({ viewport: { width: 390, height: 844 }, colorScheme: "light", ...touch });
    await choose(page, "Start from the example");
    await page.waitForTimeout(300);
    await page.screenshot({ path: join(shots, "phone-edit.png") });
    const wide = await page.evaluate(() => document.documentElement.scrollWidth > innerWidth || document.querySelector("#form").scrollWidth > innerWidth);
    assert.equal(wide, false, "the page scrolls sideways");
    await page.getByRole("button", { name: "Preview" }).click();
    await rendered(page);
    await page.waitForTimeout(300);
    await page.screenshot({ path: join(shots, "phone-preview.png") });
    // Tapping the page goes back to the form.
    const sheet = await page.locator(".sheet").first().boundingBox();
    const at = [sheet.x + sheet.width * 0.2, sheet.y + sheet.height * 0.064];
    await (engine === "firefox" ? page.mouse.click(...at) : page.touchscreen.tap(...at));
    await page.waitForFunction(() => document.activeElement.id === "name");
    await toDocuments(page);
    await page.screenshot({ path: join(shots, "phone-documents.png") });
    await page.getByRole("link", { name: "More by craftwork4498" }).scrollIntoViewIfNeeded();
    assert.equal(await page.getByRole("link", { name: "Cavy on GitHub" }).getAttribute("href"), "https://github.com/craftwork4498/cavy");
    await page.screenshot({ path: join(shots, "phone-footer.png") });
  },
};

// Run only the tests whose names contain the words given, if any.
const only = process.argv.slice(2).join(" ");

// Each test has its own browser context, so they can run together. Not all at
// once: every page runs a Typst engine, which takes a lot of memory.
const waiting = Object.entries(tests).filter(([name]) => name.includes(only));
async function work() {
  for (let next = waiting.shift(); next; next = waiting.shift()) {
    const [name, test] = next;
    const contexts = [];
    try {
      await opened.run(contexts, test);
      console.log(`ok   ${name}`);
    } catch (e) {
      failed++;
      console.log(`FAIL ${name}\n${e.stack}`);
    }
    await Promise.all(contexts.map((c) => c.close().catch(() => {})));
  }
}
await Promise.all(Array.from({ length: 6 }, work));
const unexpected = problems.filter((p) => !expected.some((e) => e.test(p)));
if (unexpected.length) {
  failed++;
  console.log(`FAIL errors in the page:\n${[...new Set(unexpected)].join("\n")}`);
}
await browser.close();
server.close();
rmSync(temp, { recursive: true });
process.exit(failed ? 1 : 0);
