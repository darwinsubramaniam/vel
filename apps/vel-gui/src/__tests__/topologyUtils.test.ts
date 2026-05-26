import { describe, it, expect } from "vitest";
import {
  buildGridFromTopology,
  deriveLinks,
  type TopologyDto,
} from "../utils/topologyUtils";

const A = "00000000-0000-0000-0000-000000000001";
const B = "00000000-0000-0000-0000-000000000002";
const C = "00000000-0000-0000-0000-000000000003";

function makeDto(localId: string, screens: TopologyDto["screens"]): TopologyDto {
  return { local_id: localId, screens };
}

describe("buildGridFromTopology", () => {
  it("places local screen at center (1,1) when no links", () => {
    const dto = makeDto(A, [
      { id: A, name: "A", left: null, right: null, top: null, bottom: null },
    ]);
    const grid = buildGridFromTopology(dto);
    expect(grid[A]).toEqual({ row: 1, col: 1 });
  });

  it("places right neighbour one column to the right", () => {
    const dto = makeDto(A, [
      { id: A, name: "A", left: null, right: B, top: null, bottom: null },
      { id: B, name: "B", left: A, right: null, top: null, bottom: null },
    ]);
    const grid = buildGridFromTopology(dto);
    expect(grid[A]).toEqual({ row: 1, col: 1 });
    expect(grid[B]).toEqual({ row: 1, col: 2 });
  });

  it("places left neighbour one column to the left", () => {
    const dto = makeDto(A, [
      { id: A, name: "A", left: B, right: null, top: null, bottom: null },
      { id: B, name: "B", left: null, right: A, top: null, bottom: null },
    ]);
    const grid = buildGridFromTopology(dto);
    expect(grid[A]).toEqual({ row: 1, col: 1 });
    expect(grid[B]).toEqual({ row: 1, col: 0 });
  });

  it("places top neighbour one row up", () => {
    const dto = makeDto(A, [
      { id: A, name: "A", left: null, right: null, top: B, bottom: null },
      { id: B, name: "B", left: null, right: null, top: null, bottom: A },
    ]);
    const grid = buildGridFromTopology(dto);
    expect(grid[B]).toEqual({ row: 0, col: 1 });
  });

  it("leaves out-of-bounds or colliding screens unplaced", () => {
    // A at center, B to right, C to right of B — C would be at col 3 (out of 3-col grid)
    const dto = makeDto(A, [
      { id: A, name: "A", left: null, right: B, top: null, bottom: null },
      { id: B, name: "B", left: A, right: C, top: null, bottom: null },
      { id: C, name: "C", left: B, right: null, top: null, bottom: null },
    ]);
    const grid = buildGridFromTopology(dto);
    expect(grid[A]).toBeDefined();
    expect(grid[B]).toBeDefined();
    expect(grid[C]).toBeUndefined(); // col 3 is out of bounds (0-2)
  });

  it("returns empty grid for empty screens list", () => {
    const dto = makeDto(A, []);
    expect(buildGridFromTopology(dto)).toEqual({});
  });

  it("uses first screen when local_id is not in screens list", () => {
    const dto = makeDto("unknown", [
      { id: A, name: "A", left: null, right: null, top: null, bottom: null },
    ]);
    const grid = buildGridFromTopology(dto);
    expect(grid[A]).toEqual({ row: 1, col: 1 });
  });
});

describe("deriveLinks", () => {
  it("produces right/left links for side-by-side screens", () => {
    const grid = { [A]: { row: 1, col: 1 }, [B]: { row: 1, col: 2 } };
    const links = deriveLinks(grid);

    expect(links).toContainEqual({ from_id: A, edge: "right", to_id: B });
    expect(links).toContainEqual({ from_id: B, edge: "left", to_id: A });
  });

  it("produces top/bottom links for vertically stacked screens", () => {
    const grid = { [A]: { row: 1, col: 1 }, [B]: { row: 2, col: 1 } };
    const links = deriveLinks(grid);

    expect(links).toContainEqual({ from_id: A, edge: "bottom", to_id: B });
    expect(links).toContainEqual({ from_id: B, edge: "top", to_id: A });
  });

  it("returns no links for a single screen", () => {
    const grid = { [A]: { row: 1, col: 1 } };
    expect(deriveLinks(grid)).toHaveLength(0);
  });

  it("returns empty for empty grid", () => {
    expect(deriveLinks({})).toHaveLength(0);
  });

  it("produces all 4 directions for screens in an L shape", () => {
    // A at (1,1), B at (1,2), C at (2,1)
    const grid = {
      [A]: { row: 1, col: 1 },
      [B]: { row: 1, col: 2 },
      [C]: { row: 2, col: 1 },
    };
    const links = deriveLinks(grid);

    expect(links).toContainEqual({ from_id: A, edge: "right", to_id: B });
    expect(links).toContainEqual({ from_id: B, edge: "left", to_id: A });
    expect(links).toContainEqual({ from_id: A, edge: "bottom", to_id: C });
    expect(links).toContainEqual({ from_id: C, edge: "top", to_id: A });
    // B and C are not adjacent
    const bRight = links.find((l) => l.from_id === B && l.edge === "bottom");
    expect(bRight).toBeUndefined();
  });
});
