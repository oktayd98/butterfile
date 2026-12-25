// Files on S3: browsing, opening, saving, transfers, deleting, and the form for adding it.
// First: cargo tauri build --no-bundle --features demo-server
// Usage (from the repository root): node app/e2e/s3.mjs . <screenshot folder>
import { existsSync, mkdirSync, mkdtempSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join, resolve } from "node:path";
import { drive, wait } from "./app.mjs";
const root = resolve(process.argv[2]), out = resolve(process.argv[3]);

const dir = mkdtempSync(join(tmpdir(), "bf-s3-"));
mkdirSync(dir + "/site");
writeFileSync(dir + "/site/page ü.html", "<p>hi</p>");
writeFileSync(dir + "/large.bin", Buffer.alloc(20 << 20, 7));

await drive(root, out, { BUTTERFILE_LOCAL_DIR: dir, BUTTERFILE_DEMO_S3: "1" }, async ({ c, shot, until, has, click, mouse, type, enter, pick, invoke, rows, ok, other }) => {
  const text = (selector) => c.evaluate(`document.querySelector(${JSON.stringify(selector)})?.innerText.trim() ?? null`);
  const visible = (label) => c.evaluate(`[...document.querySelectorAll("button")].some(b=>b.offsetParent&&b.innerText.trim()===${JSON.stringify(label)})`);
  const gone = () => until(`!document.querySelector("dialog")`, "dialog closed");
  const list = async (expected) => { await until(`[...document.querySelectorAll("[aria-label='Files on the server'] .row:not([hidden])[role=option]")].map(e=>e.children[0].innerText.trim()).sort().join()===${JSON.stringify([...expected].sort().join())}`, "list " + expected); ok(true, "list: " + expected.join(", ")); };
  const menu = async (row, item) => {
    const p = await c.evaluate(`(()=>{const b=[...document.querySelectorAll("[aria-label='Files on the server'] .row:not([hidden])")].find(e=>e.children[0].innerText.trim()===${JSON.stringify(row)}).getBoundingClientRect();return {x:b.x+40,y:b.y+12}})()`);
    await mouse("mousePressed", p.x, p.y, { button: "right", buttons: 2, clickCount: 1 }); await mouse("mouseReleased", p.x, p.y, { button: "right", clickCount: 1 });
    await until(`!!document.querySelector(".menu button")`, "menu");
    if (item) await click(".menu button", item);
  };

  await click(".server", "files"); await list(["images", "logs", "index.html", "notes.txt"]); await wait(150); await shot("100-s3");
  ok(!(await visible("Terminal")) && (await visible("Transfers")), "no terminal, but transfers");
  ok(await c.evaluate(`getComputedStyle(document.querySelector("[aria-label='Files on the server'] .head .mode")).display==="none"`), "no column for permissions");
  await menu("images"); await wait(60); await shot("101-s3-menu");
  ok(await c.evaluate(`(()=>{const b=[...document.querySelectorAll(".menu button")];return !b.some(x=>x.innerText.includes("Permissions"))&&b.find(x=>x.innerText.includes("Rename")).disabled})()`), "no permissions, and folders are not renamed");
  await c.evaluate(`document.body.dispatchEvent(new KeyboardEvent("keydown",{key:"Escape",bubbles:true}))`);

  // folders and files
  await click(".row", "logs", 2); await list(["2026"]); await click(".row", "2026", 2); await list(["january.log"]);
  await click("[data-crumb='/demo-files']"); await list(["images", "logs", "index.html", "notes.txt"]);
  await invoke("create_folder", { server: "demo-s3", path: "/demo-files", name: "Yeni" }); await click("[aria-label=Refresh]"); await list(["images", "logs", "Yeni", "index.html", "notes.txt"]);
  await menu("notes.txt", "Rename"); await until(`!!document.querySelector("dialog input")`, "rename"); await c.evaluate(`document.querySelector("dialog input").select()`); await type("todo.txt"); await enter(); await click("dialog .primary"); await gone();
  await list(["images", "logs", "Yeni", "index.html", "todo.txt"]);

  // opening and saving
  await click(".row", "todo.txt", 2);
  const w = await other(); await w.has("First line"); await w.click(".cm-content"); await w.type("Changed. "); await w.shot("102-s3-file");
  await w.c.send("Input.dispatchKeyEvent", { type: "keyDown", key: "s", code: "KeyS", windowsVirtualKeyCode: 83, modifiers: 2 });
  await until(`window.__TAURI_INTERNALS__.invoke("list",{server:"demo-s3",path:"/demo-files"}).then(l=>true)`, "listing");
  await wait(600); ok(!(await w.c.evaluate(`document.title`)).startsWith("●"), "saved with Ctrl+S"); w.c.close();

  // transfers
  await invoke("upload", { server: "demo-s3", paths: [join(dir, "site"), join(dir, "large.bin")], to: "/demo-files/Yeni" });
  await click(".row", "Yeni", 2); await until(`document.body.innerText.includes("Yeni")`, "opened");
  for (let i = 0; i < 40 && (await rows()).filter((r) => /site|large/.test(r)).length < 2; i++) { await wait(100); await click("[aria-label=Refresh]"); }
  await list(["site", "large.bin"]);
  mkdirSync(dir + "/back");
  await invoke("download", { server: "demo-s3", from: "/demo-files", names: ["Yeni"], to: join(dir, "back") });
  for (let i = 0; i < 100 && !existsSync(dir + "/back/Yeni/large.bin"); i++) await wait(50);
  await wait(200); ok(readFileSync(dir + "/back/Yeni/large.bin").equals(readFileSync(dir + "/large.bin")) && readFileSync(dir + "/back/Yeni/site/page ü.html", "utf8") === "<p>hi</p>", "uploaded and downloaded again");
  await shot("103-s3-transfers");

  // deleting a folder
  await click("[data-crumb='/demo-files']"); await list(["images", "logs", "Yeni", "index.html", "todo.txt"]);
  await menu("Yeni", "Delete"); await until(`!!document.querySelector("dialog")`, "asks"); await click("dialog button", "Delete"); await gone(); await list(["images", "logs", "index.html", "todo.txt"]);

  // back to a server with a terminal
  await click(".server", "web-01"); await click("dialog button", "Trust and connect"); await until(`!!document.querySelector(".xterm")`, "terminal"); ok(await visible("Terminal"), "the terminal is back for a server");

  // the form
  await click(".foot button", "Add server"); await pick("server-type", "Amazon S3"); await until(`!!document.getElementById("server-bucket")`, "S3 fields"); await wait(60); await shot("104-add-amazon");
  await click("dialog button", "Save and connect"); ok((await text("dialog output")) === "Enter the access key ID.", "an access key is needed");
  await pick("server-type", "Other S3 service"); await until(`!!document.getElementById("server-host")`, "address"); await wait(60); await shot("105-add-s3");
  const fill = async (id, value) => { await c.evaluate(`(()=>{const i=document.getElementById("server-${id}");i.focus();i.select()})()`); await type(value); };
  await fill("host", "http://127.0.0.1:1"); await fill("bucket", "photos"); await fill("user", "test-id"); await fill("password", "test-secret");
  await click("dialog button", "Save and connect"); await has("Could not connect to photos"); await shot("106-s3-refused"); ok(true, "saved, and the reason is shown when it cannot connect");
  const saved = (await invoke("load_settings", {})).ungrouped.find((s) => s.name === "photos");
  ok(JSON.stringify(saved.login) === `{"kind":"s3","region":"","bucket":"photos"}` && !JSON.stringify(saved).includes("test-secret"), "the secret is not in the settings");
});
rmSync(dir, { recursive: true, force: true });
