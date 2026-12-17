// Camera access: rear camera stream, torch, full-resolution capture and
// downscaled RGBA frames for live analysis.

import type { LiveFrame } from "../lib/contracts";
import { analysisSize } from "./mapping";

/** Opens the rear camera at the highest resolution the device gives, with fallbacks. */
export async function openCamera(): Promise<MediaStream> {
  if (!navigator.mediaDevices?.getUserMedia) {
    throw new CameraError("unsupported");
  }
  const attempts: MediaStreamConstraints[] = [
    {
      audio: false,
      video: {
        facingMode: { ideal: "environment" },
        width: { ideal: 3840 },
        height: { ideal: 2160 },
      },
    },
    { audio: false, video: { facingMode: { ideal: "environment" } } },
    { audio: false, video: true },
  ];
  let lastError: unknown = null;
  for (const constraints of attempts) {
    try {
      return await navigator.mediaDevices.getUserMedia(constraints);
    } catch (error) {
      lastError = error;
      // Only constraint problems are worth a retry; a denied permission stays denied.
      const name = error instanceof DOMException ? error.name : "";
      if (name !== "OverconstrainedError" && name !== "NotReadableError" && name !== "AbortError")
        break;
    }
  }
  throw lastError;
}

export function stopStream(stream: MediaStream | null): void {
  stream?.getTracks().forEach((track) => track.stop());
}

// Torch is part of the Image Capture spec and missing from the DOM typings.
type TorchCapabilities = MediaTrackCapabilities & { torch?: boolean };
type TorchConstraintSet = MediaTrackConstraintSet & { torch?: boolean };

export function supportsTorch(track: MediaStreamTrack): boolean {
  if (typeof track.getCapabilities !== "function") return false;
  try {
    return (track.getCapabilities() as TorchCapabilities).torch === true;
  } catch {
    return false;
  }
}

export async function setTorch(track: MediaStreamTrack, on: boolean): Promise<void> {
  const torch: TorchConstraintSet = { torch: on };
  await track.applyConstraints({ advanced: [torch] });
}

/** Full-resolution still: ImageCapture.takePhoto() when available, else the current video frame as JPEG. */
export async function captureFullResolution(
  video: HTMLVideoElement,
  track: MediaStreamTrack | null,
): Promise<Blob> {
  if (track && track.readyState === "live" && typeof ImageCapture !== "undefined") {
    try {
      return await new ImageCapture(track).takePhoto();
    } catch {
      // Some devices reject takePhoto (busy track, unsupported settings); use the video frame.
    }
  }
  return captureVideoFrame(video);
}

async function captureVideoFrame(video: HTMLVideoElement): Promise<Blob> {
  const width = video.videoWidth;
  const height = video.videoHeight;
  if (width === 0 || height === 0) throw new Error("The camera has no picture yet.");
  const canvas = document.createElement("canvas");
  canvas.width = width;
  canvas.height = height;
  const ctx = canvas.getContext("2d");
  if (!ctx) throw new Error("Canvas 2D is not available.");
  ctx.drawImage(video, 0, 0, width, height);
  return new Promise((resolve, reject) => {
    canvas.toBlob(
      (blob) => (blob ? resolve(blob) : reject(new Error("Could not encode the photo."))),
      "image/jpeg",
      0.95,
    );
  });
}

type Context2D = OffscreenCanvasRenderingContext2D | CanvasRenderingContext2D;

/** Draws video frames into one reusable canvas at analysis size. */
export class FrameGrabber {
  private ctx: Context2D | null = null;
  private width = 0;
  private height = 0;

  constructor(private readonly maxSide = 640) {}

  /** Returns a frame with a fresh RGBA buffer (safe to transfer), or null before the video has a picture. */
  grab(video: HTMLVideoElement): LiveFrame | null {
    const size = analysisSize(video.videoWidth, video.videoHeight, this.maxSide);
    if (size.width === 0 || size.height === 0) return null;
    const ctx = this.context(size.width, size.height);
    if (!ctx) return null;
    ctx.drawImage(video, 0, 0, size.width, size.height);
    const image = ctx.getImageData(0, 0, size.width, size.height);
    // getImageData allocates a new buffer for each call, so the view owns it.
    const rgba = new Uint8Array(image.data.buffer, image.data.byteOffset, image.data.byteLength);
    return { width: size.width, height: size.height, rgba, timestampMs: performance.now() };
  }

  private context(width: number, height: number): Context2D | null {
    if (this.ctx && this.width === width && this.height === height) return this.ctx;
    this.width = width;
    this.height = height;
    if (this.ctx) {
      this.ctx.canvas.width = width;
      this.ctx.canvas.height = height;
      return this.ctx;
    }
    if (typeof OffscreenCanvas !== "undefined") {
      this.ctx = new OffscreenCanvas(width, height).getContext("2d", { willReadFrequently: true });
    } else {
      const canvas = document.createElement("canvas");
      canvas.width = width;
      canvas.height = height;
      this.ctx = canvas.getContext("2d", { willReadFrequently: true });
    }
    return this.ctx;
  }
}

export type CameraErrorKind = "unsupported" | "denied" | "notFound" | "busy" | "other";

export class CameraError extends Error {
  constructor(readonly kind: CameraErrorKind) {
    super(kind);
    this.name = "CameraError";
  }
}

export function cameraErrorKind(error: unknown): CameraErrorKind {
  if (error instanceof CameraError) return error.kind;
  const name = error instanceof DOMException || error instanceof Error ? error.name : "";
  switch (name) {
    case "NotAllowedError":
    case "SecurityError":
      return "denied";
    case "NotFoundError":
    case "OverconstrainedError":
      return "notFound";
    case "NotReadableError":
    case "AbortError":
      return "busy";
    default:
      return "other";
  }
}

/** Short message for the camera screen. The Import button stays available in every case. */
export function cameraErrorMessage(error: unknown): string {
  switch (cameraErrorKind(error)) {
    case "unsupported":
      return "This browser cannot open the camera. You can import a photo instead.";
    case "denied":
      return "Camera access is blocked. Allow the camera in your browser settings, or import a photo.";
    case "notFound":
      return "No camera found. You can import a photo instead.";
    case "busy":
      return "The camera is in use by another app. Close it and try again, or import a photo.";
    default:
      return "The camera could not start. You can import a photo instead.";
  }
}
