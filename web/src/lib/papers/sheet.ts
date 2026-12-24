import { clamp01, smoothstep } from '../math';

export type Rgb = [number, number, number];
export interface Tone {
  light: Rgb;
  shade: Rgb;
}

export interface Sheet {
  x: number;
  y: number;
  /** Width of the sheet in pixels when it faces the viewer. */
  size: number;
  /** Rotation around each axis, in radians. */
  tilt: { x: number; y: number; z: number };
  /** How far the sheet curls, and the ripple that travels across it. */
  bend: number;
  ripple: number;
  front: Tone;
  back: Tone;
  /** 0 is fully visible, 1 is the background color. */
  fog: number;
  background: Rgb;
}

const RIPPLE_HEIGHT = 0.26;
const HALF_HEIGHT = 0.66;
const CORNER = 0.3;
const CORNER_V = CORNER / (HALF_HEIGHT * 2);
const LIGHT = { x: -0.42, y: -0.52, z: 0.74 };
/** Where each written line ends, as a share of the width. */
const WRITTEN_LINES = [0.82, 0.82, 0.74, 0.5];

const hex = (color: string): Rgb => [
  parseInt(color.slice(1, 3), 16),
  parseInt(color.slice(3, 5), 16),
  parseInt(color.slice(5, 7), 16),
];
const tone = (light: string, shade: string): Tone => ({ light: hex(light), shade: hex(shade) });

export const tones = {
  gold: tone('#ffd668', '#cf942c'),
  cream: tone('#fff6df', '#cfb988'),
  pale: tone('#ffe9ae', '#dba63f'),
  back: tone('#c8922f', '#8f621c'),
  backOnAmber: tone('#d9a23a', '#a8741f'),
};

const stripCount = (size: number) => (size < 34 ? 7 : size < 52 ? 14 : 28);

/**
 * Draws a curled sheet of paper with a folded corner.
 *
 * The sheet bends around its vertical axis, so it is cut into vertical strips. Every strip is flat
 * enough to get a single color, based on how much it faces the light.
 */
export function drawSheet(ctx: CanvasRenderingContext2D, sheet: Sheet, shadow?: string) {
  const { x, y, size, tilt } = sheet;
  const strips = shadow ? 5 : stripCount(size);
  const sin = { x: Math.sin(tilt.x), y: Math.sin(tilt.y), z: Math.sin(tilt.z) };
  const cos = { x: Math.cos(tilt.x), y: Math.cos(tilt.y), z: Math.cos(tilt.z) };

  const rotate = (px: number, py: number, pz: number): [number, number, number] => {
    const rx = px * cos.y + pz * sin.y;
    const rz = pz * cos.y - px * sin.y;
    const ry = py * cos.x - rz * sin.x;
    return [rx * cos.z - ry * sin.z, rx * sin.z + ry * cos.z, py * sin.x + rz * cos.x];
  };

  // Walk along the curl from the left edge to the right edge.
  const edge: { x: number; z: number; angle: number; u: number }[] = [];
  let walkX = 0;
  let walkZ = 0;
  let centerX = 0;
  let centerZ = 0;
  for (let i = 0; i <= strips; i++) {
    const u = i / strips;
    const angle = sheet.bend * (u - 0.5) * 2 + RIPPLE_HEIGHT * Math.sin(u * 5.2 + sheet.ripple);
    edge.push({ x: walkX, z: walkZ, angle, u });
    centerX += walkX / (strips + 1);
    centerZ += walkZ / (strips + 1);
    walkX += Math.cos(angle) / strips;
    walkZ += Math.sin(angle) / strips;
  }

  const down = rotate(0, 1, 0);
  const point = (i: number, v: number): [number, number] => {
    const [px, py] = rotate(edge[i].x - centerX, 0, edge[i].z - centerZ);
    const offset = (v - 0.5) * HALF_HEIGHT * 2;
    return [x + (px + down[0] * offset) * size, y + (py + down[1] * offset) * size];
  };

  // Neighboring strips overlap by half a pixel, otherwise the background shows between them.
  const overlap = shadow ? 0 : 0.5 / ctx.getTransform().a;
  const fillStrip = (i: number, color: string, top: [number, number], bottom: number) => {
    const a = point(i, top[0]);
    const b = point(i + 1, top[1]);
    const c = point(i + 1, bottom);
    const d = point(i, bottom);
    const scale = overlap / (Math.hypot(b[0] - a[0], b[1] - a[1]) || 1);
    const ox = (b[0] - a[0]) * scale;
    const oy = (b[1] - a[1]) * scale;
    ctx.fillStyle = color;
    ctx.beginPath();
    ctx.moveTo(a[0] - ox, a[1] - oy);
    ctx.lineTo(b[0] + ox, b[1] + oy);
    ctx.lineTo(c[0] + ox, c[1] + oy);
    ctx.lineTo(d[0] - ox, d[1] - oy);
    ctx.fill();
  };

  const color = (from: Tone, brightness: number, darken = 1) => {
    const amount = smoothstep(brightness);
    const shine = Math.pow(clamp01(brightness), 14) * 0.35;
    const channels = sheet.background.map((background, i) => {
      const base = from.shade[i] + (from.light[i] - from.shade[i]) * amount;
      const lit = (base + (255 - base) * shine) * darken;
      return Math.round(lit + (background - lit) * sheet.fog);
    });
    return `rgb(${channels})`;
  };

  const order = Array.from({ length: strips }, (_, i) => {
    const middleX = (edge[i].x + edge[i + 1].x) / 2 - centerX;
    const middleZ = (edge[i].z + edge[i + 1].z) / 2 - centerZ;
    return { i, depth: rotate(middleX, 0, middleZ)[2] };
  }).sort((a, b) => a.depth - b.depth);

  const cornerTop = (u: number) => Math.max(0, u - 1 + CORNER) / (HALF_HEIGHT * 2);
  const corner: { i: number; top: [number, number]; brightness: number }[] = [];
  let facing = 0;
  let middleBrightness = 1;

  for (const { i } of order) {
    const top: [number, number] = [cornerTop(edge[i].u), cornerTop(edge[i + 1].u)];
    if (shadow) {
      fillStrip(i, shadow, top, 1);
      continue;
    }

    const angle = (edge[i].angle + edge[i + 1].angle) / 2;
    const normal = rotate(-Math.sin(angle), 0, Math.cos(angle));
    const isFront = normal[2] >= 0;
    const side = isFront ? 1 : -1;
    const brightness =
      0.12 + 0.98 * side * (normal[0] * LIGHT.x + normal[1] * LIGHT.y + normal[2] * LIGHT.z);
    fillStrip(i, color(isFront ? sheet.front : sheet.back, brightness), top, 1);

    if (!isFront) continue;
    facing++;
    if (Math.abs(i - strips / 2) < 1) middleBrightness = brightness;
    if (edge[i + 1].u > 1 - CORNER + 0.001) corner.push({ i, top, brightness });
  }

  for (const { i, top, brightness } of corner) {
    fillStrip(i, color(sheet.back, brightness + 0.05), top, CORNER_V);
  }

  if (facing === strips && size > 30) {
    ctx.strokeStyle = color(sheet.front, middleBrightness, 0.84);
    ctx.lineWidth = size * 0.03;
    ctx.lineCap = 'round';
    ctx.beginPath();
    WRITTEN_LINES.forEach((end, line) => {
      let started = false;
      edge.forEach(({ u }, i) => {
        if (u <= 0.15 || u >= end) return;
        const [px, py] = point(i, 0.42 + line * 0.125);
        if (started) ctx.lineTo(px, py);
        else ctx.moveTo(px, py);
        started = true;
      });
    });
    ctx.stroke();
  }
}
