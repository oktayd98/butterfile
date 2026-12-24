// The panel with the files of this computer: browsing, uploading and downloading by dragging, "Download".
// First: cargo tauri build --no-bundle --features demo-server
// Usage (from the repository root): node app/e2e/computer.mjs . <screenshot folder>
import { existsSync, mkdirSync, mkdtempSync, readFileSync, readdirSync, rmSync, statSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join, resolve } from "node:path";
import { drive, wait } from "./app.mjs";
const root = resolve(process.argv[2]), out = resolve(process.argv[3]);

// The panel opens in this folder instead of the real desktop.
const dir = mkdtempSync(join(tmpdir(), "bf-computer-"));
mkdirSync(dir + "/Downloads"); mkdirSync(dir + "/Fotoğraflar"); writeFileSync(dir + "/Fotoğraflar/a.jpg", "a");
writeFileSync(dir + "/not10.txt", "10"); writeFileSync(dir + "/not2.txt", "2");
mkdirSync(dir + "/many"); for (let i = 0; i < 3000; i++) writeFileSync(`${dir}/many/${i}.txt`, "");

await drive(root, out, { BUTTERFILE_LOCAL_DIR: dir }, async ({ c, shot, until, has, click, mouse, invoke, ok }) => {
  const names = (local) => c.evaluate(`[...document.querySelectorAll("section${local ? ".local" : ":not(.local)"} .list .row:not([hidden])")].sort((a,b)=>+a.id.split("-")[1]-+b.id.split("-")[1]).map(e=>e.children[0].innerText)`);
  const shows = (local, name, yes = true) => until(`[...document.querySelectorAll("section${local ? ".local" : ":not(.local)"} .list .row:not([hidden])")].some(e=>e.children[0].innerText===${JSON.stringify(name)})===${yes}`, `${name} ${yes ? "listed" : "gone"}`);
  const box = (selector, name) => c.evaluate(`(()=>{const e=[...document.querySelectorAll(${JSON.stringify(selector)})].find(e=>!e.hidden&&(!${JSON.stringify(name ?? "")}||e.innerText.includes(${JSON.stringify(name ?? "")})));const b=e.getBoundingClientRect();return {x:b.x+50,y:b.y+${name ? "b.height/2" : "b.height-40"}}})()`);
  const L = ".local .row", S = "section:not(.local) .list .row", AREA = "section:not(.local) .list";
  const drag = async (a, b, picture) => {
    await mouse("mousePressed", a.x, a.y, { clickCount: 1 });
    for (let i = 1; i <= 6; i++) await mouse("mouseMoved", a.x + (b.x - a.x) * i / 6, a.y + (b.y - a.y) * i / 6);
    await wait(60); if (picture) await shot(picture);
    await mouse("mouseReleased", b.x, b.y, { buttons: 0 });
  };
  const menu = async (selector, name) => { const p = await box(selector, name); for (const type of ["mousePressed", "mouseReleased"]) await c.send("Input.dispatchMouseEvent", { type, ...p, button: "right", clickCount: 1 }); };

  await click(".server", "web-01"); await click("dialog button", "Trust and connect"); await has("big-10000");
  await click(S, "site", 2); await shows(false, "index.html");
  await menu(S, "index.html"); await until(`document.querySelector(".menu")?.innerText.includes("Downloads")`, "destination in the menu"); await click(".path");
  await click(".bar button", "My computer"); await shows(true, "not2.txt");
  ok((await names(true)).join() === "Downloads,Fotoğraflar,many,not2.txt,not10.txt", "folders first, numeric order: " + (await names(true)));
  await has("Desktop"); await shot("14-computer");

  await click(L, "many", 2); await shows(true, "0.txt");
  ok(await c.evaluate(`document.querySelectorAll(".local .row").length < 100`), "3,000 files, only visible rows are drawn");
  await click(".where .up"); await shows(true, "not2.txt"); ok(true, "up");
  await click(".where button", "My computer"); await shows(true, "C:\\"); await shows(true, "Downloads"); await shot("15-top");
  await click(L, "Desktop", 2); await shows(true, "not2.txt"); ok(true, "well-known folders and drives");

  await drag(await box(L, "not2.txt"), await box(AREA), "16-upload"); await shows(false, "not2.txt"); ok(true, "drag to the server uploads");
  await drag(await box(L, "Fotoğraflar"), await box(S, "assets")); await has("Uploaded");
  await click(S, "assets", 2); await shows(false, "Fotoğraflar"); ok(true, "drop on a folder uploads into it");
  await click(".path button", "site"); await shows(false, "index.html");

  await drag(await box(S, "assets"), await box(".local .list"), "17-download"); await shows(true, "assets");
  await until(`document.querySelector(".all").innerText.includes("files downloaded")`, "folder downloaded");
  ok(statSync(dir + "/assets/icons/logo.png").size === 48213 && existsSync(dir + "/assets/Fotoğraflar/a.jpg"), "drag to the computer downloads a folder");
  await drag(await box(S, "index.html"), await box(L, "Downloads")); await until(`document.querySelector(".all").innerText.includes("Downloaded")`, "downloaded");
  ok(readFileSync(dir + "/Downloads/index.html", "utf8").includes("Butterfile"), "drop on a folder downloads into it");

  writeFileSync(dir + "/index.html", "mine");
  await menu(S, "index.html"); await has("Download"); await shot("18-menu"); await click(".menu button", "Download"); await has("already exists there");
  ok(readFileSync(dir + "/index.html", "utf8") === "mine", "existing file kept until confirmed");
  await click(".acts button", "Choose"); await click("dialog button", "Overwrite"); await until(`!document.body.innerText.includes("already exists there")`, "overwritten"); await wait(200);
  ok(readFileSync(dir + "/index.html", "utf8").includes("Butterfile"), "overwritten after confirming");
  await click(".bar button", "My computer"); await until(`!document.querySelector(".local")`, "panel closed");
  await menu(S, "backup-5mb.bin"); await has("Downloads"); await click(".menu button", "Download");
  for (let i = 0; i < 100 && !existsSync(dir + "/Downloads/backup-5mb.bin"); i++) await wait(50);
  ok(statSync(dir + "/Downloads/backup-5mb.bin").size === 5 << 20, "with the panel closed, Download uses the downloads folder");
  await click(".bar button", "My computer"); await shows(true, "many"); await click(L, "not10.txt"); await menu(L, "not10.txt"); await click(".menu button", "Upload"); await shows(false, "not10.txt"); ok(true, "Upload in the menu");

  // files coming in from another app, through the events Tauri sends for them
  writeFileSync(dir + "/many/from-explorer.txt", "x");
  const incoming = (event, point, extra = {}) => invoke("plugin:event|emit_to", { target: { kind: "Webview", label: "main" }, event: "tauri://" + event, payload: { position: point, ...extra } });
  const paths = [dir + "/many/from-explorer.txt"];
  await incoming("drag-enter", await box(L, "many"), { paths }); await wait(50);
  ok(await c.evaluate(`!document.querySelector(".over, .row.target")`), "files from another app cannot go to the computer panel");
  await incoming("drag-over", await box(S, "assets")); await until(`document.querySelector(".row.target")?.innerText.includes("Upload here")`, "drop hint"); await shot("21-incoming");
  await incoming("drag-over", await box(AREA)); await until(`!!document.querySelector("section.over:not(.local)")`, "drop area");
  await incoming("drag-drop", await box(AREA), { paths }); await shows(false, "from-explorer.txt"); ok(true, "files from another app are uploaded");

  // cancel a large download
  await menu(S, "backup-200mb.bin"); await click(".menu button", "Download"); await click(".acts button", "Pause"); await has("Paused"); await shot("19-paused");
  await click(".acts button", "Cancel"); await has("Cancelled"); await wait(200);
  ok(!readdirSync(dir).some((n) => n.startsWith("backup-200mb")), "cancelling leaves nothing behind");

  await c.send("Emulation.setDeviceMetricsOverride", { width: 820, height: 620, deviceScaleFactor: 1, mobile: false }); await wait(300); await shot("20-narrow");
});
rmSync(dir, { recursive: true });
