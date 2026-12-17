// A still video for Chromium's fake camera: a white page in slight
// perspective on a dark desk, in the Y4M format that Chromium reads.

import { writeFile } from "node:fs/promises";

const WIDTH = 640;
const HEIGHT = 480;
/** Page corners, clockwise from the top-left. The page fills about half the frame. */
const PAGE: [number, number][] = [
  [100, 60],
  [540, 80],
  [560, 430],
  [80, 410],
];
// Video luma is limited range (16..235); 235 becomes pure white, which the
// scanner reports as glare. Real paper under room light is darker.
const PAGE_LUMA = 200;
const DESK_LUMA = 45;
const TEXT_LUMA = 20;

/** True if (x, y) is inside the clockwise convex polygon. */
function inside(x: number, y: number): boolean {
  return PAGE.every(([ax, ay], i) => {
    const [bx, by] = PAGE[(i + 1) % PAGE.length]!;
    return (bx - ax) * (y - ay) - (by - ay) * (x - ax) >= 0;
  });
}

function lumaPlane(): Uint8Array {
  const luma = new Uint8Array(WIDTH * HEIGHT);
  for (let y = 0; y < HEIGHT; y++) {
    for (let x = 0; x < WIDTH; x++) {
      // A dark bar on the page stands for a line of text.
      const text = x >= 200 && x < 440 && y >= 200 && y < 220;
      luma[y * WIDTH + x] = inside(x, y) ? (text ? TEXT_LUMA : PAGE_LUMA) : DESK_LUMA;
    }
  }
  return luma;
}

/** Writes a one-frame 4:2:0 Y4M video to `path`; Chromium repeats the frame. */
export async function writeFakeCameraVideo(path: string): Promise<void> {
  const header = `YUV4MPEG2 W${WIDTH} H${HEIGHT} F30:1 Ip A1:1 C420jpeg\nFRAME\n`;
  // Gray has no color, so both chroma planes are at the midpoint.
  const chroma = new Uint8Array((WIDTH / 2) * (HEIGHT / 2)).fill(128);
  await writeFile(path, Buffer.concat([Buffer.from(header), lumaPlane(), chroma, chroma]));
}
