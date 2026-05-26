import { describe, it, expect, vi, beforeEach } from "vitest";
import { render, screen, waitFor } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import App from "../App";

const mockInvoke = vi.fn();

vi.mock("@tauri-apps/api/core", () => ({
  invoke: (...args: unknown[]) => mockInvoke(...args),
}));

// TopologyEditor calls get_topology on mount; stub it to avoid noise in App tests.
vi.mock("../components/TopologyEditor", () => ({
  TopologyEditor: () => null,
}));

const idleStatus = {
  mode: "idle",
  port: null,
  server_name: null,
  peers: [],
  permissions_granted: true,
  needs_restart: false,
};

const serverStatus = {
  mode: "server",
  port: 7270,
  server_name: null,
  peers: [{ id: "abc", name: "laptop" }],
  permissions_granted: true,
  needs_restart: false,
};

const clientStatus = {
  mode: "client",
  port: null,
  server_name: "desktop",
  peers: [],
  permissions_granted: true,
  needs_restart: false,
};

const noPermStatus = {
  mode: "idle",
  port: null,
  server_name: null,
  peers: [],
  permissions_granted: false,
  needs_restart: false,
};

const needsRestartStatus = { ...idleStatus, needs_restart: true };

beforeEach(() => {
  vi.clearAllMocks();
});

describe("App loading state", () => {
  it("shows loading while status is null", () => {
    mockInvoke.mockReturnValue(new Promise(() => {}));
    render(<App />);
    expect(screen.getByText(/loading/i)).toBeInTheDocument();
  });
});

describe("App idle mode", () => {
  beforeEach(() => {
    mockInvoke.mockImplementation((cmd: string) => {
      if (cmd === "get_status") return Promise.resolve(idleStatus);
      return Promise.resolve();
    });
  });

  it("shows idle badge and both action buttons", async () => {
    render(<App />);
    await waitFor(() => expect(screen.getByText("idle")).toBeInTheDocument());
    expect(screen.getByRole("button", { name: /start as server/i })).toBeInTheDocument();
    expect(screen.getByRole("button", { name: /start as client/i })).toBeInTheDocument();
  });

  it("invokes start_server on button click", async () => {
    render(<App />);
    await waitFor(() => screen.getByRole("button", { name: /start as server/i }));
    await userEvent.click(screen.getByRole("button", { name: /start as server/i }));
    expect(mockInvoke).toHaveBeenCalledWith("start_server");
  });

  it("invokes start_client on button click", async () => {
    render(<App />);
    await waitFor(() => screen.getByRole("button", { name: /start as client/i }));
    await userEvent.click(screen.getByRole("button", { name: /start as client/i }));
    expect(mockInvoke).toHaveBeenCalledWith("start_client");
  });
});

describe("App server mode", () => {
  beforeEach(() => {
    mockInvoke.mockImplementation((cmd: string) => {
      if (cmd === "get_status") return Promise.resolve(serverStatus);
      return Promise.resolve();
    });
  });

  it("shows port and connected peer", async () => {
    render(<App />);
    await waitFor(() => expect(screen.getByText("server")).toBeInTheDocument());
    expect(screen.getByText("7270")).toBeInTheDocument();
    expect(screen.getByText("laptop")).toBeInTheDocument();
  });

  it("shows stop server button and invokes stop_server", async () => {
    render(<App />);
    await waitFor(() => screen.getByRole("button", { name: /stop server/i }));
    await userEvent.click(screen.getByRole("button", { name: /stop server/i }));
    expect(mockInvoke).toHaveBeenCalledWith("stop_server");
  });

  it("shows peer count label", async () => {
    render(<App />);
    await waitFor(() => expect(screen.getByText(/1 client connected/i)).toBeInTheDocument());
  });
});

describe("App client mode", () => {
  beforeEach(() => {
    mockInvoke.mockImplementation((cmd: string) => {
      if (cmd === "get_status") return Promise.resolve(clientStatus);
      return Promise.resolve();
    });
  });

  it("shows server name", async () => {
    render(<App />);
    await waitFor(() => expect(screen.getByText("desktop")).toBeInTheDocument());
    expect(screen.getByText("client")).toBeInTheDocument();
  });

  it("invokes stop_client on disconnect", async () => {
    render(<App />);
    await waitFor(() => screen.getByRole("button", { name: /disconnect/i }));
    await userEvent.click(screen.getByRole("button", { name: /disconnect/i }));
    expect(mockInvoke).toHaveBeenCalledWith("stop_client");
  });
});

describe("App permissions", () => {
  it("shows PermissionsGate wizard (not action buttons) when not granted", async () => {
    mockInvoke.mockImplementation((cmd: string) => {
      if (cmd === "get_status") return Promise.resolve(noPermStatus);
      return Promise.resolve();
    });
    render(<App />);
    await waitFor(() =>
      expect(screen.getByText("Accessibility Required")).toBeInTheDocument()
    );
    // Action buttons should not be rendered at all
    expect(screen.queryByRole("button", { name: /start as server/i })).toBeNull();
    expect(screen.queryByRole("button", { name: /start as client/i })).toBeNull();
  });

  it("shows restart banner and enables buttons when needs_restart", async () => {
    mockInvoke.mockImplementation((cmd: string) => {
      if (cmd === "get_status") return Promise.resolve(needsRestartStatus);
      return Promise.resolve();
    });
    render(<App />);
    await waitFor(() => expect(screen.getByText(/restart vel/i)).toBeInTheDocument());
    // Buttons should still be present (app is usable, just capture won't work)
    expect(screen.getByRole("button", { name: /start as server/i })).toBeInTheDocument();
  });
});
