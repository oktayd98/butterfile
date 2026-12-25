// Starts the demo build in a real window and returns the helpers shared by the scripts here.
import { spawn } from "node:child_process";
import { mkdirSync, writeFileSync } from "node:fs";
import { connect } from "./cdp.mjs";

export const wait = (ms) => new Promise((r) => setTimeout(r, ms));

function helpers(c, out) {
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
  /** Picks the entry `text` of a list, as the user would. */
  const pick = (id, text) => c.evaluate(`(()=>{const s=document.getElementById(${JSON.stringify(id)});s.focus();s.value=[...s.options].find(o=>o.text===${JSON.stringify(text)}).value;for(const t of ["input","change"])s.dispatchEvent(new Event(t,{bubbles:true}))})()`);
  return { shot, until, has, click, mouse, type, enter, pick };
}

/** Runs `test` against the app and closes it afterwards. `root`: the repository, `out`: for screenshots. */
export async function drive(root, out, env, test) {
  mkdirSync(out, { recursive: true });
  const app = spawn(root + "/target/release/butterfile.exe", { stdio: "inherit", env: { ...process.env, ...env, WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS: "--remote-debugging-port=9333" } });
  let c;
  try {
    c = await connect(9333);
    const errors = [];
    c.on("Runtime.exceptionThrown", (p) => errors.push(p.exceptionDetails.exception?.description ?? p.exceptionDetails.text));
    c.on("Runtime.consoleAPICalled", (p) => ["error", "warning"].includes(p.type) && errors.push(p.args.map((a) => a.value ?? a.description).join(" ")));
    c.on("Log.entryAdded", (p) => errors.push(p.entry.text + " " + (p.entry.url ?? "")));
    await c.send("Runtime.enable"); await c.send("Log.enable");
    const { shot, until, has, click, mouse, type, enter, pick } = helpers(c, out);
    // Helpers for the window that was opened last, such as a file window.
    const known = [c.id];
    const other = async () => {
      const next = await connect(9333, known);
      known.push(next.id);
      return { c: next, ...helpers(next, out) };
    };
    const invoke = (cmd, args) => c.evaluate(`window.__TAURI_INTERNALS__.invoke(${JSON.stringify(cmd)}, ${JSON.stringify(args)})`);
    const rows = () => c.evaluate(`[...document.querySelectorAll(".row:not([hidden])[role=option]")].sort((a,b)=>+a.id.slice(4)-+b.id.slice(4)).map(e=>e.children[0].innerText)`);
    const ok = (cond, what) => { console.log(cond ? "ok  " : "FAIL", what); if (!cond) process.exitCode = 1; };
    // A click sent before the first frame is drawn hits nothing.
    await until(`!!document.querySelector("main .start")`, "start screen");
    await c.evaluate(`new Promise((done) => requestAnimationFrame(() => requestAnimationFrame(() => done(true))))`);
    await test({ app, c, shot, until, has, click, mouse, type, enter, pick, invoke, rows, ok, other });
    console.log("console errors:", errors.length ? errors : "none");
  } catch (e) { console.log("FAIL", e.message); process.exitCode = 1; }
  finally { c?.close(); app.kill(); }
}
