import { render, screen } from "@testing-library/react";
import { beforeEach, describe, expect, it } from "vitest";
import { FriendsPage } from "./FriendsPage";
import { AppProvider } from "../state/AppContext";
import { baseSnapshot, fakeBridge, Ready } from "../test/fixtures";

const TINY_IMAGE = "data:image/webp;base64,UklGRgAAAABXRUJQ";

beforeEach(() => {
  localStorage.clear();
  window.location.hash = "#/friends";
});

describe("Friends page profile picture and banner", () => {
  it("shows the uploaded banner and picture in the profile preview and friend avatars", async () => {
    const snapshot = await baseSnapshot();
    snapshot.profile = { ...snapshot.profile, avatarDataUrl: TINY_IMAGE, bannerDataUrl: TINY_IMAGE };
    snapshot.friends = snapshot.friends.map((friend, index) =>
      index === 0 ? { ...friend, avatarDataUrl: TINY_IMAGE } : friend,
    );
    snapshot.activityFeed = snapshot.activityFeed.map((entry, index) =>
      index === 0 ? { ...entry, avatarDataUrl: TINY_IMAGE } : entry,
    );
    const bridge = fakeBridge(snapshot);
    render(
      <AppProvider bridge={bridge}>
        <Ready>
          <FriendsPage />
        </Ready>
      </AppProvider>,
    );

    expect(await screen.findByText("Profile preview")).toBeInTheDocument();
    expect(screen.getByAltText("Profile banner")).toHaveAttribute("src", TINY_IMAGE);
    const previewAvatar = document.querySelector(".profile-preview-head .avatar img");
    expect(previewAvatar).toHaveAttribute("src", TINY_IMAGE);
    const images = document.querySelectorAll(".avatar img");
    // Profile preview + first friend + first feed entry use the uploaded picture.
    expect(images.length).toBeGreaterThanOrEqual(3);
    // Friends without a picture keep their initials on the color fallback.
    const friendAvatars = document.querySelectorAll(".friends-list .avatar");
    expect(friendAvatars[0].querySelector("img")).toHaveAttribute("src", TINY_IMAGE);
    expect(friendAvatars[1].querySelector("img")).toBeNull();
    expect(friendAvatars[1].textContent).not.toBe("");
  });
});
