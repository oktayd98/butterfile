// The app against a real OpenSSH server, logging in with a key that has a passphrase.
// First: cargo tauri build --no-bundle --features demo-server
// Usage (from the repository root): node app/e2e/openssh.mjs . <screenshot folder>
// BUTTERFILE_OPENSSH="host port user folder key-file passphrase", as in crates/butterfile-core/tests/openssh.rs.
// The server must open `folder`, and the folder must contain `site/index.html`. A new folder is made in it and deleted.
import { mkdirSync, mkdtempSync, rmSync, writeFileSync, readdirSync } from "node:fs";
import { tmpdir } from "node:os";
import { join, resolve } from "node:path";
import { drive, wait } from "./app.mjs";
const root = resolve(process.argv[2]), out = resolve(process.argv[3]);
const [host, port, user, folder, key, passphrase] = process.env.BUTTERFILE_OPENSSH.split(" ");

const dir = mkdtempSync(join(tmpdir(), "bf-openssh-"));
mkdirSync(dir + "/many"); mkdirSync(dir + "/back");
for (let i = 0; i < 300; i++) writeFileSync(`${dir}/many/file-${i}.txt`, "content " + i);

await drive(root, out, { BUTTERFILE_LOCAL_DIR: dir }, async ({ c, shot, until, has, click, type, invoke, enter, ok }) => {
  const fill = async (label, v) => { await c.evaluate(`(()=>{const i=[...document.querySelectorAll("dialog label")].find(l=>l.innerText.trim().startsWith(${JSON.stringify(label)})).querySelector("input");i.focus();i.select()})()`); await type(v); };
  const press = async (k, code) => { for (const t of ["keyDown", "keyUp"]) await c.send("Input.dispatchKeyEvent", { type: t, key: k, code: k, windowsVirtualKeyCode: code }); };
  const add = async (name, secret) => {
    await click("[aria-label='Add server']"); await fill("Server address", host); await fill("Port", port); await fill("Name in the list", name); await fill("User name", user);
    await fill("Key file", key); await fill("Key passphrase", secret); await click("dialog button", "Save and connect");
  };
  await add("wrong", "not the passphrase"); await click("dialog button", "Trust and connect"); await has("Could not connect");
  await has("the passphrase of the private key is wrong"); ok(true, "a wrong passphrase is explained"); await shot("40-wrong-passphrase");
  await add("openssh", passphrase); await has("site"); ok(true, "logged in with a key that has a passphrase; the approved server key is not asked again");
  await until(`/[$#>] *$/m.test(document.querySelector(".xterm-rows")?.innerText??"")`, "prompt"); await click(".xterm-screen"); await type("unset HISTFILE; echo sum-$((40+2)) dünya"); await enter(); await has("sum-42 dünya"); ok(true, "terminal"); await shot("41-connected");

  const server = await c.evaluate(`(async()=>{const s=await window.__TAURI_INTERNALS__.invoke("load_settings");return s.ungrouped.find(s=>s.name==="openssh").id})()`);
  const began = Date.now(); await invoke("upload", { server, paths: [dir + "/many"], to: folder }); await click(".tabs button", "Transfers"); await has("300 files uploaded"); ok(true, `300 files uploaded in ${Date.now() - began} ms`);
  await until(`[...document.querySelectorAll(".row:not([hidden])")].some(e=>e.innerText.startsWith("many"))`, "list refreshed"); await click(".list .row", "many", 2); await has("300 items"); await shot("42-many");
  await click(".list .row", "file-0.txt"); await press("F2", 113); await until(`!!document.querySelector("dialog input")`, "rename"); await c.evaluate(`document.querySelector("dialog input").select()`); await type("ğüş.txt"); await click("dialog button", "Rename"); await until(`[...document.querySelectorAll(".row.selected")].some(e=>e.innerText.startsWith("ğüş.txt"))`, "renamed"); ok(true, "renamed");
  await click("[aria-label='Back']"); await until(`[...document.querySelectorAll(".row:not([hidden])")].some(e=>e.innerText.startsWith("site"))`, "back");
  await invoke("download", { server, from: folder, names: ["many"], to: dir + "/back" }); await has("300 files downloaded"); ok(readdirSync(dir + "/back/many").length === 300, "300 files downloaded");
  await click(".list .row", "many"); await press("Delete", 46); await click("dialog button", "Delete"); await has('Deleted "many"'); ok(true, "folder deleted"); await wait(100); await shot("43-end");
});
rmSync(dir, { recursive: true });
