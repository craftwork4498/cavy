// Runs the Typst engine (crates/cavy-worker) away from the page, so typing never
// waits for a render. Every request gets exactly one reply.
//
// In:  {type: "init", engine, size, fonts}, then {type: "svg" | "pdf", files}
// Out: {type: "progress", value}, {type: "ready"},
//      {type: "svg", pages, marks}, {type: "pdf", bytes}, {type: "error", of, message}

let engine; // The exports of a running instance.
let module;
let fonts;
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
    const bytes = run(data.type === "pdf" ? "render_pdf" : "render_svg", data.files);
    if (data.type === "pdf") {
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

async function init({ engine: url, size, fonts: urls }) {
  const get = async (u) => {
    const r = await fetch(u);
    if (!r.ok) throw new Error(`${r.status} for ${u}`);
    return r;
  };
  const loadFonts = Promise.all(urls.map(async (u) => new Uint8Array(await (await get(u)).arrayBuffer())));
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
  fonts = await loadFonts;
  await start();
}

async function start() {
  engine = (await WebAssembly.instantiate(module, {})).exports;
  for (const font of fonts) {
    write(font);
    engine.add_font();
  }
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
