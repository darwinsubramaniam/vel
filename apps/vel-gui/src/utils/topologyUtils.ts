export type EdgeDir = "left" | "right" | "top" | "bottom";

export interface ScreenDto {
  id: string;
  name: string;
  left: string | null;
  right: string | null;
  top: string | null;
  bottom: string | null;
}

export interface TopologyDto {
  screens: ScreenDto[];
  local_id: string;
}

export interface TopologyLink {
  from_id: string;
  edge: EdgeDir;
  to_id: string;
}

export type GridPos = { row: number; col: number };
export type GridState = Record<string, GridPos>;

const GRID_ROWS = 3;
const GRID_COLS = 3;
const START_ROW = 1;
const START_COL = 1;

const DELTA: Record<EdgeDir, [number, number]> = {
  left:   [0, -1],
  right:  [0,  1],
  top:    [-1, 0],
  bottom: [1,  0],
};

/** Reconstruct a grid layout from saved topology links. */
export function buildGridFromTopology(dto: TopologyDto): GridState {
  if (dto.screens.length === 0) return {};

  const positions: GridState = {};
  const start = dto.screens.find((s) => s.id === dto.local_id) ?? dto.screens[0];
  positions[start.id] = { row: START_ROW, col: START_COL };

  const queue = [start];

  while (queue.length > 0) {
    const screen = queue.shift()!;
    const pos = positions[screen.id];

    for (const dir of ["left", "right", "top", "bottom"] as EdgeDir[]) {
      const neighbourId = screen[dir];
      if (!neighbourId || positions[neighbourId]) continue;

      const [dr, dc] = DELTA[dir];
      const r = pos.row + dr;
      const c = pos.col + dc;

      if (r < 0 || r >= GRID_ROWS || c < 0 || c >= GRID_COLS) continue;

      // Collision check — don't overwrite an already-placed screen
      const occupied = Object.values(positions).some((p) => p.row === r && p.col === c);
      if (occupied) continue;

      positions[neighbourId] = { row: r, col: c };
      const neighbour = dto.screens.find((s) => s.id === neighbourId);
      if (neighbour) queue.push(neighbour);
    }
  }

  return positions;
}

/** Derive topology links from grid positions (both directions for each pair). */
export function deriveLinks(grid: GridState): TopologyLink[] {
  const posToId: Record<string, string> = {};
  for (const [id, pos] of Object.entries(grid)) {
    posToId[`${pos.row},${pos.col}`] = id;
  }

  const links: TopologyLink[] = [];
  for (const [id, pos] of Object.entries(grid)) {
    for (const dir of ["left", "right", "top", "bottom"] as EdgeDir[]) {
      const [dr, dc] = DELTA[dir];
      const neighbour = posToId[`${pos.row + dr},${pos.col + dc}`];
      if (neighbour) {
        links.push({ from_id: id, edge: dir, to_id: neighbour });
      }
    }
  }
  return links;
}
