// Browser checks of the built site in dist/. Run with `mise run e2e`.
// Screenshots go to e2e/shots/.
import assert from "node:assert/strict";
import { execFileSync } from "node:child_process";
import { createReadStream, existsSync, mkdirSync, mkdtempSync, readFileSync, rmSync, statSync, writeFileSync } from "node:fs";
import { createServer } from "node:http";
import { tmpdir } from "node:os";
import { join, normalize } from "node:path";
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
  page.setDefaultTimeout(15000);
  // Reloading cancels downloads, which Firefox reports as an error.
  const report = (text) => text.includes("NS_BINDING_ABORTED") || problems.push(text);
  page.on("pageerror", (e) => report(String(e)));
  page.on("console", (m) => m.type() === "error" && report(m.text()));
  await page.goto(url);
  return page;
}

const choose = (page, name) => page.locator("dialog").getByRole("button", { name }).click();
const rendered = (page) => page.locator(".page").first().waitFor();
const saved = (page) => page.evaluate(() => JSON.parse(localStorage.getItem("cavy.cv")));
const file = (page, name) => page.locator("summary").click().then(() => page.locator(".menu-items").getByRole("button", { name }).click());

async function download(page, action) {
  const [d] = await Promise.all([page.waitForEvent("download"), action()]);
  const path = join(temp, d.suggestedFilename());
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
    await page.waitForFunction(() => JSON.parse(localStorage.getItem("cavy.cv")).sections[0].title === "Skills");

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
    assert.match(path, /Round-Trip\.cavy\.json$/);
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
    assert.equal(await saved(other), null);
    await other.getByRole("button", { name: "Edit a copy" }).click();
    await other.waitForURL(site);
    assert.equal(await other.locator("#name").inputValue(), "Sam Taylor");
    // Opening it again must not silently replace the visitor's own work.
    await other.goto(link);
    await other.getByRole("button", { name: "Edit a copy" }).click();
    await other.getByText("Replace your own CV?").waitFor();

    const broken = await open({}, link.slice(0, 200));
    await broken.getByText("This link is incomplete").waitFor();
    assert.ok(requests.every((r) => !r.includes(link.slice(-40))), "CV data reached the server");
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
