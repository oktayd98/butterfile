// Drives the main screen end to end in a real window: connect, sort, search, move, upload,
// terminal.
// First: cargo tauri build --no-bundle --features demo-server
// Usage (from the repository root): node app/e2e/ui.mjs . <screenshot folder>
import { spawn } from "node:child_process";
import { writeFileSync, mkdirSync, rmSync } from "node:fs";
import { tmpdir } from "node:os";
import { resolve } from "node:path";
import { pathToFileURL } from "node:url";
const root = resolve(process.argv[2]), out = resolve(process.argv[3]);
mkdirSync(out, { recursive: true });
const { connect } = await import(pathToFileURL(root + "/app/e2e/cdp.mjs"));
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

  await has("Açık bağlantı yok"); await shot("1-start");
  await click(".server", "web-01");
  await has("ilk bağlantın"); await shot("2-host-key");
  await click("dialog button", "Güven ve bağlan");
  await has("SFTP"); await has("big-10000"); 
  await until(`document.querySelector(".xterm-rows")?.innerText.includes("demo@server")`, "terminal prompt");
  ok(true, "connection, list and terminal");
  await click(".row", "site", 2); await has("index.html");
  ok((await rows()).join() === ["assets","backup-5mb.bin","backup-200mb.bin","çalışma günlüğü.txt","index.html"].join(), "Turkish and numeric order: " + (await rows()));
  await click(".row", "index.html");
  await click(".xterm-screen"); await type("echo hello dünya"); await enter();
  await until(`document.querySelector(".xterm-rows").innerText.split("hello dünya").length === 3`, "terminal echo");
  await shot("3-main");
  await click(".head button", "Boyut"); await click(".head button", "Boyut");
  ok((await rows())[1] === "backup-200mb.bin", "sort by size: " + (await rows()));
  await click(".head button", "Ad");
  await c.evaluate(`document.getElementById("search").focus()`); await type("GÜNLÜĞÜ");
  await until(`document.querySelectorAll(".row[role=option]:not([hidden])").length === 1`, "filter"); ok(true, "search");
  await c.evaluate(`(()=>{const i=document.getElementById("search"); i.value=""; i.dispatchEvent(new Event("input",{bubbles:true}))})()`);
  // drag within the server
  await until(`[...document.querySelectorAll(".row[role=option]:not([hidden])")].length === 5`);
  const box = async (t) => c.evaluate(`(()=>{const b=[...document.querySelectorAll(".row")].find(e=>!e.hidden&&e.innerText.includes(${JSON.stringify(t)})).getBoundingClientRect();return {x:b.x+60,y:b.y+15}})()`);
  const a = await box("index.html"), b = await box("assets");
  await mouse("mousePressed", a.x, a.y, { clickCount: 1 }); for (let i = 1; i <= 6; i++) await mouse("mouseMoved", a.x + 3*i, a.y + (b.y - a.y) * i / 6);
  await wait(60); await shot("4-drag"); await mouse("mouseReleased", b.x, b.y, { buttons: 0 });
  await has("klasörüne taşındı"); ok(!(await rows()).includes("index.html"), "move");
  await click(".toast button", "Geri al"); await has("geri alındı"); await until(`document.body.innerText.includes("index.html")`); ok(true, "undo");
  // upload
  const dir = tmpdir() + "/bf-upload"; mkdirSync(dir, { recursive: true });
  writeFileSync(dir + "/index.html", "new"); writeFileSync(dir + "/big ü.bin", Buffer.alloc(80 << 20));
  await invoke("upload", { server: "demo-1", paths: [dir + "/index.html", dir + "/big ü.bin"], to: "/site" });
  await click(".tabs button", "Aktarımlar"); await has("hedefte zaten var"); await shot("5-conflict");
  await click(".acts button", "Üzerine yaz"); await has("2 dosya yüklendi"); await has("big ü.bin"); ok(true, "upload and overwrite approval"); await shot("6-transfers");
  rmSync(dir, { recursive: true });
  // UI during fast terminal output
  await click(".tabs button", "Terminal"); await click(".xterm-screen"); await type("seq 200000"); 
  await c.evaluate(`window.gaps=[];window.t0=performance.now();(function f(t){gaps.push(t-(window.p??t));window.p=t;window.raf=requestAnimationFrame(f)})(performance.now())`);
  await enter(); await until(`document.querySelector(".xterm-rows").innerText.match(/199999\\s+200000/)`, "end of seq");
  console.log("     200,000 lines:", await c.evaluate(`(cancelAnimationFrame(raf),{ms:Math.round(performance.now()-t0),longestFrame:Math.round(Math.max(...gaps))})`));
  // second server, large folder
  await click(".server", "staging"); await wait(300);
  if (await c.evaluate(`!!document.querySelector("dialog[open]")`)) await click("dialog button", "Güven ve bağlan");
  await until(`document.querySelectorAll(".tab").length===2`); await has("big-50000");
  const t0 = Date.now(); await click(".row", "big-50000", 2); await has("50.000 öğe"); console.log("     opening 50,000 files ≤", Date.now() - t0, "ms");
  await c.evaluate(`document.querySelector(".list").scrollTop=750000`); await wait(150); await shot("7-big");
  const s0 = Date.now(); await click(".head button", "Değiştirilme"); await c.evaluate("1"); console.log("     sorting 50,000 rows ≤", Date.now() - s0, "ms");
  await click("[aria-label='Sunucu ekle']"); await wait(150); await shot("8-add"); await click("dialog .cancel");
  await c.evaluate(`document.querySelectorAll(".tab .close")[0].click()`); await wait(200);
  ok(await c.evaluate(`document.querySelectorAll(".tab").length===1`), "close tab");
  console.log("console errors:", errors.length ? errors : "none");
} catch (e) { console.log("FAIL", e.message); process.exitCode = 1; }
finally { c?.close(); app.kill(); }
