// Choosing the key file of a server in the file window of Windows.
// First: cargo tauri build --no-bundle --features demo-server
// Usage (from the repository root): node app/e2e/browse.mjs . <screenshot folder>
import { execFileSync } from "node:child_process";
import { mkdirSync, mkdtempSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join, resolve } from "node:path";
import { drive, wait } from "./app.mjs";
const root = resolve(process.argv[2]), out = resolve(process.argv[3]);

const dir = mkdtempSync(join(tmpdir(), "bf-browse-")), away = mkdtempSync(join(tmpdir(), "bf-keys-"));
mkdirSync(dir + "/.ssh");
for (const path of [dir + "/.ssh/id_ed25519", dir + "/.ssh/id_rsa", away + "/shop key"]) writeFileSync(path, "-----BEGIN OPENSSH PRIVATE KEY-----\n");
writeFileSync(dir + "/.ssh/id_rsa.pub", "ssh-rsa AAAA");

/** Waits for the file window of the app, enters `path` and opens it; without a path it is cancelled. */
function answer(pid, path) {
  const script = `
$ErrorActionPreference = "Stop"
Add-Type -Namespace B -Name W -MemberDefinition @'
[DllImport("user32.dll", CharSet=CharSet.Unicode)] public static extern IntPtr FindWindowEx(IntPtr p, IntPtr a, string c, string t);
[DllImport("user32.dll")] public static extern uint GetWindowThreadProcessId(IntPtr w, out uint p);
[DllImport("user32.dll")] public static extern IntPtr GetDlgItem(IntPtr w, int id);
[DllImport("user32.dll", CharSet=CharSet.Unicode)] public static extern int GetWindowText(IntPtr w, System.Text.StringBuilder s, int n);
[DllImport("user32.dll")] public static extern IntPtr GetWindow(IntPtr w, uint c);
[DllImport("user32.dll")] public static extern bool IsWindowEnabled(IntPtr w);
[DllImport("user32.dll", CharSet=CharSet.Unicode)] public static extern IntPtr SendMessage(IntPtr w, uint m, IntPtr a, string b);
[DllImport("user32.dll")] public static extern bool PostMessage(IntPtr w, uint m, IntPtr a, IntPtr b);
'@
$zero = [IntPtr]::Zero
for ($i = 0; $i -lt 100; $i++) {
  $w = $zero
  while (($w = [B.W]::FindWindowEx($zero, $w, "#32770", "Choose a key file")) -ne $zero) {
    $p = 0; [void][B.W]::GetWindowThreadProcessId($w, [ref]$p)
    if ($p -eq ${pid}) { break }
  }
  if ($w -ne $zero) { break }
  Start-Sleep -Milliseconds 100
}
if ($w -eq $zero) { throw "no file window" }
Start-Sleep -Milliseconds 700
$owner = [B.W]::GetWindow($w, 4)
"modal=" + ($owner -ne $zero -and -not [B.W]::IsWindowEnabled($owner))
$text = New-Object System.Text.StringBuilder 100
[void][B.W]::GetWindowText([B.W]::GetDlgItem($w, 2), $text, 100)
"cancel=$text"
if ($env:KEY_PATH) {
  [void][B.W]::SendMessage([B.W]::GetDlgItem($w, 1148), 0x000C, $zero, $env:KEY_PATH)
  Start-Sleep -Milliseconds 200
  [void][B.W]::PostMessage($w, 0x0111, [IntPtr]1, $zero)
} else { [void][B.W]::PostMessage($w, 0x0111, [IntPtr]2, $zero) }`;
  return execFileSync("powershell", ["-NoProfile", "-NonInteractive", "-EncodedCommand", Buffer.from("$ProgressPreference='SilentlyContinue'\n" + script, "utf16le").toString("base64")], { env: { ...process.env, KEY_PATH: path ?? "" } }).toString().trim();
}

await drive(root, out, { BUTTERFILE_LOCAL_DIR: dir }, async ({ app, c, shot, until, has, click, type, pick, ok }) => {
  const key = () => c.evaluate(`document.getElementById("server-key").value`);
  const browse = async (path) => {
    await click("dialog button", "Browse");
    const said = answer(app.pid, path);
    await until(`![...document.querySelectorAll("dialog button")].find(b=>b.innerText.trim()==="Browse").disabled`, "file window closed");
    return said;
  };
  await has("backup"); await click(".foot button", "Add server");
  await until(`document.getElementById("server-key")?.value==="~/.ssh/id_ed25519"`, "key found"); await wait(100); await shot("100-browse");
  const said = await browse(null);
  ok(said.includes("modal=True"), "the file window belongs to the app"); ok(said.includes("cancel=Cancel"), "it is in English: " + said.split("\n").pop());
  ok((await key()) === "~/.ssh/id_ed25519", "cancelling changes nothing");
  await browse(join(dir, ".ssh", "id_rsa")); ok((await key()) === "~/.ssh/id_rsa", "a key from the usual folder is selected in the list");
  await browse(join(dir, ".ssh", "id_ed25519")); await browse(join(dir, ".ssh", "id_rsa.pub")); ok((await key()) === "~/.ssh/id_rsa", "the public half leads to the private key");
  await browse(join(away, "shop key")); ok((await key()) === join(away, "shop key"), "a key from another folder: " + (await key())); await shot("101-browsed");
  await pick("server-key", "Another file"); await until(`document.activeElement.matches("input#server-key")`, "path field"); await type("D:/x"); await shot("102-typing");
  await browse(join(away, "shop key")); ok((await key()) === join(away, "shop key"), "works while a path is being typed");
});
for (const d of [dir, away]) rmSync(d, { recursive: true, force: true });
