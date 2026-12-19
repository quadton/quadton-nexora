import { render, screen } from "@testing-library/react";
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
