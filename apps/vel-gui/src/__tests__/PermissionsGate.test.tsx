import { describe, it, expect, vi, beforeEach } from "vitest";
import { render, screen, waitFor } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { PermissionsGate, RestartBanner } from "../components/PermissionsGate";

const mockInvoke = vi.fn();

vi.mock("@tauri-apps/api/core", () => ({
  invoke: (...args: unknown[]) => mockInvoke(...args),
}));

beforeEach(() => {
  vi.clearAllMocks();
  mockInvoke.mockResolvedValue(undefined);
});

describe("PermissionsGate idle phase", () => {
  it("renders heading and description", () => {
    render(<PermissionsGate onCheck={vi.fn()} />);
    expect(screen.getByText("Accessibility Required")).toBeInTheDocument();
    expect(screen.getByText(/needs Accessibility permission/i)).toBeInTheDocument();
  });

  it("shows Open System Settings button", () => {
    render(<PermissionsGate onCheck={vi.fn()} />);
    expect(screen.getByRole("button", { name: /open system settings/i })).toBeInTheDocument();
  });

  it("calls request_permissions and transitions to waiting on button click", async () => {
    render(<PermissionsGate onCheck={vi.fn()} />);
    await userEvent.click(screen.getByRole("button", { name: /open system settings/i }));

    expect(mockInvoke).toHaveBeenCalledWith("request_permissions");
    await waitFor(() =>
      expect(screen.getByText(/system settings is open/i)).toBeInTheDocument()
    );
  });
});

describe("PermissionsGate waiting phase", () => {
  async function renderWaiting(onCheck = vi.fn()) {
    render(<PermissionsGate onCheck={onCheck} />);
    await userEvent.click(screen.getByRole("button", { name: /open system settings/i }));
    await waitFor(() => screen.getByRole("button", { name: /check/i }));
  }

  it("shows instructions for granting access", async () => {
    await renderWaiting();
    expect(screen.getByText(/privacy/i)).toBeInTheDocument();
  });

  it("shows Check and Back buttons", async () => {
    await renderWaiting();
    expect(screen.getByRole("button", { name: /check/i })).toBeInTheDocument();
    expect(screen.getByRole("button", { name: /back/i })).toBeInTheDocument();
  });

  it("calls onCheck when Check is clicked", async () => {
    const onCheck = vi.fn();
    await renderWaiting(onCheck);
    await userEvent.click(screen.getByRole("button", { name: /check/i }));
    expect(onCheck).toHaveBeenCalledOnce();
  });

  it("returns to idle phase when Back is clicked", async () => {
    await renderWaiting();
    await userEvent.click(screen.getByRole("button", { name: /back/i }));
    await waitFor(() =>
      expect(screen.getByRole("button", { name: /open system settings/i })).toBeInTheDocument()
    );
  });
});

describe("RestartBanner", () => {
  it("renders restart message", () => {
    render(<RestartBanner />);
    expect(screen.getByText(/restart vel/i)).toBeInTheDocument();
  });

  it("mentions input capture", () => {
    render(<RestartBanner />);
    expect(screen.getByText(/input capture/i)).toBeInTheDocument();
  });
});
