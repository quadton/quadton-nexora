import { fireEvent, render, screen } from "@testing-library/react";
import { describe, expect, it } from "vitest";
import { GameArtwork } from "./GameArtwork";

const ART_KEYS = ["hollow-signal", "aurora-drift", "bramblewake", "cinder-court", "starless-vale", "glass-harbor", "emberwake", "low-orbit", "mosslight", "paper-kingdoms"] as const;

describe("GameArtwork", () => {
  it("renders unique poster compositions for every art key", () => {
    const { container } = render(
      <div>
        {ART_KEYS.map((key) => (
          <GameArtwork key={key} artKey={key} title={`Game ${key}`} />
        ))}
      </div>,
    );
    const images = screen.getAllByRole("img");
    expect(images).toHaveLength(ART_KEYS.length);
    const markup = new Set(images.map((image) => image.innerHTML));
    expect(markup.size).toBe(ART_KEYS.length);
    for (const image of images) {
      expect(image).toHaveAttribute("viewBox", "0 0 400 500");
      expect(image).toHaveAttribute("aria-label", expect.stringContaining("Cover artwork for"));
    }
    expect(container.querySelectorAll("svg")).toHaveLength(ART_KEYS.length);
  });

  it("falls back to the paper-kingdoms scene for an unknown or missing key", () => {
    const { rerender } = render(<GameArtwork artKey="paper-kingdoms" title="Fallback" />);
    const withKey = screen.getByRole("img").innerHTML;
    rerender(<GameArtwork artKey={null} title="Fallback" />);
    expect(screen.getByRole("img").innerHTML).toBe(withKey);
    expect(screen.getByRole("img")).toHaveAccessibleName("Cover artwork for Fallback");
  });

  it("shows an https cover image over the generated art", () => {
    const { container } = render(<GameArtwork artKey="paper-kingdoms" title="Counter-Strike 2" coverUrl="https://cdn.cloudflare.steamstatic.com/steam/apps/730/header.jpg" />);
    const image = screen.getByRole("img", { name: "Cover artwork for Counter-Strike 2" });
    expect(image.tagName).toBe("IMG");
    expect(image).toHaveAttribute("src", "https://cdn.cloudflare.steamstatic.com/steam/apps/730/header.jpg");
    expect(image).toHaveAttribute("referrerpolicy", "no-referrer");
    // The SVG stays underneath so a slow, blocked, or failed image never leaves an empty box.
    const fallback = container.querySelector(".game-artwork-fallback svg");
    expect(fallback).not.toBeNull();
    expect(fallback).toHaveAttribute("aria-hidden", "true");
    expect(screen.getAllByRole("img")).toHaveLength(1);
  });

  it("falls back to generated art when a cover image fails to load", () => {
    render(<GameArtwork artKey="mosslight" title="Fallback" coverUrl="https://cdn.example/missing.jpg" />);
    const image = screen.getByRole("img");
    expect(image.tagName).toBe("IMG");
    fireEvent.error(image);
    const fallback = screen.getByRole("img");
    expect(fallback.tagName).toBe("svg");
    expect(fallback).toHaveAttribute("aria-label", "Cover artwork for Fallback");
  });

  it("ignores non-https cover URLs and keeps the generated art", () => {
    render(<GameArtwork artKey="mosslight" title="Local" coverUrl="http://cdn.example/cover.jpg" />);
    expect(screen.getByRole("img").tagName).toBe("svg");
  });

  it("uses gradient ids that are unique per instance", () => {
    render(
      <div>
        <GameArtwork artKey="hollow-signal" title="One" />
        <GameArtwork artKey="hollow-signal" title="Two" />
      </div>,
    );
    const [first, second] = screen.getAllByRole("img");
    const firstId = first.querySelector("linearGradient")?.id;
    const secondId = second.querySelector("linearGradient")?.id;
    expect(firstId).toBeTruthy();
    expect(secondId).toBeTruthy();
    expect(firstId).not.toBe(secondId);
  });
});
