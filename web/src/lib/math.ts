export const clamp01 = (value: number) => Math.max(0, Math.min(1, value));

export const smoothstep = (value: number) => {
  const x = clamp01(value);
  return x * x * (3 - 2 * x);
};

/** Stable pseudo-random number between 0 and 1 for an item and a property. */
export const noise = (item: number, property: number) => {
  const value = Math.sin(item * 127.1 + property * 311.7) * 43758.5453;
  return value - Math.floor(value);
};
