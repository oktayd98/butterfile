// Servers that ask questions, deciding about existing files, and closing during a transfer.
// First: cargo tauri build --no-bundle --features demo-server and cargo build --release -p butterfile-test-server
// Usage (from the repository root): node app/e2e/safety.mjs . <screenshot folder>
import { spawn } from "node:child_process";
import net from "node:net";
import { mkdirSync, mkdtempSync, rmSync, truncateSync, utimesSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { createInterface } from "node:readline";
import { join, resolve } from "node:path";
import { drive, wait } from "./app.mjs";
const root = resolve(process.argv[2]), out = resolve(process.argv[3]);
const local = mkdtempSync(join(tmpdir(), "bf-safe-")).replaceAll("\\", "/");
const server = spawn(root + "/target/release/butterfile-test-server.exe", ["40", "code"], { stdio: ["ignore", "pipe", "inherit"] });
const address = await new Promise((r) => createInterface({ input: server.stdout }).once("line", r));
// Lets the server stop answering without closing the connection.
const live = new Set();
const proxy = net.createServer((a) => { const b = net.connect(+address.split(" ")[0].split(":")[1], "127.0.0.1"); a.pipe(b).pipe(a); for (const [x, y] of [[a, b], [b, a]]) { live.add(x); x.on("error", () => {}); x.on("close", () => y.destroy()); } });
await new Promise((r) => proxy.listen(0, "127.0.0.1", r));
const env = { BUTTERFILE_TEST_SERVER: `127.0.0.1:${proxy.address().port} ${address.split(" ")[1]}` };
const listed = `[...document.querySelectorAll(".list .row:not([hidden])")].map(e=>e.innerText.replace(/\\s+/g," "))`;

const close = ({ c }) => Promise.race([wait(400), c.evaluate(`document.querySelector("[aria-label=Close]").click()`).catch(() => {})]);
const stopAndClose = async ({ app, click }) => { await click("dialog button", "Stop and close"); for (let i = 0; i < 200 && app.exitCode === null; i++) await wait(50); };
const overwrite = async ({ invoke, click, has }) => { await invoke("upload", { server: "demo-1", paths: [local + "/index.html"], to: "/site" }); await click(".acts button", "Choose"); await click("dialog button", "Overwrite"); await has(" left"); };
const logIn = async ({ has, type, click, until }) => {
  await click(".server", "web-01"); await click("dialog button", "Trust and connect"); await has("Verification code:");
  await until(`document.activeElement.matches("dialog input")`, "the answer has the focus"); await type("123456"); await click("dialog button", "Log in"); await has("big-10000");
  await click(".row", "site", 2); await has("index.html");
};

await drive(root, out, env, async (page) => {
  const { app, c, shot, until, has, type, click, invoke, ok } = page;
  // giving up, a wrong code, the right code
  await click(".server", "web-01"); await click("dialog button", "Trust and connect"); await has("Verification code:"); await shot("70-code");
  await click("dialog button", "Cancel"); await until(`!document.querySelector("dialog")`, "closed"); await wait(200); ok(await c.evaluate(`!document.querySelector(".toast")`), "giving up the login is not an error");
  await click(".server", "web-01"); await has("Verification code:"); await type("000000"); await click("dialog button", "Log in"); await has("it accepts"); await shot("71-refused"); ok(true, "a wrong code is refused, with the ways to log in");
  await click(".server", "web-01"); await has("Verification code:"); await type("123456"); await click("dialog button", "Log in"); await has("big-10000"); ok(true, "logs in with the saved password and a code");
  await click(".row", "site", 2); await has("index.html");

  // files that exist: skip, only older, all
  const site = local + "/site"; mkdirSync(site); for (const name of ["index.html", "çalışma günlüğü.txt", "new.txt"]) writeFileSync(`${site}/${name}`, "mine, " + name);
  utimesSync(site + "/index.html", 1e9, 1e9);
  const send = () => invoke("upload", { server: "demo-1", paths: [site], to: "/" });
  const sizeOf = async (name) => (await c.evaluate(listed)).find((row) => row.startsWith(name));
  const before = await sizeOf("index.html");
  await click(".tabs button", "Transfers"); await send(); await click(".acts button", "Choose"); await has("2 files already exist there"); await shot("72-conflict");
  await click("dialog button", "Decide later"); await wait(200); await click(".acts button", "Choose"); await click("dialog button", "Skip these files"); await has("1 file uploaded, 2 files skipped"); ok((await sizeOf("index.html")) === before, "skipping leaves the files alone");
  await c.evaluate(`document.querySelector(".all .acts button:last-child").click()`);
  await send(); await click(".acts button", "Choose"); await click("dialog button", "Overwrite older files only"); await has("1 file skipped"); await click(".bar [aria-label^=Refresh], .bar [title^=Refresh]"); await wait(700);
  ok((await sizeOf("index.html")) === before && (await sizeOf("çalışma")).includes(" 32 B"), `only the older file is overwritten: ${await sizeOf("çalışma")}`); await shot("73-newer");

  // closing during an upload
  writeFileSync(local + "/index.html", ""); truncateSync(local + "/index.html", 1500 * 2 ** 20);
  await overwrite(page);
  await close(page); await has("1 transfer still running"); await shot("74-close"); await click("dialog button", "Keep open"); await wait(300); ok(app.exitCode === null && (await c.evaluate(`document.body.innerText.includes(" left")`)), "Keep open keeps the app and the transfer");
  await close(page); await stopAndClose(page); ok(app.exitCode === 0, "Stop and close closes the app");
});
await wait(1500);
await drive(root, out, env, async (page) => {
  await logIn(page); await wait(300); const rows = await page.c.evaluate(listed);
  page.ok(!rows.some((r) => r.includes("butterfile-part")) && rows.some((r) => /^index\.html .* 36 B/.test(r)), "the server still has the old file, and nothing unfinished: " + rows.filter((r) => r.startsWith("index")).join());
  await page.click(".tabs button", "Transfers"); await overwrite(page); for (const socket of live) { socket.unpipe(); socket.pause(); }
  await close(page); await stopAndClose(page); page.ok(page.app.exitCode === 0, "closes although the server no longer answers");
});
server.kill(); for (const socket of live) socket.destroy(); proxy.close(); rmSync(local, { recursive: true });
