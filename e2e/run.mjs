// Browser checks of the built site in dist/. Run with `mise run e2e`.
// Screenshots go to e2e/shots/.
import assert from "node:assert/strict";
import { execFileSync } from "node:child_process";
import { createDecipheriv, pbkdf2Sync } from "node:crypto";
import { createReadStream, existsSync, mkdirSync, mkdtempSync, readFileSync, rmSync, statSync, writeFileSync } from "node:fs";
import { createServer } from "node:http";
import { tmpdir } from "node:os";
import { join, normalize } from "node:path";
import { inflateRawSync } from "node:zlib";
import { firefox } from "playwright";

const root = new URL("..", import.meta.url).pathname;
const shots = join(root, "e2e/shots");
const temp = mkdtempSync(join(tmpdir(), "cavy-e2e-"));
mkdirSync(shots, { recursive: true });

// Serve under a sub-path, like GitHub Pages, and record what is asked for.
const types = { html: "text/html", js: "text/javascript", wasm: "application/wasm", css: "text/css", svg: "image/svg+xml", ttf: "font/ttf" };
const requests = [];
const server = createServer((req, res) => {
  requests.push(req.url);
  let path = new URL(req.url, "http://x").pathname;
  if (path.endsWith("/")) path += "index.html";
  const file = join(root, "dist", normalize(path.replace(/^\/cavy\//, "/")));
  if (!path.startsWith("/cavy/") || !existsSync(file) || !statSync(file).isFile()) return res.writeHead(404).end();
  res.writeHead(200, { "Content-Type": types[file.split(".").pop()] ?? "application/octet-stream" });
  createReadStream(file).pipe(res);
});
await new Promise((done) => server.listen(0, "127.0.0.1", done));
const site = `http://127.0.0.1:${server.address().port}/cavy/`;

const browser = await firefox.launch();
const problems = [];
let failed = 0;

async function open(options = {}, url = site) {
  const context = await browser.newContext({ viewport: { width: 1400, height: 900 }, colorScheme: "dark", acceptDownloads: true, ...options });
  const page = await context.newPage();
  // Generous, as the tests share the processor and CI machines are slow.
  page.setDefaultTimeout(30000);
  // Reloading cancels downloads, which Firefox reports as an error.
  const report = (text) => text.includes("NS_BINDING_ABORTED") || problems.push(text);
  page.on("pageerror", (e) => report(String(e)));
  page.on("console", (m) => m.type() === "error" && report(m.text()));
  await page.goto(url);
  return page;
}

const choose = (page, name) => page.locator(".choices").getByRole("button", { name }).click();
const rendered = (page) => page.locator(".page").first().waitFor();
const saved = (page) => page.evaluate(() => JSON.parse(localStorage.getItem("cavy.doc." + location.hash.slice(6)) ?? "null")).then((d) => d?.cv ?? d?.letter ?? null);
const toDocuments = (page) => page.getByRole("link", { name: "Documents" }).click();
const titles = (page) => page.locator(".doc-open strong").allTextContents();
const more = async (page, title, action) => {
  await page.getByLabel(`More for ${title}`, { exact: true }).click();
  await page.locator(".menu[open]").getByRole("button", { name: action }).click();
};
const file = (page, name) => page.locator("summary").click().then(() => page.locator(".menu-items").getByRole("button", { name }).click());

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
  return execFileSync("pdftotext", ["-layout", path, "-"], { encoding: "utf8" });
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
    await page.waitForFunction(() => document.querySelector("#name").value === "Zoë #1 *Test*");
    await page.keyboard.press("Control+Shift+z");
    await page.waitForFunction(() => document.querySelector("#name").value === "Zoë #1 *Test*abc");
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
    await page.locator("#s0-e0-r0-b2").waitFor();
    assert.deepEqual(await bullets(), ["one &twothree", "four", "five"]);
    await page.locator("#s0-e0-r0-b1").selectText();
    await page.keyboard.press("Control+b");
    assert.equal((await bullets())[1], "**four**");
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
    await page.locator("section.card:not(.nested)").nth(4).locator(".grip").first().dragTo(page.locator("section.card:not(.nested)").nth(1).locator(".section-title"));
    await page.waitForFunction(() => document.querySelector("#s0-title").value === "Skills");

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
    const [chooser] = await Promise.all([other.waitForEvent("filechooser"), choose(other, "Open a Cavy file")]);
    await chooser.setFiles(path);
    await other.waitForFunction(() => document.querySelector("#name").value === "Round Trip");
    assert.deepEqual(await saved(other), JSON.parse(readFileSync(path, "utf8")));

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
    await other.getByRole("link", { name: "Documents" }).click();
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
      await page.waitForFunction((not) => document.querySelector("#share-link").value.includes("/share/#2.") && document.querySelector("#share-link").value !== not, not);
      return field.inputValue();
    };
    await page.getByLabel("Protect with a password").check();
    const start = Date.now();
    const first = await ready();
    console.log(`   encrypted after ${Date.now() - start} ms, ${first.length} characters against ${plain.length}`);
    assert.match(await page.locator("#share-password").inputValue(), /^[a-z2-9]{4}-[a-z2-9]{4}-[a-z2-9]{4}$/);
    await page.screenshot({ path: join(shots, "share-password.png") });

    await page.locator("#share-password").fill(" ");
    await page.waitForFunction(() => document.querySelector("#share-link").value === "");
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
    await page.waitForFunction(() => document.querySelector("#doc-title").value === "Engineer copy");
    await page.locator("#doc-title").fill("Research");
    // A change in one shows in the other.
    await page.locator("#contact-1").fill("01234 567890");
    await toDocuments(page);
    assert.deepEqual(await titles(page), ["Research", "Engineer"]);
    assert.equal(await page.locator("#contact-1").inputValue(), "01234 567890");
    await page.screenshot({ path: join(shots, "documents.png") });
    await page.getByRole("link", { name: "Engineer" }).click();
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
    await page.getByRole("link", { name: "Engineer" }).click();
    assert.equal(await page.locator("#name").inputValue(), "A. Example");
    await page.getByRole("button", { name: "Use my shared details" }).click();
    await page.waitForFunction(() => document.querySelector("#name").value === "Ada B. Example");
    await page.keyboard.press("Control+z");
    await page.waitForFunction(() => document.querySelector("#name").value === "A. Example");

    // Back works, and the last document reopens by itself.
    await toDocuments(page);
    await page.goBack();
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
    await page.waitForFunction(() => document.querySelector("#doc-title").value === "Acme & Co: Engineer");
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
    await page.waitForFunction(() => document.querySelector("#doc-title").value === "My letter copy");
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
    const [chooser] = await Promise.all([other.waitForEvent("filechooser"), choose(other, "Open a Cavy file")]);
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
    await page.waitForFunction(() => document.querySelector("#name").value === "Ada Example");
    await page.getByText("changed in another tab").waitFor();
    await other.locator("#profile").fill("Hello");
    await page.getByRole("button", { name: "Load the latest" }).click();
    await page.waitForFunction(() => document.querySelector("#profile")?.value === "Hello");
  },

  async "works on a phone"() {
    const page = await open({ viewport: { width: 390, height: 844 }, colorScheme: "light" });
    await choose(page, "Start from the example");
    await page.waitForTimeout(300);
    await page.screenshot({ path: join(shots, "phone-edit.png") });
    const wide = await page.evaluate(() => document.documentElement.scrollWidth > innerWidth || document.querySelector("#form").scrollWidth > innerWidth);
    assert.equal(wide, false, "the page scrolls sideways");
    await page.getByRole("button", { name: "Preview" }).click();
    await rendered(page);
    await page.waitForTimeout(300);
    await page.screenshot({ path: join(shots, "phone-preview.png") });
    await toDocuments(page);
    await page.screenshot({ path: join(shots, "phone-documents.png") });
    await page.getByRole("link", { name: "More by craftwork4498" }).scrollIntoViewIfNeeded();
    assert.equal(await page.getByRole("link", { name: "Cavy on GitHub" }).getAttribute("href"), "https://github.com/craftwork4498/cavy");
    await page.screenshot({ path: join(shots, "phone-footer.png") });
  },
};

// Each test has its own browser context, so they can run together.
await Promise.all(
  Object.entries(tests).map(async ([name, test]) => {
    try {
      await test();
      console.log(`ok   ${name}`);
    } catch (e) {
      failed++;
      console.log(`FAIL ${name}\n${e.stack}`);
    }
  }),
);
if (problems.length) {
  failed++;
  console.log(`FAIL errors in the page:\n${[...new Set(problems)].join("\n")}`);
}
await browser.close();
server.close();
rmSync(temp, { recursive: true });
process.exit(failed ? 1 : 0);
