// Lost connection, changed host key, adding a server, and memory.
// First: cargo tauri build --no-bundle --features demo-server and cargo build --release -p butterfile-test-server
// Usage (from the repository root): node app/e2e/reconnect.mjs . <screenshot folder>
import { spawn, execFileSync } from "node:child_process";
import net from "node:net";
import { createInterface } from "node:readline";
import { resolve } from "node:path";
import { drive, wait } from "./app.mjs";
const root = resolve(process.argv[2]), out = resolve(process.argv[3]);
const startServer = async () => { const p = spawn(root + "/target/release/butterfile-test-server.exe", { stdio: ["ignore", "pipe", "inherit"] }); return [p, await new Promise((r) => createInterface({ input: p.stdout }).once("line", r))]; };
let [server, address] = await startServer();
let target = +address.split(" ")[0].split(":")[1], refuse = false; const live = new Set();
const proxy = net.createServer((a) => { if (refuse) return a.destroy(); const b = net.connect(target, "127.0.0.1"); a.pipe(b).pipe(a); live.add(a); for (const [x, y] of [[a, b], [b, a]]) { x.on("error", () => {}); x.on("close", () => { live.delete(a); y.destroy(); }); } });
await new Promise((r) => proxy.listen(0, "127.0.0.1", r));
const testServer = `127.0.0.1:${proxy.address().port} ${address.split(" ")[1]}`;
await drive(root, out, { BUTTERFILE_TEST_SERVER: testServer }, async ({ app, c, shot, until, has, click, type, ok }) => {
  const T0 = performance.now();
  await click(".server", "web-01"); await click("dialog button", "Trust and connect"); await has("big-50000");
  await until(`document.querySelector(".xterm-rows")?.innerText.includes("demo@server")`);
  await click(".row", "site", 2); await has("index.html"); await click(".row", "index.html");
  const mem = () => { const m = JSON.parse(execFileSync("powershell", ["-NoProfile", "-ExecutionPolicy", "Bypass", "-File", root + "/app/e2e/memory.ps1", "-Root", app.pid], { encoding: "utf8" })); return m.private_mb + " MB (" + m.processes.map((x) => x.type + " " + x.private_mb).join(", ") + ")"; };
  // lose the connection, then recover without help
  refuse = true; for (const k of live) k.destroy();
  await has("Connection to web-01 lost"); await has("attempt 2 of 3"); await shot("9-lost"); refuse = false;
  await until(`!document.body.innerText.includes("Connection to web-01 lost")`, "reconnect");
  ok(await c.evaluate(`document.querySelector(".row.selected")?.innerText.includes("index.html")`), "reconnected without help, selection kept");
  await until(`document.querySelector(".xterm-rows").innerText.split("demo@server").length>=3`, "terminal reopened"); ok(true, "terminal reopened");
  // change the host key
  const old = server; [server, address] = await startServer(); target = +address.split(" ")[0].split(":")[1]; old.kill(); for (const k of live) k.destroy();
  await has("The identity of web-01 has changed"); await shot("10-changed");
  ok(await c.evaluate(`[...document.querySelectorAll("dialog button")].find(b=>b.innerText.includes("Save the new key")).disabled`), "cannot be saved without confirming");
  await click("dialog button", "Do not connect"); await has("Reconnect");
  await click("main button", "Reconnect"); await has("The identity of web-01 has changed"); await click("dialog label"); await click("dialog button", "Save the new key");
  await has("the server refused the login"); ok(true, "new key saved; login refused because the new server has another password"); await shot("11-refused");
  // add a new server with its password
  await click("[aria-label='Add server']");
  const fill = async (label, v) => { await c.evaluate(`(()=>{const i=[...document.querySelectorAll("dialog label")].find(l=>l.innerText.trim().startsWith(${JSON.stringify(label)})).querySelector("input");i.focus();i.select()})()`); await type(v); };
  await click("dialog button", "Save and connect"); await has("Enter the server address."); 
  await fill("Server address", "127.0.0.1"); await fill("Port", String(target)); await fill("Name in the list", "new-server"); await fill("User name", "demo");
  await click("dialog .switch button", "Password"); await fill("Password", address.split(" ")[1]);
  await c.evaluate(`(()=>{const s=document.querySelector("dialog select");s.value="new";s.dispatchEvent(new Event("change",{bubbles:true}))})()`);
  await fill("Name of the new group", "Client"); await shot("12-form"); await click("dialog button", "Save and connect");
  await click("dialog button", "Trust and connect"); await until(`document.querySelector(".server.current")?.innerText.includes("new-server")`, "new server"); await has("big-50000");
  ok(true, "add a server in the dialog and log in with its password"); await shot("13-new");
  await wait(3000); console.log("     memory, 2 tabs:", mem());
  await click(".row", "big-50000", 2); await has("50,000 items"); await wait(3000); console.log("     memory, 50,000 files:", mem());
  console.log("     duration", Math.round(performance.now() - T0), "ms");
});
server.kill(); proxy.close(); for (const k of live) k.destroy();
