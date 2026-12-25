// Adding servers, managing groups, and the light theme.
// First: cargo tauri build --no-bundle --features demo-server
// Usage (from the repository root): node app/e2e/groups.mjs . <screenshot folder>
import { mkdirSync, mkdtempSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join, resolve } from "node:path";
import { drive, wait } from "./app.mjs";
const root = resolve(process.argv[2]), out = resolve(process.argv[3]);

const dir = mkdtempSync(join(tmpdir(), "bf-groups-"));
mkdirSync(dir + "/.ssh");
writeFileSync(dir + "/.ssh/id_rsa", "-----BEGIN RSA PRIVATE KEY-----\n");
writeFileSync(dir + "/.ssh/id_ed25519", "-----BEGIN OPENSSH PRIVATE KEY-----\n");
writeFileSync(dir + "/.ssh/id_ed25519.pub", "ssh-ed25519 AAAA");

await drive(root, out, { BUTTERFILE_LOCAL_DIR: dir }, async ({ c, shot, until, has, click, mouse, type, pick, invoke, ok, other }) => {
  const text = (selector) => c.evaluate(`document.querySelector(${JSON.stringify(selector)})?.innerText.trim() ?? null`);
  const value = (id) => c.evaluate(`document.getElementById(${JSON.stringify(id)}).value`);
  const groups = () => c.evaluate(`[...document.querySelectorAll('.group[data-group]:not([data-group=""])')].map(g=>g.querySelector(".title .name").innerText+":"+[...g.querySelectorAll(".server .name")].map(e=>e.innerText)).join(" ")`);
  const focus = (selector) => c.evaluate(`(()=>{const i=document.querySelector(${JSON.stringify(selector)});i.focus();i.select?.()})()`);
  const press = (label) => c.evaluate(`document.querySelector('[aria-label="${label}"]').click()`);
  const gone = () => until(`!document.querySelector("dialog")`, "dialog closed");

  // a new group, with a server that has none
  await has("backup");
  await click(".foot button", "New group"); await has("Servers in this group");
  await click("dialog button", "Create group"); ok((await text("dialog output")) === "Enter a name for the group.", "a group needs a name");
  await type("production"); await click("dialog button", "Create group"); ok((await text("dialog output"))?.includes("already a group"), "a name is used once");
  await focus("dialog .text"); await type("Clients"); await click("dialog label", "backup"); await press("Pink"); await wait(80); await shot("80-new-group");
  await click("dialog button", "Create group"); await gone();
  ok((await groups()) === "Production:web-01 Test:staging Personal: Clients:backup", "created with its server: " + (await groups()));

  // rename, recolor, take a server from another group
  const head = await c.evaluate(`(()=>{const b=document.querySelector('[data-group="g3"] .title').getBoundingClientRect();return {x:b.x+60,y:b.y+15}})()`);
  await mouse("mouseMoved", head.x, head.y, { buttons: 0, button: "none" }); await wait(100); await shot("81-tools");
  await click('[data-group="g3"] [aria-label^="Options"]'); await wait(80); await shot("82-group-menu");
  await click(".menu button", "Edit name"); await has("Edit group"); ok((await c.evaluate(`document.querySelector("dialog .text").value`)) === "Personal", "the dialog starts with the group");
  await focus("dialog .text"); await type("Private"); await press("Teal"); await click("dialog label", "staging"); await shot("83-edit-group"); await click("dialog button", "Save"); await gone();
  ok((await groups()) === "Production:web-01 Test: Private:staging Clients:backup", "renamed, and a server moved here: " + (await groups()));
  ok(await c.evaluate(`document.querySelector('[data-group="g3"] .mark').style.background.includes("teal")`), "recolored");

  // order
  await press("Options for Private"); await click(".menu button", "Move up"); await until(`document.querySelectorAll(".group")[1].dataset.group==="g3"`, "moved up"); ok(true, "a group moves up");
  await press("Options for Production"); await wait(50); ok(await c.evaluate(`[...document.querySelectorAll(".menu button")].find(b=>b.innerText.trim()==="Move up").disabled`), "the first group cannot move up"); await c.evaluate(`document.body.dispatchEvent(new KeyboardEvent("keydown",{key:"Escape",bubbles:true}))`);

  // moving a server with the menu, into a group and into a new one
  await press("Options for staging"); await click(".menu button", "Move to group"); await wait(60); await shot("84-move-menu"); await click(".menu button", "Test"); await until(`document.querySelector('[data-group="g2"] .server')`, "moved");
  await press("Options for staging"); await click(".menu button", "Move to group"); await click(".menu button", "No group"); await until(`document.querySelector('[data-group=""] .server')`, "ungrouped"); ok(true, "the menu moves a server into a group and out of it");
  await press("Options for staging"); await click(".menu button", "Move to group"); await click(".menu button", "New group"); await has("Servers in this group");
  ok((await c.evaluate(`[...document.querySelectorAll("dialog .servers :checked")].map(e=>e.closest("label").innerText.trim()).join()`)) === "staging", "a new group starts with the server"); await click("dialog button", "Cancel"); await gone();

  // adding a server from a group
  await press("Add a server to Test"); await until(`document.getElementById("server-key")?.value==="~/.ssh/id_ed25519"`, "key found"); ok((await c.evaluate(`document.getElementById("server-groups").selectedOptions[0].text`)) === "Test", "the group is chosen already, and a key was found");
  await click("dialog button", "Save"); ok((await text("dialog output")) === "Enter the server address." && (await c.evaluate(`document.activeElement.id`)) === "server-host", "a mistake is shown at its field");
  await type("ssh deploy@shop.example.com -p 2222"); await pick("server-key", "~/.ssh/id_rsa");
  ok([await value("server-host"), await value("server-port"), await value("server-user"), await value("server-key")].join() === "shop.example.com,2222,deploy,~/.ssh/id_rsa", "a pasted command fills the fields");
  await wait(50); await shot("85-add-server");
  await pick("server-key", "Another file"); await until(`document.activeElement.matches("input#server-key")`, "path field"); await type("D:/keys/shop"); ok((await value("server-key")) === "D:/keys/shop", "a key that is not in the list can be typed");
  await pick("server-groups", "Create a new group"); await until(`!!document.getElementById("server-group")`, "new group"); await c.evaluate(`document.getElementById("server-group").focus()`); await type("Shops"); await press("Orange"); await wait(50); await shot("86-add-with-group");
  await c.evaluate(`[...document.querySelectorAll("dialog .acts button")].find(b=>b.innerText==="Save").click()`); await gone();
  ok((await groups()).endsWith("Shops:shop.example.com"), "saved into a new group: " + (await groups()));

  // a small window
  await click(".foot button", "Add server"); await c.send("Emulation.setDeviceMetricsOverride", { width: 820, height: 520, deviceScaleFactor: 1, mobile: false }); await wait(150); await shot("95-small");
  ok(await c.evaluate(`(()=>{const b=document.querySelector("dialog .primary").getBoundingClientRect();return b.bottom<=innerHeight&&document.elementFromPoint(b.x+20,b.y+10).matches(".primary")})()`), "the buttons of the form stay in view in a small window");
  await click("dialog button", "Cancel"); await c.send("Emulation.clearDeviceMetricsOverride"); await wait(100);

  // themes
  const paper = () => c.evaluate(`getComputedStyle(document.body).backgroundColor`);
  ok((await paper()) === "rgb(30, 31, 35)", "dark at first");
  await click(".server", "web-01"); await click("dialog button", "Trust and connect"); await until(`document.querySelector(".xterm-rows")?.innerText.includes("demo@server")`, "terminal"); await shot("87-dark");
  await press("Settings"); await has("Theme"); await click("dialog .switch button", "Light"); await until(`getComputedStyle(document.body).backgroundColor==="rgb(255, 255, 255)"`, "light"); ok(true, "light at once"); await wait(150); await shot("88-settings-light");
  await click("dialog button", "Done"); await click(".row", "site", 2); await has("index.html"); await click(".row", "index.html"); await wait(150); await shot("89-light");
  ok((await invoke("theme")) === "light", "the choice is saved");
  await click(".row", "index.html", 2); const file = await other(); await file.until(`!!document.querySelector(".cm-content")`, "editor"); await wait(200);
  ok((await file.c.evaluate(`getComputedStyle(document.body).backgroundColor`)) === "rgb(255, 255, 255)", "a file window opens light"); await file.shot("90-file-light");
  await invoke("set_theme", { theme: "dark" }); await file.until(`getComputedStyle(document.body).backgroundColor==="rgb(30, 31, 35)"`, "file window dark"); ok((await paper()) === "rgb(30, 31, 35)", "open windows follow"); await wait(100); await file.shot("91-file-dark"); await shot("92-dark");
  await invoke("set_theme", { theme: "light" }); await wait(200);
  await click("[aria-label='Close tab']"); await wait(100); await click(".foot button", "Add server"); await wait(200); await shot("93-add-light"); await click("dialog button", "Cancel");
  await click(".foot button", "New group"); await wait(100); await shot("94-group-light"); await click("dialog button", "Cancel");
  await invoke("set_theme", { theme: "system" }); await wait(200); console.log("     system theme:", await paper());
});
rmSync(dir, { recursive: true });
