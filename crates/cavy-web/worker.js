// Runs a wasm module away from the page, so typing never waits for it: the Typst engine
// (crates/cavy-worker), or the spelling checker (crates/cavy-speller) in a worker of its
// own. Every request gets exactly one reply.
//
// In:  {type: "init", engine, size, fonts}, then {type: "svg" | "pdf", files, fonts}
//      or {type: "init", engine, size, english}, then {type: "check", files}
// Out: {type: "progress", value}, {type: "ready"}, {type: "svg", pages, marks},
//      {type: "pdf", bytes}, {type: "check", found}, {type: "error", of, message}

let engine; // The exports of a running instance.
let module;
const fonts = new Map(); // By address.
let english;
let started;

self.onmessage = async ({ data }) => {
  if (data.type === "init") {
    started = load(data);
    try {
      await started;
      postMessage({ type: "ready" });
    } catch (e) {
      postMessage({ type: "error", of: "init", message: String(e) });
    }
    return;
  }
  try {
    await started;
  } catch {
    return; // Already reported.
  }
  try {
    const calls = { svg: "render_svg", pdf: "render_pdf", check: "check" };
    if (data.fonts) await addFonts(data.fonts);
    const bytes = run(calls[data.type], data.files);
    if (data.type === "check") {
      postMessage({ type: "check", found: new TextDecoder().decode(bytes) });
    } else if (data.type === "pdf") {
      postMessage({ type: "pdf", bytes }, [bytes.buffer]);
    } else {
      postMessage({ type: "svg", ...JSON.parse(new TextDecoder().decode(bytes)) });
    }
  } catch (e) {
    // After a crash the instance can't be trusted, so start a fresh one.
    if (e instanceof WebAssembly.RuntimeError) await start();
    postMessage({ type: "error", of: data.type, message: e.message });
  }
};

// A large download over a poor connection may need a few goes.
async function load(data) {
  for (const wait of [1000, 4000]) {
    try {
      return await init(data);
    } catch {
      await new Promise((done) => setTimeout(done, wait));
    }
  }
  return init(data);
}

async function init({ engine: url, size, fonts: urls = [], english: kind }) {
  english = kind;
  const loadFonts = fetchFonts(urls);
  // A failure is dealt with where this is awaited. Until then, don't call it unhandled.
  loadFonts.catch(() => {});
  const response = await get(url);
  let received = 0;
  let reported = 0;
  const counted = response.body.pipeThrough(
    new TransformStream({
      transform(chunk, controller) {
        received += chunk.length;
        const value = Math.min(received / size, 1);
        if (value - reported >= 0.01) {
          reported = value;
          postMessage({ type: "progress", value });
        }
        controller.enqueue(chunk);
      },
    }),
  );
  // Compiles while it downloads.
  module = await WebAssembly.compileStreaming(
    new Response(counted, { headers: { "Content-Type": "application/wasm" } }),
  );
  await loadFonts;
  await start();
}

async function get(url) {
  const r = await fetch(url);
  if (!r.ok) throw new Error(`${r.status} for ${url}`);
  return r;
}

// Fetch any fonts we don't have, then call `added` with each.
async function fetchFonts(urls, added = () => {}) {
  const wanted = urls.filter((u) => !fonts.has(u));
  const data = await Promise.all(wanted.map(async (u) => new Uint8Array(await (await get(u)).arrayBuffer())));
  wanted.forEach((u, i) => {
    if (fonts.has(u)) return; // Another request fetched it meanwhile.
    fonts.set(u, data[i]);
    added(data[i]);
  });
}

function addFont(font) {
  write(font);
  engine.add_font();
}

// A document may use a font that hasn't been needed before.
async function addFonts(urls) {
  try {
    await fetchFonts(urls, addFont);
  } catch {
    throw new Error("the font couldn't be downloaded. Check your connection, then make any change to try again");
  }
}

async function start() {
  // Libraries in the checker mention parts of the browser that they never use.
  const imports = {};
  for (const { module: from, name } of WebAssembly.Module.imports(module)) {
    (imports[from] ??= {})[name] = () => {
      throw new Error(`${name} is missing`);
    };
  }
  engine = (await WebAssembly.instantiate(module, imports)).exports;
  if (english) {
    write(new TextEncoder().encode(english));
    engine.start();
  }
  for (const font of fonts.values()) addFont(font);
}

function write(bytes) {
  const at = engine.input(bytes.length);
  new Uint8Array(engine.memory.buffer, at, bytes.length).set(bytes);
}

function run(call, files) {
  write(new TextEncoder().encode(files));
  const length = engine[call]();
  const bytes = new Uint8Array(engine.memory.buffer, engine.output(), Math.abs(length)).slice();
  if (length < 0) throw new Error(new TextDecoder().decode(bytes));
  return bytes;
}
