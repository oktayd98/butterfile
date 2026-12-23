export interface GroupColor { label: string; fill: string; line: string; tint: string }

export const colors: Record<string, GroupColor> = {
  red: { label: "Kırmızı", fill: "#98372a", line: "#ff8f7c", tint: "#44292a" },
  orange: { label: "Turuncu", fill: "#8a5208", line: "#f3b25c", tint: "#42331f" },
  green: { label: "Yeşil", fill: "#53641f", line: "#b9cf6c", tint: "#343a26" },
  blue: { label: "Mavi", fill: "#235a99", line: "#7cbcff", tint: "#26384c" },
  purple: { label: "Mor", fill: "#6d4596", line: "#cba4f3", tint: "#382e46" },
  gray: { label: "Gri", fill: "#565b66", line: "#c3c7d1", tint: "#3a3c43" },
};
export const colorOf = (key: string) => colors[key] ?? colors.gray;
