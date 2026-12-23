// Creating a folder, renaming and deleting on the server.
// First: cargo tauri build --no-bundle --features demo-server
// Usage (from the repository root): node app/e2e/edit.mjs . <screenshot folder>
import { resolve } from "node:path";
import { drive, wait } from "./app.mjs";
const root = resolve(process.argv[2]), out = resolve(process.argv[3]);

await drive(root, out, {}, async ({ c, shot, until, has, click, type, enter, rows, ok }) => {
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

  await click(".server", "web-01"); await click("dialog button", "Güven ve bağlan"); await has("big-10000");
  await click(".row", "site", 2); await listed("index.html");

  // new folder
  await menu("no such row"); ok((await items()).join() === "Yeni klasör", "empty area: only new folder"); await click(".menu button", "Yeni klasör");
  await type("assets"); await submit(); await has('Bu klasörde "assets" zaten var'); await shot("22-name"); ok(true, "existing name refused");
  await c.evaluate(`document.querySelector("dialog input").select()`); await type("a/b"); await submit(); await has("içeremez"); ok(true, "slash refused");
  await c.evaluate(`document.querySelector("dialog input").select()`); await type("Yeni İş"); await submit(); await closed(); await listed("Yeni İş");
  ok((await selected()) === "Yeni İş" && (await inList()), "new folder is selected and the list has the focus");

  // rename
  await key("F2", 113); await until(`document.querySelector("dialog input")?.value==="Yeni İş"`, "F2"); await type("arşiv"); await submit(); await closed(); await listed("arşiv"); await listed("Yeni İş", false); ok(true, "folder renamed");
  await menu("index.html"); await shot("23-menu"); ok((await items()).join() === "İndir,Yeniden adlandır,Sil…,Yeni klasör", "menu: " + (await items())); await click(".menu button", "Yeniden adlandır");
  ok(await c.evaluate(`(()=>{const i=document.querySelector("dialog input");return i.value.slice(i.selectionStart,i.selectionEnd)==="index"})()`), "extension is not selected");
  await type("ana"); await submit(); await closed(); await listed("ana.html"); ok((await selected()) === "ana.html", "file renamed");

  // delete
  await key("Delete", 46); await has('"ana.html" silinsin mi?'); ok(await c.evaluate(`document.activeElement.innerText==="Vazgeç"`), "the safe button has the focus");
  await key("Escape", 27); await closed(); await wait(150); await listed("ana.html"); ok(true, "Escape deletes nothing");
  await key("Delete", 46); await click("dialog button", "Sil"); await closed(); await listed("ana.html", false); ok(true, "file deleted");
  await menu("assets"); await click(".menu button", "Sil…"); await has("içindeki her şeyle birlikte"); await shot("24-delete"); await click("dialog button", "Sil"); await closed(); await listed("assets", false); ok(true, "folder with content deleted");

  // several at once, and stopping
  await click(".path button", "web-01"); await listed("big-50000");
  await click(".row", "big-10000"); await key("Delete", 46); const t = performance.now(); await click("dialog button", "Sil"); await closed(); await listed("big-10000", false);
  console.log("     deleting 10,000 items:", Math.round(performance.now() - t), "ms");
  await click(".row", "big-50000"); await key("Delete", 46); await click("dialog button", "Sil"); await until(`/[1-9].* \\/ /.test(document.querySelector("dialog p")?.innerText)`, "progress"); await shot("25-deleting"); await click("dialog button", "Durdur"); await closed();
  await has("Silme durduruldu"); await listed("big-50000"); await shot("26-stopped"); ok(true, "delete can be stopped");
  await click(".row", "big-50000", 2); await has("öğe"); await wait(500);
  const left = await c.evaluate(`+document.querySelector("footer span").innerText.replace(/\\D/g,"")`); ok(left > 0 && left < 50000, `the rest is still there: ${left}`);
});
