import { render, screen, waitFor } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { describe, expect, it, vi } from "vitest";
import type { NexoraBridge } from "../bridge/contract";
import { AuthScreen } from "./AuthScreen";

function fakeBridge() {
  return {
    login: vi.fn(async () => {}),
    register: vi.fn(async () => {}),
  };
}

function renderAuth(mode: "preview" | "desktop" = "preview") {
  const bridge = fakeBridge();
  const onDone = vi.fn();
  render(<AuthScreen bridge={bridge as unknown as NexoraBridge} mode={mode} onDone={onDone} />);
  return { bridge, onDone };
}

describe("AuthScreen", () => {
  it("validates the email before calling the bridge", async () => {
    const user = userEvent.setup();
    const { bridge, onDone } = renderAuth();
    const submit = screen.getByRole("button", { name: /Enter preview/i });
    await user.click(submit);
    expect(screen.getByText("Enter a valid email address.")).toBeInTheDocument();
    await user.type(screen.getByLabelText("Email"), "not-an-email");
    await user.click(submit);
    expect(screen.getByText("Enter a valid email address.")).toBeInTheDocument();
    expect(bridge.login).not.toHaveBeenCalled();
    expect(onDone).not.toHaveBeenCalled();
  });

  it("requires at least 8 characters for sign-in", async () => {
    const user = userEvent.setup();
    const { bridge } = renderAuth();
    await user.type(screen.getByLabelText("Email"), "nova@example.com");
    await user.type(screen.getByLabelText("Password"), "short");
    await user.click(screen.getByRole("button", { name: /Enter preview/i }));
    expect(screen.getByText("Password must contain at least 8 characters.")).toBeInTheDocument();
    expect(bridge.login).not.toHaveBeenCalled();
  });

  it("signs in with valid credentials and calls onDone", async () => {
    const user = userEvent.setup();
    const { bridge, onDone } = renderAuth();
    await user.type(screen.getByLabelText("Email"), "  nova@example.com ");
    await user.type(screen.getByLabelText("Password"), "correct-horse");
    await user.click(screen.getByRole("button", { name: /Enter preview/i }));
    await waitFor(() => expect(bridge.login).toHaveBeenCalledWith("nova@example.com", "correct-horse"));
    await waitFor(() => expect(onDone).toHaveBeenCalledTimes(1));
  });

  it("reveals the error returned by the bridge", async () => {
    const user = userEvent.setup();
    const bridge = fakeBridge();
    bridge.login.mockRejectedValueOnce(new Error("The email or password is not correct."));
    render(<AuthScreen bridge={bridge as unknown as NexoraBridge} mode="preview" onDone={vi.fn()} />);
    await user.type(screen.getByLabelText("Email"), "nova@example.com");
    await user.type(screen.getByLabelText("Password"), "wrong-password");
    await user.click(screen.getByRole("button", { name: /Enter preview/i }));
    expect(await screen.findByText("The email or password is not correct.")).toBeInTheDocument();
  });

  it("validates account creation with stronger password and display name rules", async () => {
    const user = userEvent.setup();
    const { bridge, onDone } = renderAuth();
    await user.click(screen.getByRole("tab", { name: "Create account" }));
    expect(screen.getByRole("tab", { name: "Create account" })).toHaveAttribute("aria-selected", "true");
    await user.type(screen.getByLabelText("Email"), "new@example.com");
    const submit = screen.getByRole("button", { name: "Create account" });
    const password = screen.getByLabelText("Password");
    await user.type(password, "ninechars");
    await user.click(submit);
    expect(screen.getByText("Use at least 10 characters for your password.")).toBeInTheDocument();

    await user.type(password, "1");
    await user.click(submit);
    expect(screen.getByText("Enter a display name.")).toBeInTheDocument();
    expect(bridge.register).not.toHaveBeenCalled();

    await user.type(screen.getByLabelText("Display name"), "Nova Quinn");
    await user.click(submit);
    await waitFor(() => expect(bridge.register).toHaveBeenCalledWith("new@example.com", "ninechars1", "Nova Quinn"));
    await waitFor(() => expect(onDone).toHaveBeenCalledTimes(1));
  });

  it("toggles password visibility", async () => {
    const user = userEvent.setup();
    renderAuth();
    const password = screen.getByLabelText("Password");
    expect(password).toHaveAttribute("type", "password");
    await user.click(screen.getByRole("button", { name: /show password/i }));
    expect(password).toHaveAttribute("type", "text");
    await user.click(screen.getByRole("button", { name: /hide password/i }));
    expect(password).toHaveAttribute("type", "password");
  });
});
