const reducedMotion = () => matchMedia('(prefers-reduced-motion: reduce)');

export const prefersReducedMotion = () => reducedMotion().matches;

export const isNarrow = () => matchMedia('(max-width: 900px)').matches;

/** Timers that belong together and are cleared together. */
export class Timeline {
  #timers = new Set<ReturnType<typeof setTimeout>>();

  after(ms: number, run: () => void) {
    const timer = setTimeout(() => {
      this.#timers.delete(timer);
      run();
    }, ms);
    this.#timers.add(timer);
  }

  clear() {
    this.#timers.forEach(clearTimeout);
    this.#timers.clear();
  }
}

/**
 * Plays something while the element is on screen and stops it when it leaves,
 * or when the visitor asks for reduced motion.
 */
export function playInView(element: Element, play: () => void, stop: () => void) {
  const query = reducedMotion();
  let visible = false;

  const update = () => (visible && !query.matches ? play() : stop());
  const observer = new IntersectionObserver(
    ([entry]) => {
      if (entry.isIntersecting === visible) return;
      visible = entry.isIntersecting;
      update();
    },
    { threshold: 0.2 },
  );

  observer.observe(element);
  query.addEventListener('change', update);
  return () => {
    observer.disconnect();
    query.removeEventListener('change', update);
    stop();
  };
}

export interface Frame {
  /** Seconds since the page opened. */
  time: number;
  /** Seconds since the previous frame. */
  delta: number;
  /** True when only a single still image should be drawn. */
  still: boolean;
}

/** Draws every frame while the element is on screen, or once for reduced motion. */
export function drawInView(element: Element, draw: (frame: Frame) => void) {
  const query = reducedMotion();
  let visible = false;
  let request = 0;
  let previous = 0;

  const tick = (now: number) => {
    const delta = previous ? Math.min((now - previous) / 1000, 0.05) : 1 / 60;
    previous = now;
    draw({ time: now / 1000, delta, still: false });
    request = requestAnimationFrame(tick);
  };
  const update = () => {
    cancelAnimationFrame(request);
    previous = 0;
    if (!visible) return;
    if (query.matches) draw({ time: 20, delta: 0, still: true });
    else request = requestAnimationFrame(tick);
  };

  const intersection = new IntersectionObserver(
    ([entry]) => {
      visible = entry.isIntersecting;
      update();
    },
    { rootMargin: '80px' },
  );
  const resize = new ResizeObserver(() => query.matches && update());

  intersection.observe(element);
  resize.observe(element);
  query.addEventListener('change', update);
  return () => {
    intersection.disconnect();
    resize.disconnect();
    query.removeEventListener('change', update);
    cancelAnimationFrame(request);
  };
}
