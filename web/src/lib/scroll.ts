import { clamp01 } from './math';
import { prefersReducedMotion } from './motion';

/**
 * Two effects follow the scroll position:
 * - [data-tilt] panels lie back and straighten up as they come into view (--tilt goes from 1 to 0).
 * - [data-curl] sections fold their top corner further as they come into view (--curl in pixels).
 */
export function followScroll() {
  const tilted = document.querySelectorAll<HTMLElement>('[data-tilt]');
  const curled = document.querySelectorAll<HTMLElement>('[data-curl]');
  let scheduled = false;

  const update = () => {
    scheduled = false;
    const still = prefersReducedMotion();

    tilted.forEach((panel) => {
      const top = panel.parentElement!.getBoundingClientRect().top / innerHeight;
      const tilt = panel.dataset.tilt === 'early' ? (top - 0.12) / 0.62 : (top - 0.3) / 0.7;
      panel.style.setProperty('--tilt', still ? '0' : clamp01(tilt).toFixed(3));
    });

    curled.forEach((section) => {
      const shown = still ? 0.6 : clamp01(1 - section.getBoundingClientRect().top / innerHeight);
      const largest = Math.min(280, Math.max(76, innerWidth * 0.18));
      section.style.setProperty('--curl', `${Math.round((0.05 + shown * 0.95) * largest)}px`);
    });
  };
  const schedule = () => {
    if (scheduled) return;
    scheduled = true;
    requestAnimationFrame(update);
  };

  addEventListener('scroll', schedule, { passive: true });
  addEventListener('resize', schedule);
  update();
}
