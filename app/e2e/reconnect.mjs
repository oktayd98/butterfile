// Lost connection, changed host key, adding a server, and memory.
// First: cargo tauri build --no-bundle --features demo-server and cargo build --release -p butterfile-test-server
// Usage (from the repository root): node app/e2e/reconnect.mjs . <screenshot folder>
import { spawn, execFileSync } from "node:child_process";
import net from "node:net";
import { createInterface } from "node:readline";
import { writeFileSync, mkdirSync, rmSync } from "node:fs";
import { tmpdir } from "node:os";
import { resolve } from "node:path";
import { pathToFileURL } from "node:url";
const root = resolve(process.argv[2]), out = resolve(process.argv[3]);
mkdirSync(out, { recursive: true });
const { connect } = await import(pathToFileURL(root + "/app/e2e/cdp.mjs"));
const startServer = async () => { const p = spawn(root + "/target/release/butterfile-test-server.exe", { stdio: ["ignore", "pipe", "inherit"] }); return [p, await new Promise((r) => createInterface({ input: p.stdout }).once("line", r))]; };
let [server, address] = await startServer();
let target = +address.split(" ")[0].split(":")[1], refuse = false; const live = new Set();
const proxy = net.createServer((a) => { if (refuse) return a.destroy(); const b = net.connect(target, "127.0.0.1"); a.pipe(b).pipe(a); live.add(a); for (const [x, y] of [[a, b], [b, a]]) { x.on("error", () => {}); x.on("close", () => { live.delete(a); y.destroy(); }); } });
await new Promise((r) => proxy.listen(0, "127.0.0.1", r));
process.env.BUTTERFILE_TEST_SERVER = `127.0.0.1:${proxy.address().port} ${address.split(" ")[1]}`;
const app = spawn(root + "/target/release/butterfile.exe", { stdio: "inherit", env: { ...process.env, WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS: "--remote-debugging-port=9333" } });
const wait = (ms) => new Promise((r) => setTimeout(r, ms));
let c;
try {
  c = await connect(9333);
  const errors = [];
  c.on("Runtime.exceptionThrown", (p) => errors.push(p.exceptionDetails.exception?.description ?? p.exceptionDetails.text));
  c.on("Runtime.consoleAPICalled", (p) => ["error", "warning"].includes(p.type) && errors.push(p.args.map((a) => a.value ?? a.description).join(" ")));
  c.on("Log.entryAdded", (p) => errors.push(p.entry.text + " " + (p.entry.url ?? "")));
  await c.send("Runtime.enable"); await c.send("Log.enable");
  const shot = async (n) => writeFileSync(`${out}/${n}.png`, Buffer.from((await c.send("Page.captureScreenshot", { format: "png" })).data, "base64"));
  const until = async (e, what = e) => { for (let i = 0; i < 100; i++) { if (await c.evaluate(e).catch(() => false)) return; await wait(50); } await shot("error"); throw new Error("did not happen: " + what); };
  const has = (t) => until(`document.body.innerText.includes(${JSON.stringify(t)})`, t);
  const click = async (sel, text, n = 1) => {
    const f = `[...document.querySelectorAll(${JSON.stringify(sel)})].find(e => !e.hidden && ${text ? `e.innerText.trim().includes(${JSON.stringify(text)})` : "true"})`;
    await until(`!!(${f})`, sel + " " + text);
    const p = await c.evaluate(`(() => { const b = (${f}).getBoundingClientRect(); return { x: b.x + Math.min(b.width / 2, 60), y: b.y + b.height / 2 } })()`);
    for (let k = 1; k <= n; k++) for (const type of ["mousePressed", "mouseReleased"]) await c.send("Input.dispatchMouseEvent", { type, ...p, button: "left", clickCount: k });
    return p;
  };
  const mouse = (type, x, y, extra = {}) => c.send("Input.dispatchMouseEvent", { type, x, y, button: "left", buttons: 1, ...extra });
  const type = (text) => c.send("Input.insertText", { text });
  const enter = () => c.evaluate(`for (const t of ["keydown","keyup"]) document.activeElement.dispatchEvent(new KeyboardEvent(t,{key:"Enter",keyCode:13,bubbles:true}))`);
  const invoke = (cmd, args) => c.evaluate(`window.__TAURI_INTERNALS__.invoke(${JSON.stringify(cmd)}, ${JSON.stringify(args)})`);
  const rows = () => c.evaluate(`[...document.querySelectorAll(".row:not([hidden])[role=option]")].sort((a,b)=>+a.id.slice(4)-+b.id.slice(4)).map(e=>e.children[0].innerText)`);
  const ok = (cond, what) => { console.log(cond ? "ok  " : "FAIL", what); if (!cond) process.exitCode = 1; };


  const T0 = performance.now();
  await click(".server", "web-01"); await click("dialog button", "Güven ve bağlan"); await has("big-50000");
  await until(`document.querySelector(".xterm-rows")?.innerText.includes("demo@server")`);
  await click(".row", "site", 2); await has("index.html"); await click(".row", "index.html");
  const mem = () => { const m = JSON.parse(execFileSync("powershell", ["-NoProfile", "-ExecutionPolicy", "Bypass", "-File", root + "/app/e2e/memory.ps1", "-Root", app.pid], { encoding: "utf8" })); return m.private_mb + " MB (" + m.processes.map((x) => x.type + " " + x.private_mb).join(", ") + ")"; };
  // lose the connection, then recover without help
  refuse = true; for (const k of live) k.destroy();
  await has("bağlantısı koptu"); await has("deneme 2/3"); await shot("9-lost"); refuse = false;
  await until(`!document.body.innerText.includes("bağlantısı koptu")`, "reconnect");
  ok(await c.evaluate(`document.querySelector(".row.selected")?.innerText.includes("index.html")`), "reconnected without help, selection kept");
  await until(`document.querySelector(".xterm-rows").innerText.split("demo@server").length>=3`, "terminal reopened"); ok(true, "terminal reopened");
  // change the host key
  const old = server; [server, address] = await startServer(); target = +address.split(" ")[0].split(":")[1]; old.kill(); for (const k of live) k.destroy();
  await has("kimliği değişmiş"); await shot("10-changed");
  ok(await c.evaluate(`[...document.querySelectorAll("dialog button")].find(b=>b.innerText.includes("Yeni anahtarı")).disabled`), "cannot be saved without confirming");
  await click("dialog button", "Bağlanma"); await has("Yeniden bağlan");
  await click("main button", "Yeniden bağlan"); await has("kimliği değişmiş"); await click("dialog label"); await click("dialog button", "Yeni anahtarı");
  await has("kimlik doğrulama reddedildi"); ok(true, "new key saved; login refused because the new server has another password"); await shot("11-refused");
  // add a new server with its password
  await click("[aria-label='Sunucu ekle']");
  const fill = async (label, v) => { await c.evaluate(`(()=>{const i=[...document.querySelectorAll("dialog label")].find(l=>l.innerText.trim().startsWith(${JSON.stringify(label)})).querySelector("input");i.focus();i.select()})()`); await type(v); };
  await click("dialog button", "Kaydet ve bağlan"); await has("Sunucu adresini yaz."); 
  await fill("Sunucu adresi", "127.0.0.1"); await fill("Port", String(target)); await fill("Listede", "new-server"); await fill("Kullanıcı", "demo");
  await click("dialog .switch button", "Parola"); await fill("Parola", address.split(" ")[1]);
  await c.evaluate(`(()=>{const s=document.querySelector("dialog select");s.value="";s.dispatchEvent(new Event("change",{bubbles:true}))})()`);
  await fill("Yeni grubun", "Client"); await shot("12-form"); await click("dialog button", "Kaydet ve bağlan");
  await click("dialog button", "Güven ve bağlan"); await until(`document.querySelector(".server.current")?.innerText.includes("new-server")`, "new server"); await has("big-50000");
  ok(true, "add a server in the dialog and log in with its password"); await shot("13-new");
  await wait(3000); console.log("     memory, 2 tabs:", mem());
  await click(".row", "big-50000", 2); await has("50.000 öğe"); await wait(3000); console.log("     memory, 50,000 files:", mem());
  console.log("     duration", Math.round(performance.now() - T0), "ms");
  console.log("console errors:", errors.length ? errors : "none");
} catch (e) { console.log("FAIL", e.message); process.exitCode = 1; }
finally { c?.close(); app.kill(); server.kill(); proxy.close(); for (const k of live) k.destroy(); }
