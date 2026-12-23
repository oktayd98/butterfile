// Scrolling through 50,000 files: frame times and blank rows.
// First: cargo tauri build --no-bundle --features demo-server
// Usage (from the repository root): node app/e2e/scroll.mjs . <screenshot folder>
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


  await click(".server", "web-01"); await click("dialog button", "Güven ve bağlan"); await has("big-50000"); await click(".row", "big-50000", 2); await has("50.000 öğe"); await wait(800);
  await c.evaluate(`(()=>{const l=document.querySelector(".list");window.pr={n:0,blank:0,gaps:[]};let p=performance.now();const f=(t)=>{pr.gaps.push(t-p);p=t;pr.n++;const first=Math.floor(l.scrollTop/30),last=Math.floor((l.scrollTop+l.clientHeight-1)/30);const ys=new Set([...l.querySelectorAll(".row:not([hidden])")].map(r=>+r.id.slice(4)));if(!ys.has(first)||!ys.has(last))pr.blank++;pr.raf=requestAnimationFrame(f)};pr.raf=requestAnimationFrame(f)})()`);
  const bx = await c.evaluate(`(()=>{const b=document.querySelector(".list").getBoundingClientRect();return {x:b.x+200,y:b.y+200}})()`);
  for (const v of [2500, 30000]) {
    await c.evaluate(`Object.assign(pr,{n:0,blank:0,gaps:[]})`); const t = performance.now();
    await c.send("Input.synthesizeScrollGesture", { ...bx, yDistance: -v * 4, speed: v, gestureSourceType: "mouse" });
    console.log("     scroll", v, "px/s:", await c.evaluate(`({frames:pr.n,blankFrames:pr.blank,longest:Math.round(Math.max(...pr.gaps))})`), Math.round(performance.now() - t), "ms", await c.evaluate(`document.querySelector(".list").scrollTop`));
  }
  console.log("console errors:", errors.length ? errors : "none");
} catch (e) { console.log("FAIL", e.message); process.exitCode = 1; }
finally { c?.close(); app.kill(); }
