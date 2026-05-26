import { invoke } from "@tauri-apps/api/core";
import { useState, useCallback } from "react";
import type { TopologyDto } from "../utils/topologyUtils";

export interface UseTopology {
  topology: TopologyDto | null;
  error: string | null;
  refresh: () => void;
}

export function useTopology(): UseTopology {
  const [topology, setTopology] = useState<TopologyDto | null>(null);
  const [error, setError] = useState<string | null>(null);

  const refresh = useCallback(async () => {
    try {
      const t = await invoke<TopologyDto>("get_topology");
      setTopology(t);
      setError(null);
    } catch (e) {
      setError(String(e));
    }
  }, []);

  return { topology, error, refresh };
}
