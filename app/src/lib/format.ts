const dates = new Intl.DateTimeFormat("tr-TR", {
  day: "2-digit", month: "2-digit", year: "numeric", hour: "2-digit", minute: "2-digit",
});
/** What this computer is called in the UI. */
export const COMPUTER = navigator.userAgent.includes("Mac") ? "Bu Mac" : "Bilgisayarım";
const numbers = new Intl.NumberFormat("tr-TR", { maximumFractionDigits: 1 });

export const date = (seconds: number) => (seconds ? dates.format(seconds * 1000) : "");
export const count = (n: number) => numbers.format(n);

export function size(bytes: number): string {
  for (const unit of ["B", "KB", "MB", "GB"]) {
    if (bytes < 1024) return `${numbers.format(bytes)} ${unit}`;
    bytes /= 1024;
  }
  return `${numbers.format(bytes)} TB`;
}

export function permissions(mode: number): string {
  let text = "";
  for (let bit = 8; bit >= 0; bit--) text += (mode >> bit) & 1 ? "xwr"[bit % 3] : "-";
  return text;
}

/** Search ignores case and the ı/i difference: typing "index" also finds INDEX. */
export const fold = (text: string) => text.toLowerCase().replaceAll("ı", "i").replaceAll("\u0307", "");

export const join = (dir: string, name: string) => (dir.endsWith("/") ? dir + name : `${dir}/${name}`);
export const parent = (path: string) => path.replace(/\/[^/]*$/, "") || "/";
export const last = (path: string) => (path === "/" ? "/" : path.slice(path.lastIndexOf("/") + 1));
