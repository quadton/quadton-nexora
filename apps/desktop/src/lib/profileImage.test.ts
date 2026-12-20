import { describe, expect, it } from "vitest";
import { dataUrlByteLength, PROFILE_IMAGE_SPECS, validateImageDataUrl, validateProfileImageFile } from "./profileImage";

function fileLike(type: string, size: number) {
  return { type, size, name: "pick" };
}

describe("profile image client rules", () => {
  it("keeps the avatar at 256x256 and the banner at 1024x512 with small byte caps", () => {
    expect(PROFILE_IMAGE_SPECS.avatar.width).toBe(256);
    expect(PROFILE_IMAGE_SPECS.avatar.height).toBe(256);
    expect(PROFILE_IMAGE_SPECS.avatar.maxBytes).toBe(512 * 1024);
    expect(PROFILE_IMAGE_SPECS.banner.width).toBe(1024);
    expect(PROFILE_IMAGE_SPECS.banner.height).toBe(512);
    expect(PROFILE_IMAGE_SPECS.banner.maxBytes).toBe(1024 * 1024);
  });

  it("accepts PNG, JPEG, and WebP files and rejects other types", () => {
    expect(validateProfileImageFile(fileLike("image/png", 120_000), "avatar")).toBeNull();
    expect(validateProfileImageFile(fileLike("image/jpeg", 900_000), "banner")).toBeNull();
    expect(validateProfileImageFile(fileLike("image/webp", 40_000), "avatar")).toBeNull();
    expect(validateProfileImageFile(fileLike("image/gif", 40_000), "avatar")).toBe("Use a PNG, JPEG, or WebP image.");
    expect(validateProfileImageFile(fileLike("image/svg+xml", 40_000), "banner")).toBe("Use a PNG, JPEG, or WebP image.");
  });

  it("rejects files that are too large before reading them", () => {
    expect(validateProfileImageFile(fileLike("image/png", 11 * 1024 * 1024), "avatar")).toMatch(/too large/i);
    expect(validateProfileImageFile(fileLike("image/png", 10 * 1024 * 1024), "banner")).toBeNull();
  });

  it("measures base64 data URLs and checks format and size caps", () => {
    expect(dataUrlByteLength("data:image/png;base64,AAAA")).toBe(3);
    expect(dataUrlByteLength("not-a-data-url")).toBe(0);
    const small = "data:image/png;base64,UklGRgAAAABXRUJQ";
    expect(validateImageDataUrl(small, "avatar")).toBeNull();
    expect(validateImageDataUrl("data:image/gif;base64,AAAA", "banner")).toBe("Use a PNG, JPEG, or WebP image.");
    const oversizedAvatar = `data:image/png;base64,${"A".repeat(800_000)}`;
    expect(validateImageDataUrl(oversizedAvatar, "avatar")).toBe("Profile picture must be 512 KB or smaller.");
    expect(validateImageDataUrl(oversizedAvatar, "banner")).toBeNull();
    const oversizedBanner = `data:image/webp;base64,${"A".repeat(1_500_000)}`;
    expect(validateImageDataUrl(oversizedBanner, "banner")).toBe("Banner must be 1 MB or smaller.");
  });
});
