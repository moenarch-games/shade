// Opens the built page (or --url) in headless Chromium at the first room of --seed, steps into the
// wall and out of it with the keyboard, has the room solved, goes on to the next one and to another
// seed's, and saves pictures. With --room it only has that room solved, by "Show me the way", and goes on
// to the next: for the rooms in which something moves.
//
//   scripts/build-web.sh && node scripts/check-web.mjs OUT [--url URL] [--renderer webgl2] [--seed 1] [--room 1]
//
// Needs Playwright: `npm install --no-save playwright`, or its path in PLAYWRIGHT. Chromium draws
// with its software renderer, a second or more a frame: this takes some minutes and shows that the
// page loads, draws and plays, not how fast.
import { createServer } from "node:http";
import { mkdir, readFile } from "node:fs/promises";
import path from "node:path";

const { chromium } = await import(process.env.PLAYWRIGHT ?? "playwright");
const [out, ...rest] = process.argv.slice(2);
const option = (name) => (rest.includes(name) ? rest[rest.indexOf(name) + 1] : undefined);
if (!out) {
  console.error("usage: node scripts/check-web.mjs OUT [--url URL] [--renderer webgl2] [--seed 1] [--room 1]");
  process.exit(2);
}
await mkdir(out, { recursive: true });

const root = path.resolve(import.meta.dirname, "../web/dist");
const types = { ".html": "text/html", ".js": "text/javascript", ".wasm": "application/wasm" };
const server = createServer(async (request, response) => {
  const name = new URL(request.url, "http://localhost").pathname;
  const file = path.join(root, name === "/" ? "index.html" : name);
  const body = file.startsWith(root + path.sep) && (await readFile(file).catch(() => null));
  if (!body) return response.writeHead(404).end();
  response.writeHead(200, { "content-type": types[path.extname(file)] ?? "application/octet-stream" });
  response.end(body);
});
let url = option("--url");
if (!url) {
  await new Promise((resolve) => server.listen(0, "127.0.0.1", resolve));
  url = `http://127.0.0.1:${server.address().port}/`;
}
const seed = Number(option("--seed") ?? 1);
const room = Number(option("--room") ?? 1);
url += `?renderer=${option("--renderer") ?? "webgl2"}&seed=${seed}&room=${room}`;

const browser = await chromium.launch({ args: ["--use-angle=swiftshader", "--enable-unsafe-swiftshader", "--ignore-gpu-blocklist"] });
const page = await browser.newPage({ viewport: { width: 960, height: 540 } });
const problems = [];
page.on("console", (m) => {
  console.log(`[${m.type()}] ${m.text()}`);
  if (m.type() === "error") problems.push(m.text());
});
page.on("pageerror", (error) => {
  if (!String(error).includes("Using exceptions for control flow")) problems.push(String(error));
});
page.on("requestfailed", (request) => problems.push(`failed: ${request.url()}`));
page.on("response", (r) => r.status() >= 400 && problems.push(`${r.status()}: ${r.url()}`));

const state = () => page.evaluate(() => JSON.parse(window.shade ?? "null"));
const until = async (what, test, seconds = 120) => {
  const end = Date.now() + seconds * 1000;
  for (;;) {
    const now = await state().catch(() => null);
    if (now && test(now)) return now;
    const failed = await page.locator("body[data-failed] #note").textContent({ timeout: 100 }).catch(() => null);
    if (failed) throw new Error(failed);
    if (Date.now() > end) throw new Error(`timed out: ${what}; ${JSON.stringify(now)}`);
    await page.waitForTimeout(250);
  }
};
const picture = (name) => page.screenshot({ path: path.join(out, `${name}.png`), timeout: 120_000 });

const press = async (button) => {
  const at = (await state()).buttons[button];
  if (!at) throw new Error(`no button ${button}`);
  await page.mouse.click(...at, { delay: 20 });
};
// Holds keys until the game is where it should be.
const hold = async (keys, what, test) => {
  for (const key of keys) await page.keyboard.down(key);
  try {
    return await until(what, test, 60);
  } finally {
    for (const key of keys) await page.keyboard.up(key);
  }
};
const brief = (s) => JSON.stringify({ ...s, buttons: undefined });

try {
  const start = Date.now();
  await page.goto(url);
  const loaded = await until("the first frames", (s) => s.ticks > 5);
  console.log(`loaded in ${Date.now() - start} ms:`, brief(loaded));
  await picture("loaded");
  if (loaded.seed !== seed || loaded.room !== room) throw new Error(`asked for seed ${seed}, room ${room}`);

  if (room === 1) {
    // By hand: to the back wall, into it, along it, and out again somewhere else.
    // Something may stand before it: then past that, sideways.
    const stuck = (from, where) => {
      let last = from;
      return (s) => {
        if (s.ticks < last.ticks + 20) return false;
        const still = where(s).every((x, i) => Math.abs(x - where(last)[i]) < 0.05);
        last = s;
        return still;
      };
    };
    const stands = stuck(loaded, (s) => s.at);
    const before = await hold(["KeyW"], "the wall or a thing before it", (s) => s.can_cross || stands(s));
    if (!before.can_cross) await hold(["KeyW", "KeyD"], "the wall past the thing", (s) => s.can_cross);
    await page.keyboard.press("KeyF", { delay: 30 });
    const inside = await until("stepping in", (s) => s.mode === "wall" && s.grounded);
    await picture("in-the-wall");
    const ran = (s) => Math.abs(s.on_wall[0] - inside.on_wall[0]) > 0.4 && s.can_cross;
    const ways = inside.on_wall[0] > 3 ? ["KeyA", "KeyD"] : ["KeyD", "KeyA"];
    const blocked = stuck(inside, (s) => s.on_wall);
    const run = await hold([ways[0]], "running", (s) => ran(s) || blocked(s));
    if (!ran(run)) await hold([ways[1]], "running the other way", ran);
    await page.keyboard.press("KeyF", { delay: 30 });
    const out_again = await until("stepping out", (s) => s.mode === "room");
    console.log("stepped in and out by hand:", brief(out_again));
  }

  // The room's own solution, played through the same input as a player's.
  const clock = Date.now();
  await press('Action("room.show")');
  const shown = await until("the solution", (s) => s.shown && s.ticks > 5);
  if (room !== 1) {
    // A picture at every step into the wall and out of it, and one of the way in between.
    let mode = "room";
    for (let i = 1; ; i++) {
      const now = await until("the next step of the way", (s) => s.solved || s.mode !== mode, 600);
      if (now.solved) break;
      mode = now.mode;
      await picture(`way-${i}-${mode}`);
      if (mode === "wall") {
        await page.waitForTimeout(4000);
        await picture(`way-${i}-on`);
      }
    }
  }
  const solved = await until("getting out", (s) => s.solved, 600);
  const speed = (solved.ticks - shown.ticks) / 60 / ((Date.now() - clock) / 1000);
  console.log(`solved, at ${speed.toFixed(2)} of real time:`, brief(solved));
  await picture("solved");
  const next = await until("the next room", (s) => s.room === room + 1 && s.ticks > 5);
  console.log("the next room:", brief(next));
  await picture("next");
  if (room === 1) {
    await press('Action("room.new")');
    const another = await until("another seed's room", (s) => s.seed !== seed && s.ticks > 5);
    console.log("another seed:", brief(another));
    await picture("another");
  }
} catch (error) {
  problems.push(String(error));
  await picture("failed").catch(() => {});
} finally {
  await browser.close();
  server.close();
}
if (problems.length) {
  console.error("problems:\n" + problems.join("\n"));
  process.exit(1);
}
console.log("ok");
