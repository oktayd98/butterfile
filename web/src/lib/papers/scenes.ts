import { noise, smoothstep } from '../math';
import type { FlyingSheet } from './canvas';
import { tones, type Rgb } from './sheet';

interface Area {
  width: number;
  height: number;
  narrow: boolean;
}

const BLACK: Rgb = [0, 0, 0];
const AMBER: Rgb = [255, 214, 104];

/** The slow swaying that every flying sheet has in common. */
const sway = (item: number, time: number, curl = 1) => ({
  tilt: {
    x: -0.35 + Math.sin(time * (0.5 + noise(item, 4) * 0.3) + item * 2.1) * 0.5,
    y: 0,
    z: Math.sin(time * (0.36 + noise(item, 5) * 0.2) + item * 3.7) * 0.5,
  },
  bend: 0.12 + Math.sin(time * (1.1 + noise(item, 6) * 0.7) + item) * 0.62 * curl,
  ripple: time * 1.3 + item * 2,
  back: tones.back,
});

/** Sheets that circle the logo while they rise. */
export function orbit(area: Area, time: number, pointer: { x: number; y: number }) {
  const { width, height, narrow } = area;
  const count = narrow ? 11 : 20;
  const radius = width / 2.2;

  return Array.from({ length: count }, (_, i): FlyingSheet => {
    const progress = (time / (narrow ? 22 : 26) + i / count + noise(i, 1) * 0.03) % 1;
    const angle = i * 2.4 + time * (0.3 + noise(i, 2) * 0.08);
    const distance = (0.52 + noise(i, 3) * 0.3) * (0.86 + progress * 0.34);
    const depth = Math.sin(angle);
    const x = width * 0.5 + Math.cos(angle) * distance * radius - pointer.x * depth * 14;
    const y = height * (0.95 - progress * 0.9) + depth * radius * 0.1 - pointer.y * depth * 10;

    const ends = Math.min(smoothstep(progress / 0.14), smoothstep((1 - progress) / 0.16));
    const awayFromHeading = narrow ? 1 : smoothstep((x - width * 0.2) / (width * 0.1));
    const distanceFade = depth < 0 ? 1 + depth * 0.62 : 1;
    const pose = sway(i, time);

    return {
      ...pose,
      tilt: { ...pose.tilt, y: Math.cos(angle) * 0.75 + Math.sin(time * 0.6 + i) * 0.35 },
      x,
      y,
      depth,
      size:
        radius *
        (narrow ? 0.15 : 0.125) *
        (0.82 + noise(i, 7) * 0.36) *
        (1 + depth * 0.32) *
        (0.6 + ends * 0.4),
      front: i % 3 === 0 ? tones.gold : tones.cream,
      fog: 1 - ends * awayFromHeading * distanceFade,
      background: BLACK,
      blurred: depth < -0.45,
      shadow: depth > 0 ? 6 + depth * 12 : undefined,
    };
  });
}

/** Sheets that rise next to the download button. `clearBelow` is the bottom of the text. */
export function rise(area: Area, time: number, clearBelow: number) {
  const { width, height, narrow } = area;
  const count = narrow ? 4 : 9;

  return Array.from({ length: count }, (_, i): FlyingSheet => {
    const depth = noise(i, 2) * 2 - 1;
    const duration = narrow ? 15 : 24 - depth * 5;
    const progress = (time / duration + i / count + noise(i, 1) * 0.05) % 1;
    const column = narrow ? 0.1 + ((i * 0.31 + 0.1) % 0.8) : 0.76 + ((i * 0.37) % 0.22);
    const drift =
      Math.sin(time * 0.32 + i * 2) * (narrow ? 14 : 46) + progress * (narrow ? 20 : 60);
    const pose = sway(i, time);

    return {
      ...pose,
      tilt: { ...pose.tilt, y: Math.sin(time * 0.42 + i * 1.7) * 0.8 },
      x: width * column + drift,
      y: narrow
        ? height + 50 - progress * (height - clearBelow + 40)
        : height + 110 - progress * (height + 60),
      depth,
      size: narrow ? 38 + noise(i, 7) * 18 : 74 + depth * 38,
      front: i % 3 === 2 ? tones.pale : tones.cream,
      back: tones.backOnAmber,
      fog: 1 - Math.min(smoothstep(progress / 0.05), smoothstep((1 - progress) / 0.3)),
      background: AMBER,
      shadow: narrow ? 10 : 20 + depth * 12,
    };
  });
}

interface Box {
  left: number;
  top: number;
  width: number;
  height: number;
}

/** Sheets that travel between the two panels of the drag and drop demo. */
export function exchange(time: number, computer: Box, server: Box, stacked: boolean) {
  const count = 4;

  return Array.from({ length: count }, (_, i): FlyingSheet => {
    const cycle = time / 3.4 + i / count;
    const progress = cycle % 1;
    const item = i + Math.floor(cycle) * count;
    const upload = i % 2 === 0;
    const position = upload ? progress : 1 - progress;
    const along = 0.28 + noise(item, 1) * 0.46;
    const arc = Math.sin(progress * Math.PI) * (noise(item, 2) - 0.5) * 60;

    const from = stacked
      ? { x: computer.left + computer.width * along, y: computer.top + computer.height }
      : { x: computer.left + computer.width, y: computer.top + computer.height * along };
    const to = stacked
      ? { x: server.left + server.width * along, y: server.top }
      : { x: server.left, y: server.top + server.height * along };
    const pose = sway(item, time, 0.9);

    return {
      ...pose,
      tilt: { ...pose.tilt, y: Math.sin(time * 0.7 + item) * 0.6 },
      x: from.x + (to.x - from.x) * position + (stacked ? arc : 0),
      y: from.y + (to.y - from.y) * position + (stacked ? 0 : arc),
      depth: 0,
      size: 40 * Math.min(smoothstep(progress / 0.22), smoothstep((1 - progress) / 0.22)),
      front: upload ? tones.gold : tones.cream,
      fog: 0,
      background: BLACK,
    };
  });
}

interface Scrap {
  item: number;
  x: number;
  y: number;
  speedX: number;
  speedY: number;
  age: number;
  life: number;
  size: number;
}

/** The handful of sheets that scatter when a file is dropped. */
export class Burst {
  #scraps: Scrap[] = [];

  add(x: number, y: number) {
    for (let item = 0; item < 8; item++) {
      const angle = -Math.PI / 2 + (item - 3.5) * 0.62;
      const speed = 260 + ((item * 37) % 90);
      this.#scraps.push({
        item,
        x,
        y,
        speedX: Math.cos(angle) * speed,
        speedY: Math.sin(angle) * speed,
        age: 0,
        life: 1.5 + (item % 3) * 0.18,
        size: 30 + ((item * 13) % 16),
      });
    }
  }

  step(time: number, delta: number): FlyingSheet[] {
    const drag = Math.exp(-delta * 2.6);
    this.#scraps = this.#scraps.filter((scrap) => (scrap.age += delta) < scrap.life);

    return this.#scraps.map((scrap) => {
      scrap.speedX *= drag;
      scrap.speedY = scrap.speedY * drag + 60 * delta;
      scrap.x += scrap.speedX * delta;
      scrap.y += scrap.speedY * delta;
      const pose = sway(scrap.item, time);

      return {
        ...pose,
        tilt: {
          x: pose.tilt.x,
          y: Math.sin(scrap.age * 2.2 + scrap.item) * 0.9,
          z: scrap.item + scrap.age * 0.7,
        },
        x: scrap.x,
        y: scrap.y,
        depth: 1,
        size:
          scrap.size *
          Math.min(smoothstep(scrap.age / 0.18), smoothstep((scrap.life - scrap.age) / 0.6)),
        front: scrap.item % 2 ? tones.cream : tones.gold,
        fog: 0,
        background: BLACK,
      };
    });
  }
}
