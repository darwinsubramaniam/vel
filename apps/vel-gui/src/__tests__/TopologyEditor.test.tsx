import { describe, it, expect, vi, beforeEach } from "vitest";
import { render, screen, waitFor } from "@testing-library/react";
import { TopologyEditor } from "../components/TopologyEditor";
import type { TopologyDto } from "../utils/topologyUtils";

const mockInvoke = vi.fn();

vi.mock("@tauri-apps/api/core", () => ({
  invoke: (...args: unknown[]) => mockInvoke(...args),
}));

// @dnd-kit needs pointer events; jsdom doesn't have them.
// Mock the DnD primitives so tests focus on rendering and data flow.
vi.mock("@dnd-kit/core", () => ({
  DndContext: ({ children }: { children: React.ReactNode }) => <>{children}</>,
  DragOverlay: () => null,
  useDroppable: () => ({ setNodeRef: vi.fn(), isOver: false }),
  useDraggable: () => ({
    attributes: {},
    listeners: {},
    setNodeRef: vi.fn(),
    transform: null,
    isDragging: false,
  }),
}));

vi.mock("@dnd-kit/utilities", () => ({
  CSS: { Translate: { toString: () => "" } },
}));

const LOCAL_ID = "00000000-0000-0000-0000-000000000001";
const PEER_ID = "00000000-0000-0000-0000-000000000002";

const twoScreenDto: TopologyDto = {
  local_id: LOCAL_ID,
  screens: [
    { id: LOCAL_ID, name: "desktop", left: null, right: PEER_ID, top: null, bottom: null },
    { id: PEER_ID, name: "laptop", left: LOCAL_ID, right: null, top: null, bottom: null },
  ],
};

const singleScreenDto: TopologyDto = {
  local_id: LOCAL_ID,
  screens: [
    { id: LOCAL_ID, name: "desktop", left: null, right: null, top: null, bottom: null },
  ],
};

beforeEach(() => {
  vi.clearAllMocks();
});

describe("TopologyEditor", () => {
  it("renders nothing until topology loads", () => {
    mockInvoke.mockReturnValue(new Promise(() => {}));
    const { container } = render(<TopologyEditor />);
    expect(container.firstChild).toBeNull();
  });

  it("renders screen names after load", async () => {
    mockInvoke.mockImplementation((cmd: string) => {
      if (cmd === "get_topology") return Promise.resolve(twoScreenDto);
      return Promise.resolve();
    });
    render(<TopologyEditor />);
    await waitFor(() => expect(screen.getByText("desktop")).toBeInTheDocument());
    expect(screen.getByText("laptop")).toBeInTheDocument();
  });

  it("marks local screen with 'local' badge", async () => {
    mockInvoke.mockImplementation((cmd: string) => {
      if (cmd === "get_topology") return Promise.resolve(twoScreenDto);
      return Promise.resolve();
    });
    render(<TopologyEditor />);
    await waitFor(() => screen.getByText("desktop"));
    expect(screen.getByText("local")).toBeInTheDocument();
  });

  it("shows 'All screens placed' when topology has links placing all screens", async () => {
    mockInvoke.mockImplementation((cmd: string) => {
      if (cmd === "get_topology") return Promise.resolve(twoScreenDto);
      return Promise.resolve();
    });
    render(<TopologyEditor />);
    await waitFor(() => expect(screen.getByText("All screens placed")).toBeInTheDocument());
  });

  it("shows unplaced screen in palette when it has no links", async () => {
    const dto: TopologyDto = {
      local_id: LOCAL_ID,
      screens: [
        { id: LOCAL_ID, name: "desktop", left: null, right: null, top: null, bottom: null },
        { id: PEER_ID, name: "laptop", left: null, right: null, top: null, bottom: null },
      ],
    };
    mockInvoke.mockImplementation((cmd: string) => {
      if (cmd === "get_topology") return Promise.resolve(dto);
      return Promise.resolve();
    });
    render(<TopologyEditor />);
    await waitFor(() => screen.getByText("desktop"));
    // "laptop" has no links so it stays unplaced in the palette
    // Both screens appear; the one in palette is "laptop"
    expect(screen.getAllByText("laptop")).toHaveLength(1);
  });

  it("shows single screen with no peers placed and palette empty", async () => {
    mockInvoke.mockImplementation((cmd: string) => {
      if (cmd === "get_topology") return Promise.resolve(singleScreenDto);
      return Promise.resolve();
    });
    render(<TopologyEditor />);
    await waitFor(() => screen.getByText("desktop"));
    expect(screen.getByText("All screens placed")).toBeInTheDocument();
  });

  it("renders Screen Layout heading", async () => {
    mockInvoke.mockImplementation((cmd: string) => {
      if (cmd === "get_topology") return Promise.resolve(singleScreenDto);
      return Promise.resolve();
    });
    render(<TopologyEditor />);
    await waitFor(() =>
      expect(screen.getByText("Screen Layout")).toBeInTheDocument()
    );
  });
});
