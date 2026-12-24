import { drawSheet, type Sheet } from './sheet';

export interface FlyingSheet extends Sheet {
  /** From -1 (far) to 1 (close). Decides the drawing order. */
  depth: number;
  /** Far away sheets are drawn out of focus. */
  blurred?: boolean;
  /** Distance to the surface below, in pixels. Leave it out for no shadow. */
  shadow?: number;
}

export interface Layers {
  main: HTMLCanvasElement;
  /** Optional canvases for scenes where something stands between the near and far sheets. */
  far?: HTMLCanvasElement;
  front?: HTMLCanvasElement;
  shadows?: HTMLCanvasElement;
}

const context = (canvas: HTMLCanvasElement) => canvas.getContext('2d')!;

/** Draws a list of sheets, with blur and shadows, onto one or more stacked canvases. */
export class PaperCanvas {
  #layers: Layers;
  #shadowColor: string;
  #sharp = document.createElement('canvas');
  #soft = document.createElement('canvas');

  constructor(layers: Layers, shadowColor: string) {
    this.#layers = layers;
    this.#shadowColor = shadowColor;
  }

  get width() {
    return this.#layers.main.clientWidth;
  }

  get height() {
    return this.#layers.main.clientHeight;
  }

  draw(sheets: FlyingSheet[], narrow: boolean) {
    if (!this.width) return;
    const { main, front, far, shadows } = this.#layers;
    const large = this.width * this.height > 700_000;
    const scale = Math.min(devicePixelRatio || 1, large ? 1.5 : 2);
    const visible = sheets
      .filter((sheet) => sheet.fog < 0.98 && sheet.size > 2)
      .sort((a, b) => a.depth - b.depth);

    const back = this.#open(main, scale);
    const top = front ? this.#open(front, scale) : back;

    this.#drawSoft(
      visible.filter((sheet) => sheet.blurred),
      { scale: narrow ? 0.7 : 0.5, blur: 0.6, own: far, onto: back },
      (ctx, sheet) => drawSheet(ctx, sheet),
    );
    this.#drawSoft(
      visible.filter((sheet) => sheet.shadow),
      { scale: narrow ? 0.25 : 0.18, blur: narrow ? 1.4 : 1.7, own: shadows, onto: top },
      (ctx, sheet) => {
        const distance = sheet.shadow ?? 0;
        const opacity = (0.42 * (1 - sheet.fog)).toFixed(3);
        const moved = { ...sheet, x: sheet.x + distance * 0.7, y: sheet.y + distance * 1.3 };
        drawSheet(ctx, moved, `rgb(${this.#shadowColor} / ${opacity})`);
      },
    );
    for (const sheet of visible) {
      if (!sheet.blurred) drawSheet(sheet.depth > 0 ? top : back, sheet);
    }
  }

  /** Small canvases are cheap to blur, and stretching them hides the missing pixels. */
  #drawSoft(
    sheets: FlyingSheet[],
    options: {
      scale: number;
      blur: number;
      own?: HTMLCanvasElement;
      onto: CanvasRenderingContext2D;
    },
    draw: (ctx: CanvasRenderingContext2D, sheet: FlyingSheet) => void,
  ) {
    const { scale, blur, own, onto } = options;
    if (!sheets.length && !own) return;

    const ctx = this.#open(this.#sharp, scale);
    sheets.forEach((sheet) => draw(ctx, sheet));

    const target = own ?? this.#soft;
    const soft = this.#open(target, scale);
    soft.filter = `blur(${blur}px)`;
    soft.drawImage(this.#sharp, 0, 0, this.width, this.height);
    soft.filter = 'none';
    if (!own) onto.drawImage(target, 0, 0, this.width, this.height);
  }

  #open(canvas: HTMLCanvasElement, scale: number) {
    const width = Math.round(this.width * scale);
    const height = Math.round(this.height * scale);
    if (canvas.width !== width || canvas.height !== height) {
      canvas.width = width;
      canvas.height = height;
    }
    const ctx = context(canvas);
    ctx.setTransform(scale, 0, 0, scale, 0, 0);
    ctx.clearRect(0, 0, this.width, this.height);
    return ctx;
  }
}
