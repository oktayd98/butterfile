// Opening and editing files of the server in their own windows.
// First: cargo tauri build --no-bundle --features demo-server
// Usage (from the repository root): node app/e2e/files.mjs . <screenshot folder>
import { mkdtempSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join, resolve } from "node:path";
import { drive, wait } from "./app.mjs";
const root = resolve(process.argv[2]), out = resolve(process.argv[3]);
const local = mkdtempSync(join(tmpdir(), "bf-files-")).replaceAll("\\", "/");

await drive(root, out, {}, async ({ app, c, shot, until, has, click, invoke, ok, other }) => {
  const key = async (page, key, code, modifiers = 0) => { for (const type of ["rawKeyDown", "keyUp"]) await page.c.send("Input.dispatchKeyEvent", { type, key, code: "Key" + key.toUpperCase(), windowsVirtualKeyCode: code, modifiers }); };
  const listed = (name) => until(`[...document.querySelectorAll(".list .row:not([hidden])")].some(e=>e.children[0].innerText===${JSON.stringify(name)})`, name + " listed");
  const gone = async (page) => { for (let i = 0; i < 60; i++) { const pages = await (await fetch("http://127.0.0.1:9333/json")).json(); if (!pages.some((p) => p.id === page.c.id)) return true; await wait(50); } return false; };
  const open = async (name) => { await listed(name); await click(".row", name, 2); const page = await other(); await page.until(`!!document.querySelector("footer .path")?.innerText`, name + " window"); return page; };
  /** Downloads a file and returns what the server has. */
  const stored = async (name) => { const to = mkdtempSync(local + "/get-"); await invoke("download", { server: "demo-1", from: "/site", names: [name], to }); for (let i = 0; i < 60; i++) { try { return readFileSync(`${to}/${name}`); } catch { await wait(50); } } };
  const put = async (name, content) => { writeFileSync(`${local}/${name}`, content); await invoke("upload", { server: "demo-1", paths: [`${local}/${name}`], to: "/site" }); await listed(name); };
  // A window that closes at once never answers.
  const ask = (page) => Promise.race([wait(300), page.c.evaluate(`window.__TAURI_INTERNALS__.invoke("plugin:window|close",{label:window.__TAURI_INTERNALS__.metadata.currentWindow.label})`).catch(() => {})]);
  const edit = async (page, text) => { await page.until(`!!document.querySelector(".cm-content")`, "editor"); await page.c.evaluate(`document.querySelector(".cm-content").focus()`); await key(page, "Home", 36, 2); await page.type(text); await page.has("Not saved"); };

  await click(".server", "web-01"); await click("dialog button", "Trust and connect"); await has("big-10000"); await click(".row", "site", 2); await listed("index.html");

  // text: reading, saving, line ends
  await put("app.js", "// günlük\r\nconst a = 1;\r\n\tif (a) go();\r\n");
  let page = await open("app.js"); await page.has("const a = 1;"); await page.until(`document.querySelectorAll(".cm-line span").length>2`, "colors"); await page.shot("60-text"); ok(true, "text opens with colors");
  await edit(page, "// İlk satır "); await page.shot("61-dirty"); await key(page, "s", 83, 2); await page.until(`!document.body.innerText.includes("Not saved")&&!document.body.innerText.includes("Saving")`, "saved");
  ok((await stored("app.js")).toString() === "// İlk satır // günlük\r\nconst a = 1;\r\n\tif (a) go();\r\n", "Ctrl+S saves; line ends are kept");
  await click(".row", "app.js", 2); await wait(400); ok((await (await fetch("http://127.0.0.1:9333/json")).json()).filter((p) => p.type === "page").length === 2, "the same file opens only once");
  // closing with changes
  await edit(page, "X"); await ask(page); await page.has("Save changes to"); await page.shot("62-close"); await page.click("dialog button", "Cancel"); await page.has("Not saved"); ok(true, "closing asks; Cancel keeps the window");
  await key(page, "z", 90, 2); await page.until(`!document.body.innerText.includes("Not saved")`, "undone"); ok(true, "undoing back to the saved text is not a change");
  await edit(page, "Y"); await ask(page); await page.click("dialog button", "Don't save"); ok(await gone(page) && !(await stored("app.js")).toString().startsWith("Y"), "Don't save closes without saving");
  page = await open("app.js"); await edit(page, "Z"); await ask(page); await page.click("dialog button", "Save"); ok(await gone(page) && (await stored("app.js")).toString().startsWith("Z"), "Save saves and closes");
  // someone else changed it
  await put("note.txt", "one\n"); page = await open("note.txt"); await page.has("one"); writeFileSync(`${local}/note.txt`, "changed elsewhere\n");
  await invoke("remove_entries", { server: "demo-1", path: "/site", names: ["note.txt"], progress: "__CHANNEL__:1" }); await invoke("upload", { server: "demo-1", paths: [`${local}/note.txt`], to: "/site" }); await wait(300);
  await edit(page, "mine "); await key(page, "s", 83, 2); await page.has('Overwrite "note.txt"?'); await page.shot("63-changed"); await page.click("dialog button", "Cancel"); ok((await stored("note.txt")).toString() === "changed elsewhere\n", "a change by others is not overwritten silently");
  await key(page, "s", 83, 2); await page.click("dialog button", "Overwrite"); await page.until(`!document.body.innerText.includes("Not saved")`, "saved"); ok((await stored("note.txt")).toString() === "mine one\n", "Overwrite saves"); await ask(page); ok(await gone(page), "closes without asking when nothing changed");
  // other content
  await put("old.txt", Buffer.from([0xdd, 0x6c, 0x6b, 0x0a])); page = await open("old.txt"); await page.has("İlk"); await page.has("not stored as UTF-8"); ok(true, "other encodings are read only"); await ask(page); await gone(page);
  await put("data.bin", Buffer.from([1, 0, 2, 0])); page = await open("data.bin"); await page.has("cannot be shown here"); await page.shot("64-binary"); ok(true, "binary files are refused"); await ask(page); await gone(page);

  // picture and video, made in the page
  const media = await c.evaluate(`(async()=>{
    const canvas=Object.assign(document.createElement("canvas"),{width:1600,height:900}),g=canvas.getContext("2d");let n=0;
    const paint=()=>{g.fillStyle="hsl("+(n+=3)+" 60% 45%)";g.fillRect(0,0,1600,900);g.fillStyle="#fff";g.font="200px sans-serif";g.fillText("Butterfile "+n,120,500)};paint();
    const b64=async(b)=>{const u=new Uint8Array(await b.arrayBuffer());let s="";for(let i=0;i<u.length;i+=8192)s+=String.fromCharCode(...u.subarray(i,i+8192));return btoa(s)};
    const png=await b64(await new Promise(r=>canvas.toBlob(r)));
    const videos={};
    for(const [name,type] of [["film.webm","video/webm"],["film.mp4","video/mp4"]]){ if(!MediaRecorder.isTypeSupported(type))continue;
      const r=new MediaRecorder(canvas.captureStream(30),{mimeType:type,videoBitsPerSecond:12e6}),parts=[];r.ondataavailable=e=>parts.push(e.data);const end=new Promise(d=>r.onstop=d);
      const t=setInterval(paint,33);r.start();await new Promise(d=>setTimeout(d,4000));r.stop();await end;clearInterval(t);videos[name]=await b64(new Blob(parts)) }
    return {png,videos}})()`);
  await put("photo.png", Buffer.from(media.png, "base64")); page = await open("photo.png"); await page.until(`document.querySelector("img")?.naturalWidth===1600`, "picture"); await page.has("1600 × 900"); await page.shot("65-image"); ok(true, "picture is shown"); await ask(page); await gone(page);
  for (const [name, data] of Object.entries(media.videos)) {
    const bytes = Buffer.from(data, "base64"); await put(name, bytes); page = await open(name); await page.until(`document.querySelector("video")?.readyState>=2`, name);
    const played = await page.c.evaluate(`(async()=>{const v=document.querySelector("video");v.muted=true;await v.play();await new Promise(r=>setTimeout(r,1200));const a=v.currentTime;v.pause();v.currentTime=3;await new Promise(r=>v.onseeked=r);return [a,v.currentTime,v.videoWidth]})()`);
    await page.shot("66-" + name); ok(played[0] > 0.5 && played[1] === 3 && played[2] === 1600, `${name} (${(bytes.length / 1e6).toFixed(1)} MB) plays and seeks: ${played}`); await ask(page); await gone(page);
  }

  // the connection stays for an open file, and closing the app asks
  page = await open("index.html"); await edit(page, "<!-- 0 -->"); await invoke("disconnect", { server: "demo-1" }); await key(page, "s", 83, 2);
  await page.until(`!document.body.innerText.includes("Not saved")&&!document.body.innerText.includes("Saving")`, "saved"); ok((await stored("index.html")).toString().startsWith("<!-- 0 -->"), "saving connects again when the connection is gone");
  await edit(page, "<!-- a -->"); await c.evaluate(`document.querySelector(".tab [aria-label^=Close], .tab button")?.click()`); await wait(300); await key(page, "s", 83, 2); await page.until(`!document.body.innerText.includes("Not saved")`, "saved"); ok(true, "saving works after the last tab is closed");
  await edit(page, "b"); await ask({ c }); await page.has("Save changes to"); await page.click("dialog button", "Cancel"); await wait(300); ok(app.exitCode === null, "closing the app asks; Cancel keeps it open");
  await ask({ c }); await page.click("dialog button", "Save"); for (let i = 0; i < 60 && app.exitCode === null; i++) await wait(50); ok(app.exitCode === 0, "after saving, the app closes");
});
rmSync(local, { recursive: true });
