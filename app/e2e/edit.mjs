// Creating a folder, renaming, deleting and overwriting on the server.
// First: cargo tauri build --no-bundle --features demo-server
// Usage (from the repository root): node app/e2e/edit.mjs . <screenshot folder>
import { mkdtempSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join, resolve } from "node:path";
import { drive, wait } from "./app.mjs";
const root = resolve(process.argv[2]), out = resolve(process.argv[3]);

const local = mkdtempSync(join(tmpdir(), "bf-edit-")).replaceAll("\\", "/"); writeFileSync(local + "/same.txt", "new");

await drive(root, out, {}, async ({ c, shot, until, has, click, mouse, type, invoke, enter, rows, ok }) => {
  const key = async (key, code, modifiers = 0) => { for (const type of ["rawKeyDown", "keyUp"]) await c.send("Input.dispatchKeyEvent", { type, key, windowsVirtualKeyCode: code, modifiers }); };
  const menu = async (name) => {
    const p = await c.evaluate(`(()=>{const e=[...document.querySelectorAll(".list .row")].find(e=>!e.hidden&&e.innerText.includes(${JSON.stringify(name)}));const b=(e??document.querySelector(".list")).getBoundingClientRect();return {x:b.x+50,y:e?b.y+15:b.bottom-20}})()`);
    for (const type of ["mousePressed", "mouseReleased"]) await c.send("Input.dispatchMouseEvent", { type, ...p, button: "right", clickCount: 1 });
    await until(`!!document.querySelector(".menu")`, "menu");
  };
  const items = () => c.evaluate(`[...document.querySelectorAll(".menu button")].map(b=>b.firstChild.data.trim())`);
  const closed = () => until(`!document.querySelector("dialog")`, "dialog closed");
  const listed = (name, yes = true) => until(`[...document.querySelectorAll(".list .row:not([hidden])")].some(e=>e.children[0].innerText===${JSON.stringify(name)})===${yes}`, `${name} ${yes ? "listed" : "gone"}`);
  const selected = () => c.evaluate(`[...document.querySelectorAll(".row.selected:not([hidden])")].map(e=>e.children[0].innerText).join()`);
  const inList = () => c.evaluate(`document.activeElement.classList.contains("list")`);
  const submit = () => key("Enter", 13).then(() => c.evaluate(`document.querySelector("dialog form")?.requestSubmit()`));

  await click(".server", "web-01"); await click("dialog button", "Trust and connect"); await has("big-10000");
  await click(".row", "site", 2); await listed("index.html");

  // new folder
  await menu("no such row"); ok((await items()).join() === "Copy path,New folder,New file", "empty area: nothing about files"); await click(".menu button", "New folder");
  await type("assets"); await submit(); await has('"assets" already exists'); await shot("22-name"); ok(true, "existing name refused");
  await c.evaluate(`document.querySelector("dialog input").select()`); await type("a/b"); await submit(); await has("cannot contain"); ok(true, "slash refused");
  await c.evaluate(`document.querySelector("dialog input").select()`); await type("Yeni İş"); await submit(); await closed(); await listed("Yeni İş");
  ok((await selected()) === "Yeni İş" && (await inList()), "new folder is selected and the list has the focus");

  // rename
  await key("F2", 113); await until(`document.querySelector("dialog input")?.value==="Yeni İş"`, "F2"); await type("arşiv"); await submit(); await closed(); await listed("arşiv"); await listed("Yeni İş", false); ok(true, "folder renamed");
  await menu("index.html"); await shot("23-menu"); ok((await items()).join() === "Download,Rename,Permissions…,Copy path,Delete…,New folder,New file", "menu: " + (await items())); await click(".menu button", "Rename");
  ok(await c.evaluate(`(()=>{const i=document.querySelector("dialog input");return i.value.slice(i.selectionStart,i.selectionEnd)==="index"})()`), "extension is not selected");
  await type("ana"); await submit(); await closed(); await listed("ana.html"); ok((await selected()) === "ana.html", "file renamed");

  // delete
  await key("Delete", 46); await has('Delete "ana.html"?'); ok(await c.evaluate(`document.activeElement.innerText==="Cancel"`), "the safe button has the focus");
  await key("Escape", 27); await closed(); await wait(150); await listed("ana.html"); ok(true, "Escape deletes nothing");
  await key("Delete", 46); await click("dialog button", "Delete"); await closed(); await listed("ana.html", false); ok(true, "file deleted");
  await menu("assets"); await click(".menu button", "Delete…"); await has("with everything in it"); await shot("24-delete"); await click("dialog button", "Delete"); await closed(); await listed("assets", false); ok(true, "folder with content deleted");

  // moving onto files and folders with the same name
  const drag = async (from, to) => {
    const at = (name) => c.evaluate(`(()=>{const b=[...document.querySelectorAll(".list .row:not([hidden])")].find(e=>e.children[0].innerText===${JSON.stringify(name)}).getBoundingClientRect();return {x:b.x+60,y:b.y+15}})()`);
    const a = await at(from), b = await at(to);
    await mouse("mousePressed", a.x, a.y, { clickCount: 1 }); for (let i = 1; i <= 6; i++) await mouse("mouseMoved", a.x + 3 * i, a.y + (b.y - a.y) * i / 6);
    await mouse("mouseReleased", b.x, b.y, { buttons: 0 });
  };
  const create = async (name) => { await key("n", 78, 10); await has("Create"); await type(name); await submit(); await closed(); await listed(name); };
  const upload = async (to) => { await invoke("upload", { server: "demo-1", paths: [local + "/same.txt"], to }); };
  await create("hedef"); await create("çift"); await upload("/site"); await listed("same.txt"); await upload("/site/hedef"); await wait(300);
  await drag("same.txt", "hedef"); await has('"same.txt" already exists'); await shot("27-replace"); await key("Escape", 27); await closed(); await listed("same.txt"); ok(true, "overwriting asks first");
  await click(".row", "çalışma"); const p = await c.evaluate(`(()=>{const b=[...document.querySelectorAll(".row")].find(e=>!e.hidden&&e.innerText.includes("same.txt")).getBoundingClientRect();return {x:b.x+60,y:b.y+15}})()`);
  for (const t of ["mousePressed", "mouseReleased"]) await mouse(t, p.x, p.y, { clickCount: 1, modifiers: 2, ...(t === "mouseReleased" && { buttons: 0 }) });
  await drag("same.txt", "hedef"); await click("dialog button", "Move only the others"); await closed(); await listed("çalışma günlüğü.txt", false); await listed("same.txt"); ok(true, "the others can be moved alone");
  await drag("same.txt", "hedef"); await click("dialog button", "Overwrite"); await closed(); await listed("same.txt", false); await has("Moved ");
  ok(await c.evaluate(`!document.querySelector(".toast").innerText.includes("Undo")`), "overwritten, and undo is not offered");
  await click(".row", "hedef", 2); await listed("same.txt"); await create("çift"); await click(".path button", "site"); await listed("hedef");
  await drag("çift", "hedef"); await has("Folders are not merged"); await listed("çift"); ok(true, "folders are not merged");

  // several at once, and stopping
  await click(".path button", "web-01"); await listed("big-50000");
  await click(".row", "big-10000"); await key("Delete", 46); const t = performance.now(); await click("dialog button", "Delete"); await closed(); await listed("big-10000", false);
  console.log("     deleting 10,000 items:", Math.round(performance.now() - t), "ms");
  await click(".row", "big-50000"); await key("Delete", 46); await click("dialog button", "Delete"); await until(`/[1-9].* of /.test(document.querySelector("dialog p")?.innerText)`, "progress"); await shot("25-deleting"); await click("dialog button", "Stop"); await closed();
  await has("Stopped."); await listed("big-50000"); await shot("26-stopped"); ok(true, "delete can be stopped");
  await click(".row", "big-50000", 2); await has("items"); await wait(500);
  const left = await c.evaluate(`+document.querySelector("footer span").innerText.replace(/\\D/g,"")`); ok(left > 0 && left < 50000, `the rest is still there: ${left}`);
});
rmSync(local, { recursive: true });
