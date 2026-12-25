// Resizing the computer panel, selecting files by dragging an area, and arranging servers in groups.
// First: cargo tauri build --no-bundle --features demo-server
// Usage (from the repository root): node app/e2e/layout.mjs . <screenshot folder>
import { mkdtempSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join, resolve } from "node:path";
import { drive, wait } from "./app.mjs";
const root = resolve(process.argv[2]), out = resolve(process.argv[3]);

const dir = mkdtempSync(join(tmpdir(), "bf-layout-"));
for (let i = 1; i <= 8; i++) writeFileSync(`${dir}/f${i}.txt`, "x");

await drive(root, out, { BUTTERFILE_LOCAL_DIR: dir }, async ({ c, shot, until, has, click, mouse, type, ok }) => {
  const rect = (selector, text = "") => c.evaluate(`(()=>{const e=[...document.querySelectorAll(${JSON.stringify(selector)})].find(e=>!e.hidden&&e.innerText.includes(${JSON.stringify(text)}));const b=e.getBoundingClientRect();return {x:b.x,y:b.y,w:b.width,h:b.height}})()`);
  const middle = async (selector, text) => { const b = await rect(selector, text); return { x: b.x + b.w / 2, y: b.y + b.h / 2 }; };
  const go = async (a, b, { picture, hold = 0, modifiers = 0 } = {}) => {
    await mouse("mousePressed", a.x, a.y, { clickCount: 1, modifiers });
    for (let i = 1; i <= 6; i++) await mouse("mouseMoved", a.x + (b.x - a.x) * i / 6, a.y + (b.y - a.y) * i / 6, { modifiers });
    await wait(60 + hold); if (picture) await shot(picture);
    await mouse("mouseReleased", b.x, b.y, { buttons: 0, clickCount: 1, modifiers }); await wait(60);
  };
  const LOCAL = "section.local", SERVER = "section:not(.local)[aria-label*=server]";
  const selected = (list) => c.evaluate(`[...document.querySelectorAll(${JSON.stringify(list + " .row.selected:not([hidden])")})].sort((a,b)=>+a.id.split("-")[1]-+b.id.split("-")[1]).map(e=>e.children[0].innerText).join()`);
  const count = () => c.evaluate(`document.querySelector("footer").innerText`);
  const servers = (group) => c.evaluate(`[...document.querySelectorAll('[data-group="${group}"] .server .name')].map(e=>e.innerText).join()`);

  // servers without a group, empty groups
  await until(`!!document.querySelector('[data-group="g3"]')`, "groups");
  ok((await servers("")) === "backup" && (await c.evaluate(`document.querySelector('[data-group="g3"]').innerText`)).includes("Empty."), "a server without a group and an empty group are shown"); await shot("30-groups");
  await go(await middle(".server", "backup"), await middle('[data-group="g3"]'), { picture: "31-drag-server" });
  await until(`document.querySelector('[data-group="g3"] .server')?.innerText.includes("backup")`, "moved to a group"); ok(true, "drag a server into an empty group");
  ok(await c.evaluate(`!document.querySelector('[data-group=""]') && !document.querySelector("dialog, .tab")`), "no Ungrouped heading when it is not needed; the drag did not connect");
  // out of a group: the target appears while dragging
  const from = await middle(".server", "web-01");
  await mouse("mousePressed", from.x, from.y, { clickCount: 1 }); await mouse("mouseMoved", from.x + 10, from.y + 10); await until(`!!document.querySelector('[data-group=""]')`, "target");
  const to = await middle('[data-group=""]'); await mouse("mouseMoved", to.x, to.y); await wait(60); await shot("32-ungroup"); await mouse("mouseReleased", to.x, to.y, { buttons: 0, clickCount: 1 });
  await until(`document.querySelector('[data-group=""] .server')?.innerText.includes("web-01")`, "ungrouped"); ok((await servers("g1")) === "" && (await c.evaluate(`document.body.innerText`)).includes("Production"), "drag a server out; its empty group stays");
  // delete a group, keep its servers
  const head = await middle('[data-group="g3"] .title'); for (const t of ["mousePressed", "mouseReleased"]) await c.send("Input.dispatchMouseEvent", { type: t, ...head, button: "right", clickCount: 1 });
  await click(".menu button", "Delete group"); await click(".menu button", 'Delete "Personal", keep its servers'); await until(`!document.querySelector('[data-group="g3"]')`, "group deleted");
  ok((await servers("")) === "web-01,backup", "deleting a group keeps its servers");
  // the form: no group by default
  await click(".add", "Add server"); ok((await c.evaluate(`document.getElementById("server-groups").selectedOptions[0].text`)) === "No group", "the group is optional");
  const fill = async (label, v) => { await c.evaluate(`(()=>{const i=[...document.querySelectorAll("dialog label")].find(l=>l.innerText.trim().startsWith(${JSON.stringify(label)})).querySelector("input");i.focus();i.select()})()`); await type(v); };
  await fill("Server address", "example.com"); await fill("User name", "me"); await fill("Key file", "~/.ssh/none"); await shot("33-form"); await click("dialog button", "Save"); await until(`!document.querySelector("dialog")`, "saved");
  ok((await servers("")) === "web-01,backup,example.com", "saved without a group");

  // resizing
  await click(".server", "web-01"); await click("dialog button", "Trust and connect"); await has("big-10000");
  ok(await c.evaluate(`!document.querySelector(".bar .group")`), "no group label in the address bar");
  await click(".bar button", "My computer"); await until(`!!document.querySelector(".local .row")`, "panel");
  const width = async () => (await rect(".pane")).w, before = await width();
  const grip = async () => { const b = await rect(".grip[aria-valuenow]"); return { x: b.x + b.w / 2, y: b.y + 150 }; };
  let g = await grip(); await go(g, { x: g.x + 170, y: g.y }, { picture: "34-resized" }); const wide = await width();
  g = await grip(); await go(g, { x: 0, y: g.y }); const narrow = await width(); g = await grip(); await go(g, { x: 1270, y: g.y }); const most = await width();
  ok(before === 310 && wide === 480 && narrow === 200 && (await rect(SERVER)).w >= 240, `resizing: ${[before, wide, narrow, most]}`);
  await c.send("Emulation.setDeviceMetricsOverride", { width: 820, height: 620, deviceScaleFactor: 1, mobile: false }); await wait(200);
  ok((await rect(SERVER)).w >= 239, "the server list keeps its space in a small window"); await c.send("Emulation.clearDeviceMetricsOverride"); await wait(200);
  g = await grip(); for (const n of [1, 2]) for (const t of ["mousePressed", "mouseReleased"]) await mouse(t, g.x, g.y, { clickCount: n, ...(t === "mouseReleased" && { buttons: 0 }) });
  ok((await width()) === 310, "double-click resets");

  // selecting an area: from the empty part, from beside a name, with Ctrl
  let a = await rect(LOCAL + " .row", "f2.txt"), b = await rect(LOCAL + " .row", "f4.txt");
  await go({ x: a.x + 170, y: a.y + 10 }, { x: b.x + 60, y: b.y + 20 }, { picture: "35-area" }); ok((await selected(LOCAL)) === "f2.txt,f3.txt,f4.txt", "computer: an area from beside a name: " + (await selected(LOCAL)));
  a = await rect(LOCAL + " .row", "f8.txt"); b = await rect(LOCAL + " .row", "f7.txt");
  await go({ x: a.x + 100, y: a.y + 70 }, { x: b.x + 40, y: b.y + 15 }, { modifiers: 2 }); ok((await selected(LOCAL)) === "f2.txt,f3.txt,f4.txt,f7.txt,f8.txt", "computer: Ctrl adds an area: " + (await selected(LOCAL)));
  await click(SERVER + " .row", "site", 2); await has("index.html");
  a = await rect(LOCAL + " .row", "f3.txt"); const area = await rect(SERVER + " .list");
  await go({ x: a.x + 45, y: a.y + 15 }, { x: area.x + 80, y: area.y + area.h - 40 }); await has("f8.txt"); await until(`[...document.querySelectorAll('${SERVER} .row:not([hidden])')].filter(e=>/^f\\d/.test(e.innerText)).length===5`, "five uploaded"); ok(true, "the selected files are uploaded together");
  await until(`document.querySelector("footer").innerText.includes("No transfers")`, "uploads done");
  a = await rect(SERVER + " .row", "f2.txt"); b = await rect(SERVER + " .row", "f7.txt");
  await go({ x: a.x + a.w - 200, y: a.y + 5 }, { x: b.x + b.w - 60, y: b.y + 5 }, { picture: "36-server-area" }); ok((await selected(SERVER)) === "f2.txt,f3.txt,f4.txt,f7.txt", "server: an area: " + (await selected(SERVER)));
  b = await rect(SERVER + " .row", "assets"); await go({ x: (await rect(SERVER + " .row", "f3.txt")).x + 45, y: (await rect(SERVER + " .row", "f3.txt")).y + 15 }, { x: b.x + 60, y: b.y + 15 });
  await has("Moved 4 items to assets"); ok(true, "the selected files are moved together");
  a = await rect(SERVER + " .list"); await mouse("mousePressed", a.x + 100, a.y + a.h - 20, { clickCount: 1 }); await mouse("mouseReleased", a.x + 100, a.y + a.h - 20, { buttons: 0, clickCount: 1 }); await wait(80); ok((await selected(SERVER)) === "", "a click on the empty part clears the selection");

  // scrolling while selecting in a large folder
  await click(".path button", "web-01"); await until(`document.querySelector('${SERVER}').innerText.includes("big-50000")`, "home"); await click(SERVER + " .row", "big-50000", 2); await has("50,000 items");
  a = await rect(SERVER + " .list"); await c.evaluate(`window.gaps=[];(function f(t){gaps.push(t-(window.p??t));window.p=t;window.raf=requestAnimationFrame(f)})(performance.now())`);
  await go({ x: a.x + a.w - 60, y: a.y + 10 }, { x: a.x + a.w - 80, y: a.y + a.h + 150 }, { hold: 1200, picture: "37-scrolling" });
  const picked = +(await count()).match(/([\d,]+) selected/)[1].replace(",", ""); const longest = await c.evaluate(`(cancelAnimationFrame(raf),Math.round(Math.max(...gaps)))`);
  ok(picked > 60, `scrolls beyond the edge: ${picked} selected, longest frame ${longest} ms`);
});
rmSync(dir, { recursive: true });
