import { useEffect, useState, useCallback } from "react";
import { invoke } from "@tauri-apps/api/core";
import {
  DndContext,
  DragOverlay,
  useDroppable,
  useDraggable,
  type DragEndEvent,
  type DragOverEvent,
  type DragStartEvent,
} from "@dnd-kit/core";
import { CSS } from "@dnd-kit/utilities";
import { Card, CardContent, CardHeader, CardTitle } from "./ui/card";
import { Badge } from "./ui/badge";
import type { GridState, ScreenDto, TopologyDto, TopologyLink } from "../utils/topologyUtils";
import { buildGridFromTopology, deriveLinks } from "../utils/topologyUtils";

const GRID_ROWS = 3;
const GRID_COLS = 3;
const PALETTE_ID = "palette";

// ── Draggable screen card ─────────────────────────────────────────────────────

function ScreenCard({ screen, isLocal }: { screen: ScreenDto; isLocal: boolean }) {
  const { attributes, listeners, setNodeRef, transform, isDragging } = useDraggable({
    id: screen.id,
  });

  return (
    <div
      ref={setNodeRef}
      {...attributes}
      {...listeners}
      style={{ transform: CSS.Translate.toString(transform) }}
      className={[
        "w-full flex items-center gap-1.5 rounded-lg border bg-card px-3 py-2 text-sm font-medium shadow-sm cursor-grab select-none",
        "hover:border-primary/50 hover:shadow-md transition-all",
        isDragging ? "opacity-0" : "",
      ].join(" ")}
    >
      <span className="flex-1 truncate">{screen.name}</span>
      {isLocal && (
        <Badge variant="secondary" className="text-[10px] px-1.5 py-0">
          local
        </Badge>
      )}
    </div>
  );
}

// ── Droppable grid cell ───────────────────────────────────────────────────────

function GridCell({
  row,
  col,
  children,
}: {
  row: number;
  col: number;
  children?: React.ReactNode;
}) {
  const id = `${row},${col}`;
  const { setNodeRef, isOver } = useDroppable({ id });

  return (
    <div
      ref={setNodeRef}
      className={[
        "h-14 rounded-lg border-2 border-dashed flex items-center justify-center p-1.5 transition-colors",
        isOver ? "border-primary bg-primary/5" : "border-muted",
        children ? "border-solid border-border" : "",
      ].join(" ")}
    >
      {children}
    </div>
  );
}

// ── Droppable palette zone ────────────────────────────────────────────────────

function PaletteZone({ children }: { children: React.ReactNode }) {
  const { setNodeRef, isOver } = useDroppable({ id: PALETTE_ID });

  return (
    <div
      ref={setNodeRef}
      className={[
        "min-h-10 rounded-lg border-2 border-dashed p-2 flex flex-wrap gap-2 transition-colors",
        isOver ? "border-primary bg-primary/5" : "border-muted",
      ].join(" ")}
    >
      {children}
    </div>
  );
}

// ── TopologyEditor ────────────────────────────────────────────────────────────

interface Props {
  /** Called each time a drag ends so the parent can re-fetch status if needed. */
  onSaved?: () => void;
}

export function TopologyEditor({ onSaved }: Props) {
  const [topology, setTopology] = useState<TopologyDto | null>(null);
  const [grid, setGrid] = useState<GridState>({});
  const [activeId, setActiveId] = useState<string | null>(null);
  const [activeOver, setActiveOver] = useState<string | null>(null);
  const [saving, setSaving] = useState(false);

  const load = useCallback(async () => {
    try {
      const dto = await invoke<TopologyDto>("get_topology");
      setTopology(dto);
      setGrid(buildGridFromTopology(dto));
    } catch {
      // non-fatal — editor just stays empty
    }
  }, []);

  useEffect(() => {
    load();
  }, [load]);

  if (!topology) return null;

  const screens = topology.screens;
  const localId = topology.local_id;

  // Which screens are placed on the grid?
  const placedIds = new Set(Object.keys(grid));
  const unplaced = screens.filter((s) => !placedIds.has(s.id));

  function screenAt(row: number, col: number): ScreenDto | undefined {
    const id = Object.entries(grid).find(
      ([, pos]) => pos.row === row && pos.col === col
    )?.[0];
    return id ? screens.find((s) => s.id === id) : undefined;
  }

  function findScreenPos(id: string) {
    return grid[id] ?? null;
  }

  async function persistLinks(nextGrid: GridState) {
    const links: TopologyLink[] = deriveLinks(nextGrid);
    setSaving(true);
    try {
      await invoke("save_topology", { links });
      onSaved?.();
    } finally {
      setSaving(false);
    }
  }

  function handleDragStart(event: DragStartEvent) {
    setActiveId(event.active.id as string);
  }

  function handleDragOver(event: DragOverEvent) {
    setActiveOver(event.over ? (event.over.id as string) : null);
  }

  function handleDragEnd(event: DragEndEvent) {
    setActiveId(null);
    setActiveOver(null);
    const { active, over } = event;
    if (!over) return;

    const draggedId = active.id as string;
    const overId = over.id as string;

    let nextGrid: GridState;

    if (overId === PALETTE_ID) {
      // Drop onto palette → remove from grid
      nextGrid = { ...grid };
      delete nextGrid[draggedId];
    } else {
      // Drop onto a grid cell
      const [row, col] = overId.split(",").map(Number);

      // Find if someone already occupies the target cell
      const occupantEntry = Object.entries(grid).find(
        ([id, pos]) => pos.row === row && pos.col === col && id !== draggedId
      );

      if (occupantEntry) {
        // Swap: occupant gets dragged item's old position (or goes to palette)
        const [occupantId] = occupantEntry;
        const draggedPos = findScreenPos(draggedId);
        nextGrid = {
          ...grid,
          [draggedId]: { row, col },
          ...(draggedPos
            ? { [occupantId]: draggedPos }
            : (() => { const g = { ...grid }; delete g[occupantId]; return g; })()),
        };
      } else {
        nextGrid = { ...grid, [draggedId]: { row, col } };
      }
    }

    setGrid(nextGrid);
    persistLinks(nextGrid);
  }

  const activeScreen = activeId ? screens.find((s) => s.id === activeId) : null;
  const snapState: "snap" | "remove" | "floating" =
    activeOver && activeOver !== PALETTE_ID
      ? "snap"
      : activeOver === PALETTE_ID
      ? "remove"
      : "floating";

  return (
    <Card>
      <CardHeader className="pb-3">
        <div className="flex items-center justify-between">
          <CardTitle className="text-sm font-semibold">Screen Layout</CardTitle>
          {saving && (
            <span className="text-xs text-muted-foreground">Saving…</span>
          )}
        </div>
        <p className="text-xs text-muted-foreground">
          Drag screens into position to define neighbour relationships.
        </p>
      </CardHeader>
      <CardContent className="space-y-3">
        <DndContext onDragStart={handleDragStart} onDragOver={handleDragOver} onDragEnd={handleDragEnd}>
          {/* 3×3 grid */}
          <div
            className="grid gap-1.5"
            style={{
              gridTemplateRows: `repeat(${GRID_ROWS}, minmax(0, 1fr))`,
              gridTemplateColumns: `repeat(${GRID_COLS}, minmax(0, 1fr))`,
            }}
          >
            {Array.from({ length: GRID_ROWS }, (_, r) =>
              Array.from({ length: GRID_COLS }, (_, c) => {
                const screen = screenAt(r, c);
                return (
                  <GridCell key={`${r},${c}`} row={r} col={c}>
                    {screen && (
                      <ScreenCard
                        screen={screen}
                        isLocal={screen.id === localId}
                      />
                    )}
                  </GridCell>
                );
              })
            )}
          </div>

          {/* Unplaced screens palette */}
          {(unplaced.length > 0 || true) && (
            <div>
              <p className="text-xs text-muted-foreground mb-1">Unplaced</p>
              <PaletteZone>
                {unplaced.map((s) => (
                  <ScreenCard key={s.id} screen={s} isLocal={s.id === localId} />
                ))}
                {unplaced.length === 0 && (
                  <span className="text-xs text-muted-foreground px-1">
                    All screens placed
                  </span>
                )}
              </PaletteZone>
            </div>
          )}

          <DragOverlay>
            {activeScreen && (
              <div
                className={[
                  "flex items-center gap-1.5 rounded-lg border-2 bg-card px-3 py-2 text-sm font-medium shadow-lg cursor-grabbing opacity-90",
                  snapState === "snap"
                    ? "border-green-500"
                    : snapState === "remove"
                    ? "border-muted-foreground border-dashed"
                    : "border-pink-500",
                ].join(" ")}
              >
                <span>{activeScreen.name}</span>
                {activeScreen.id === localId && (
                  <Badge variant="secondary" className="text-[10px] px-1.5 py-0">
                    local
                  </Badge>
                )}
              </div>
            )}
          </DragOverlay>
        </DndContext>
      </CardContent>
    </Card>
  );
}
