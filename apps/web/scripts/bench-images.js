// Synthetic test photos for the WASM benchmarks (bench-wasm.ts in Node.js, bench-browser.ts
// in a browser). Plain JavaScript, so that the browser can load it without a build step.

/**
 * A light page with a shadow gradient on a dark desk, as RGBA.
 * @param {number} width
 * @param {number} height
 * @returns {Uint8Array}
 */
export function page(width, height) {
  const rgba = new Uint8Array(width * height * 4);
  for (let y = 0; y < height; y++) {
    for (let x = 0; x < width; x++) {
      const inside =
        x > width / 8 && x < (width * 7) / 8 && y > height / 10 && y < (height * 9) / 10;
      const text = inside && y % 40 < 3 && x % 9 < 6;
      const base = inside ? (text ? 40 : 235 - Math.floor((60 * x) / width)) : 50;
      const i = (y * width + x) * 4;
      rgba[i] = base;
      rgba[i + 1] = base - 3;
      rgba[i + 2] = base - 10;
      rgba[i + 3] = 255;
    }
  }
  return rgba;
}

/**
 * A light page whose top and bottom edges bow by 4% of its height, like a page of an open
 * book, with text lines that follow the bow, as RGBA.
 * @param {number} width
 * @param {number} height
 * @returns {Uint8Array}
 */
export function bookPage(width, height) {
  const rgba = new Uint8Array(width * height * 4);
  const [left, right] = [width / 8, (width * 7) / 8];
  const [top, bottom] = [height / 10, (height * 9) / 10];
  for (let x = 0; x < width; x++) {
    const t = (x - left) / (right - left);
    const bow = t >= 0 && t <= 1 ? 0.04 * (bottom - top) * 4 * t * (1 - t) : 0;
    for (let y = 0; y < height; y++) {
      const v = (y + bow * (1 - (2 * (y - top)) / (bottom - top)) - top) / (bottom - top);
      const inside = t > 0 && t < 1 && v > 0 && v < 1;
      const text = inside && v > 0.1 && v < 0.9 && (v * 60) % 1 < 0.3 && x % 9 < 6;
      const base = inside ? (text ? 40 : 230) : 50;
      const i = (y * width + x) * 4;
      rgba[i] = base;
      rgba[i + 1] = base - 3;
      rgba[i + 2] = base - 10;
      rgba[i + 3] = 255;
    }
  }
  return rgba;
}
