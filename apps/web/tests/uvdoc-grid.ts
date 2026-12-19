/** A small inset in the same normalized x/y planes as the UVDoc output. */
export function insetGrid(): number[] {
  return Array.from({ length: 2 * 45 * 31 }, (_, i) =>
    Math.fround(0.85 * (i < 45 * 31 ? (i % 31) / 15 - 1 : (Math.floor(i / 31) % 45) / 22 - 1)),
  );
}
