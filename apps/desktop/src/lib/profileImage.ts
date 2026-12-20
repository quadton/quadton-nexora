import type { ProfileImageKind } from "../types";

export interface ProfileImageSpec {
  width: number;
  height: number;
  maxBytes: number;
  maxInputBytes: number;
  label: string;
}

/** Client-side targets. Images are center-cropped and resized before they touch disk or sync. */
export const PROFILE_IMAGE_SPECS: Record<ProfileImageKind, ProfileImageSpec> = {
  avatar: { width: 256, height: 256, maxBytes: 512 * 1024, maxInputBytes: 10 * 1024 * 1024, label: "Profile picture" },
  banner: { width: 1024, height: 512, maxBytes: 1024 * 1024, maxInputBytes: 10 * 1024 * 1024, label: "Banner" },
};

export const PROFILE_IMAGE_ACCEPT = "image/png,image/jpeg,image/webp";
const ALLOWED_TYPES = new Set(["image/png", "image/jpeg", "image/webp"]);

function formatBytes(bytes: number): string {
  if (bytes >= 1024 * 1024) return `${Math.round(bytes / (1024 * 1024))} MB`;
  return `${Math.round(bytes / 1024)} KB`;
}

export function dataUrlByteLength(dataUrl: string): number {
  const marker = dataUrl.indexOf(";base64,");
  if (marker < 0) return 0;
  const payload = dataUrl.slice(marker + ";base64,".length);
  const padding = payload.endsWith("==") ? 2 : payload.endsWith("=") ? 1 : 0;
  return Math.max(0, Math.floor((payload.length * 3) / 4) - padding);
}

export function validateProfileImageFile(file: Pick<File, "type" | "size" | "name">, kind: ProfileImageKind): string | null {
  const spec = PROFILE_IMAGE_SPECS[kind];
  if (!ALLOWED_TYPES.has((file.type || "").toLowerCase())) {
    return "Use a PNG, JPEG, or WebP image.";
  }
  if (file.size > spec.maxInputBytes) {
    return `That file is too large. Choose an image up to ${formatBytes(spec.maxInputBytes)}.`;
  }
  return null;
}

export function validateImageDataUrl(dataUrl: string, kind: ProfileImageKind): string | null {
  const spec = PROFILE_IMAGE_SPECS[kind];
  if (!/^data:image\/(png|jpeg|webp);base64,/.test(dataUrl)) {
    return "Use a PNG, JPEG, or WebP image.";
  }
  if (dataUrlByteLength(dataUrl) > spec.maxBytes) {
    return `${spec.label} must be ${formatBytes(spec.maxBytes)} or smaller.`;
  }
  return null;
}

function loadImageElement(file: File): Promise<HTMLImageElement> {
  return new Promise((resolve, reject) => {
    const url = URL.createObjectURL(file);
    const image = new Image();
    image.onload = () => {
      URL.revokeObjectURL(url);
      resolve(image);
    };
    image.onerror = () => {
      URL.revokeObjectURL(url);
      reject(new Error("This file could not be read as an image. Choose a PNG, JPEG, or WebP image."));
    };
    image.src = url;
  });
}

/** Validates, center-crops, resizes, and compresses a picked image into a small data URL. */
export async function prepareProfileImage(file: File, kind: ProfileImageKind): Promise<string> {
  const invalid = validateProfileImageFile(file, kind);
  if (invalid) throw new Error(invalid);
  const spec = PROFILE_IMAGE_SPECS[kind];
  const image = await loadImageElement(file);
  if (!image.naturalWidth || !image.naturalHeight) {
    throw new Error("This file could not be read as an image. Choose a PNG, JPEG, or WebP image.");
  }
  const canvas = document.createElement("canvas");
  canvas.width = spec.width;
  canvas.height = spec.height;
  const context = canvas.getContext("2d");
  if (!context) {
    throw new Error("This device cannot resize images. Choose a smaller PNG, JPEG, or WebP image.");
  }
  // Cover-fit: scale so the image fills the target, then keep the centered crop.
  const scale = Math.max(spec.width / image.naturalWidth, spec.height / image.naturalHeight);
  const cropWidth = spec.width / scale;
  const cropHeight = spec.height / scale;
  const sourceX = (image.naturalWidth - cropWidth) / 2;
  const sourceY = (image.naturalHeight - cropHeight) / 2;
  context.drawImage(image, sourceX, sourceY, cropWidth, cropHeight, 0, 0, spec.width, spec.height);

  const attempts: Array<[string, number]> = [
    ["image/webp", 0.86],
    ["image/jpeg", 0.86],
    ["image/jpeg", 0.7],
  ];
  for (const [mime, quality] of attempts) {
    let result: string;
    try {
      result = canvas.toDataURL(mime, quality);
    } catch {
      continue;
    }
    // Browsers without WebP encoding return a PNG data URL for a WebP request.
    if (mime === "image/webp" && !result.startsWith("data:image/webp")) continue;
    if (mime === "image/jpeg" && !result.startsWith("data:image/jpeg")) continue;
    if (dataUrlByteLength(result) <= spec.maxBytes) return result;
  }
  throw new Error(`${spec.label} is too large after resizing. Choose a smaller or simpler image.`);
}
