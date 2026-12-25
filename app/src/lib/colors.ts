export interface GroupColor { label: string; fill: string; line: string; tint: string }

/** The values are in app.css, because they differ between the light and the dark theme. */
const color = (label: string, key = label.toLowerCase()): GroupColor =>
  ({ label, fill: `var(--${key}-fill)`, line: `var(--${key}-line)`, tint: `var(--${key}-tint)` });

export const colors: Record<string, GroupColor> = {
  red: color("Red"), orange: color("Orange"), green: color("Green"), teal: color("Teal"),
  blue: color("Blue"), purple: color("Purple"), pink: color("Pink"), gray: color("Gray"),
};
export const colorOf = (key: string) => colors[key] ?? colors.gray;
/** A color that no group has yet, if there is one. */
export const freeColor = (groups: { color: string }[]) => Object.keys(colors).find((key) => !groups.some((g) => g.color === key)) ?? "blue";
