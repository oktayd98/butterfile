// Typing a path in the address bar, and the right-click items: permissions, new file, copy path.
// First: cargo tauri build --no-bundle --features demo-server
// Usage (from the repository root): node app/e2e/paths.mjs . <screenshot folder>
import { resolve } from "node:path";
import { drive, wait } from "./app.mjs";
const root = resolve(process.argv[2]), out = resolve(process.argv[3]);
await drive(root, out, {}, async ({ c, shot, until, has, click, mouse, type, enter, rows, ok }) => {
  const open = "input[aria-label='Path of the folder']";
  const value = () => c.evaluate(`document.querySelector("${open}")?.value`);
  const crumbs = () => c.evaluate(`[...document.querySelectorAll("[data-crumb]")].map(e=>e.dataset.crumb).join()`);
  const key = (key, extra = "") => c.evaluate(`document.activeElement.dispatchEvent(new KeyboardEvent("keydown",{key:${JSON.stringify(key)},bubbles:true,cancelable:true,${extra}}))`);
  const typing = () => until(`document.activeElement.matches("${open}") && document.activeElement.selectionEnd > 0`, "path field");
  const over = () => until(`!document.querySelector("${open}")`, "path field closed");
  const go = async (path) => { await click("[aria-label='Type a path']"); await typing(); await type(path); await enter(); };
  const menu = async (name, item) => {
    const p = await click(name ? ".row" : ".list", name);
    const at = name ? p : await c.evaluate(`(()=>{const b=document.querySelector(".list").getBoundingClientRect();return {x:b.x+300,y:b.bottom-8}})()`);
    for (const t of ["mousePressed", "mouseReleased"]) await mouse(t, at.x, at.y, { button: "right", buttons: 2, clickCount: 1 });
    await until(`!!document.querySelector(".menu")`, "menu");
    if (item) await click(".menu button", item);
  };
  const mode = (name) => c.evaluate(`[...document.querySelectorAll(".row")].find(e=>!e.hidden&&e.children[0].innerText===${JSON.stringify(name)}).querySelector(".mode").innerText`);
  // The clipboard of whoever runs this stays as it is.
  await c.evaluate(`navigator.clipboard.writeText = async (text) => void (window.copied = text)`);
  const copied = () => c.evaluate(`window.copied`);

  await click(".server", "web-01"); await click("dialog button", "Trust and connect"); await has("big-10000");
  await click("[aria-label='Type a path']"); await typing();
  ok(await value() === "/", "a click beside the path opens the field"); 
  await type("/site/assets"); await shot("p1-typing"); await enter(); await over(); await has("site.css");
  ok(await crumbs() === "/,/site,/site/assets", "typed path opens: " + await crumbs());
  ok(await c.evaluate(`document.activeElement.matches(".list")`), "the keyboard goes to the list");
  await click("[data-crumb='/site']"); await has("index.html"); ok(await crumbs() === "/,/site", "folder names still work");
  await key("l", "ctrlKey:true"); await typing(); ok(await value() === "/site", "Ctrl+L");
  await type("/nothing"); await key("Escape"); await over(); ok(await crumbs() === "/,/site", "Escape");
  await key("d", "altKey:true"); await typing(); await type("assets/../assets/icons"); await enter(); await over(); await has("logo.png");
  ok(await crumbs() === "/,/site,/site/assets,/site/assets/icons", "Alt+D and a relative path");
  await go("/missing/x"); await has('There is nothing at "/missing/x"'); await shot("p2-missing");
  ok(await value() === "/missing/x" && await crumbs() === "", "a wrong path stays in the field"); await key("Escape"); await over();
  await go("/site/index.html"); await over(); await until(`document.querySelector(".row.selected")?.innerText.includes("index.html")`, "file selected");
  ok(await crumbs() === "/,/site", "the path of a file selects it in its folder");
  await go("backup-5mb.bin"); await over(); await until(`document.querySelector(".row.selected")?.innerText.includes("backup-5mb")`, "file in the same folder"); ok(true, "a file in the open folder");
  await click("[aria-label='Type a path']"); await typing(); await click(".head button", "Name"); await over(); await click(".head button", "Name"); ok(true, "a click elsewhere closes the field");
  await click("[aria-label='Back']"); await has("logo.png"); await click("[aria-label='Forward']"); await has("index.html"); ok(true, "back and forward");

  await menu("index.html"); await shot("p3-menu"); await click(".menu button", "Copy path");
  await has("Copied /site/index.html"); ok(await copied() === "/site/index.html", "copy path");
  await menu("", "Copy path"); await until(`document.querySelector(".toast output")?.innerText === "Copied /site"`, "folder path"); ok(await copied() === "/site", "copy the path of the folder");
  await click(".row", "assets"); await c.evaluate(`document.querySelector(".list").focus()`); await key("ArrowDown", "shiftKey:true"); await key("C", "ctrlKey:true,shiftKey:true");
  await has("Copied 2 paths"); ok(await copied() === "/site/assets\n/site/backup-5mb.bin", "copy two paths");

  await menu("", "New file"); await until(`document.querySelector("dialog h2")?.innerText === "New file"`); await type("index.html"); await click("dialog button", "Create"); await has("already exists in this folder"); ok(true, "a new file never replaces one");
  await c.evaluate(`document.querySelector("dialog input").select()`); await type("notlar ü.txt"); await click("dialog button", "Create");
  await until(`document.querySelector(".row.selected")?.innerText.includes("notlar ü.txt")`, "new file"); ok((await rows()).includes("notlar ü.txt"), "new file");

  const box = (label) => `document.querySelector("dialog input[aria-label='${label}']")`;
  const octal = (v) => until(`document.querySelector("dialog .octal")?.value === ${JSON.stringify(v)}`, "number " + v);
  await menu("index.html", "Permissions"); await octal("644");
  await click("dialog input[aria-label='Group: Write']"); await octal("664"); await shot("p4-permissions");
  await c.evaluate(`document.querySelector("dialog .octal").focus()`); await c.evaluate(`document.querySelector("dialog .octal").select()`); await type("9"); await has("Use three or four digits"); 
  await c.evaluate(`document.querySelector("dialog .octal").select()`); await type("750");
  ok(await c.evaluate(`${box("Owner: Execute")}.checked && !${box("Others: Read")}.checked`), "number and boxes agree");
  await click("dialog button", "Change"); await until(`!document.querySelector("dialog")`); await wait(200);
  ok(await mode("index.html") === "rwxr-x---", "permissions: " + await mode("index.html"));
  await click(".row", "assets"); await c.evaluate(`document.querySelector(".list").focus()`); for (let i = 0; i < 4; i++) await key("ArrowDown", "shiftKey:true");
  const last = await c.evaluate(`(()=>{const b=[...document.querySelectorAll(".row")].find(e=>!e.hidden&&e.innerText.includes("index.html")).getBoundingClientRect();return {x:b.x+60,y:b.y+15}})()`);
  for (const t of ["mousePressed", "mouseReleased"]) await mouse(t, last.x, last.y, { button: "right", buttons: 2, clickCount: 1 });
  await click(".menu button", "Permissions"); await octal(""); await shot("p5-mixed");
  ok(await c.evaluate(`${box("Others: Read")}.indeterminate && ${box("Owner: Read")}.checked`), "different permissions are shown as mixed");
  await click("dialog input[aria-label='Group: Write']"); await click("dialog button", "Change"); await until(`!document.querySelector("dialog")`); await wait(200);
  ok(await mode("assets") === "rwxrwxr-x" && await mode("index.html") === "rwxrwx---", `only the chosen one changes: ${await mode("assets")} ${await mode("index.html")}`);
});
