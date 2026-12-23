// Scrolling through 50,000 files: frame times and blank rows.
// First: cargo tauri build --no-bundle --features demo-server
// Usage (from the repository root): node app/e2e/scroll.mjs . <screenshot folder>
import { resolve } from "node:path";
import { drive, wait } from "./app.mjs";
const root = resolve(process.argv[2]), out = resolve(process.argv[3]);
await drive(root, out, {}, async ({ c, has, click }) => {
  await click(".server", "web-01"); await click("dialog button", "Trust and connect"); await has("big-50000"); await click(".row", "big-50000", 2); await has("50,000 items"); await wait(800);
  await c.evaluate(`(()=>{const l=document.querySelector(".list");window.pr={n:0,blank:0,gaps:[]};let p=performance.now();const f=(t)=>{pr.gaps.push(t-p);p=t;pr.n++;const first=Math.floor(l.scrollTop/30),last=Math.floor((l.scrollTop+l.clientHeight-1)/30);const ys=new Set([...l.querySelectorAll(".row:not([hidden])")].map(r=>+r.id.slice(4)));if(!ys.has(first)||!ys.has(last))pr.blank++;pr.raf=requestAnimationFrame(f)};pr.raf=requestAnimationFrame(f)})()`);
  const bx = await c.evaluate(`(()=>{const b=document.querySelector(".list").getBoundingClientRect();return {x:b.x+200,y:b.y+200}})()`);
  for (const v of [2500, 30000]) {
    await c.evaluate(`Object.assign(pr,{n:0,blank:0,gaps:[]})`); const t = performance.now();
    await c.send("Input.synthesizeScrollGesture", { ...bx, yDistance: -v * 4, speed: v, gestureSourceType: "mouse" });
    console.log("     scroll", v, "px/s:", await c.evaluate(`({frames:pr.n,blankFrames:pr.blank,longest:Math.round(Math.max(...pr.gaps))})`), Math.round(performance.now() - t), "ms", await c.evaluate(`document.querySelector(".list").scrollTop`));
  }
});
