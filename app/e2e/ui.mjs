// Drives the main screen end to end in a real window: connect, sort, search, move, upload,
// terminal.
// First: cargo tauri build --no-bundle --features demo-server
// Usage (from the repository root): node app/e2e/ui.mjs . <screenshot folder>
import { writeFileSync, mkdirSync, rmSync } from "node:fs";
import { tmpdir } from "node:os";
import { resolve } from "node:path";
import { drive, wait } from "./app.mjs";
const root = resolve(process.argv[2]), out = resolve(process.argv[3]);
await drive(root, out, {}, async ({ c, shot, until, has, click, mouse, type, enter, invoke, rows, ok }) => {
  await has("No open connection"); await shot("1-start");
  await click(".server", "web-01");
  await has("First connection to"); await shot("2-host-key");
  await click("dialog button", "Trust and connect");
  await has("SFTP"); await has("big-10000"); 
  await until(`document.querySelector(".xterm-rows")?.innerText.includes("demo@server")`, "terminal prompt");
  ok(true, "connection, list and terminal");
  await click(".row", "site", 2); await has("index.html");
  ok((await rows()).join() === ["assets","backup-5mb.bin","backup-200mb.bin","çalışma günlüğü.txt","index.html"].join(), "Turkish and numeric order: " + (await rows()));
  await click(".row", "index.html");
  await click(".xterm-screen"); await type("echo hello dünya"); await enter();
  await until(`document.querySelector(".xterm-rows").innerText.split("hello dünya").length === 3`, "terminal echo");
  await shot("3-main");
  await click(".head button", "Size"); await click(".head button", "Size");
  ok((await rows())[1] === "backup-200mb.bin", "sort by size: " + (await rows()));
  await click(".head button", "Name");
  await c.evaluate(`document.getElementById("search").focus()`); await type("GÜNLÜĞÜ");
  await until(`document.querySelectorAll(".row[role=option]:not([hidden])").length === 1`, "filter"); ok(true, "search");
  await c.evaluate(`(()=>{const i=document.getElementById("search"); i.value=""; i.dispatchEvent(new Event("input",{bubbles:true}))})()`);
  // drag within the server
  await until(`[...document.querySelectorAll(".row[role=option]:not([hidden])")].length === 5`);
  const box = async (t) => c.evaluate(`(()=>{const b=[...document.querySelectorAll(".row")].find(e=>!e.hidden&&e.innerText.includes(${JSON.stringify(t)})).getBoundingClientRect();return {x:b.x+60,y:b.y+15}})()`);
  const a = await box("index.html"), b = await box("assets");
  await mouse("mousePressed", a.x, a.y, { clickCount: 1 }); for (let i = 1; i <= 6; i++) await mouse("mouseMoved", a.x + 3*i, a.y + (b.y - a.y) * i / 6);
  await wait(60); await shot("4-drag"); await mouse("mouseReleased", b.x, b.y, { buttons: 0 });
  await has("Moved "); ok(!(await rows()).includes("index.html"), "move");
  await click(".toast button", "Undo"); await has("was undone"); await until(`document.body.innerText.includes("index.html")`); ok(true, "undo");
  // upload
  const dir = tmpdir() + "/bf-upload"; mkdirSync(dir, { recursive: true });
  writeFileSync(dir + "/index.html", "new"); writeFileSync(dir + "/big ü.bin", Buffer.alloc(80 << 20));
  await invoke("upload", { server: "demo-1", paths: [dir + "/index.html", dir + "/big ü.bin"], to: "/site" });
  await click(".tabs button", "Transfers"); await has("already exists there"); await shot("5-conflict");
  await click(".acts button", "Choose"); await click("dialog button", "Overwrite"); await has("2 files uploaded"); await has("big ü.bin"); ok(true, "upload and overwrite approval"); await shot("6-transfers");
  rmSync(dir, { recursive: true });
  // UI during fast terminal output
  await click(".tabs button", "Terminal"); await click(".xterm-screen"); await type("seq 200000"); 
  await c.evaluate(`window.gaps=[];window.t0=performance.now();(function f(t){gaps.push(t-(window.p??t));window.p=t;window.raf=requestAnimationFrame(f)})(performance.now())`);
  await enter(); await until(`document.querySelector(".xterm-rows").innerText.match(/199999\\s+200000/)`, "end of seq");
  console.log("     200,000 lines:", await c.evaluate(`(cancelAnimationFrame(raf),{ms:Math.round(performance.now()-t0),longestFrame:Math.round(Math.max(...gaps))})`));
  // second server, large folder
  await click(".server", "staging"); await wait(300);
  if (await c.evaluate(`!!document.querySelector("dialog[open]")`)) await click("dialog button", "Trust and connect");
  await until(`document.querySelectorAll(".tab").length===2`); await has("big-50000");
  const t0 = Date.now(); await click(".row", "big-50000", 2); await has("50,000 items"); console.log("     opening 50,000 files ≤", Date.now() - t0, "ms");
  await c.evaluate(`document.querySelector(".list").scrollTop=750000`); await wait(150); await shot("7-big");
  const s0 = Date.now(); await click(".head button", "Modified"); await c.evaluate("1"); console.log("     sorting 50,000 rows ≤", Date.now() - s0, "ms");
  await click("[aria-label='Add server']"); await wait(150); await shot("8-add"); await click("dialog .cancel");
  await c.evaluate(`document.querySelectorAll(".tab .close")[0].click()`); await wait(200);
  ok(await c.evaluate(`document.querySelectorAll(".tab").length===1`), "close tab");
});
