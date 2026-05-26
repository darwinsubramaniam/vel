import { invoke } from "@tauri-apps/api/core";
import { useState, useEffect, useCallback } from "react";

export interface PeerInfo {
  id: string;
  name: string;
}

export interface AppStatus {
  mode: "idle" | "server" | "client";
  port: number | null;
  server_name: string | null;
  peers: PeerInfo[];
  permissions_granted: boolean;
  needs_restart: boolean;
}

export interface UseVelStatus {
  status: AppStatus | null;
  error: string | null;
  refresh: () => void;
}

const DEFAULT_STATUS: AppStatus = {
  mode: "idle",
  port: null,
  server_name: null,
  peers: [],
  permissions_granted: true,
  needs_restart: false,
};

export function useVelStatus(intervalMs = 2000): UseVelStatus {
  const [status, setStatus] = useState<AppStatus | null>(null);
  const [error, setError] = useState<string | null>(null);

  const refresh = useCallback(async () => {
    try {
      const s = await invoke<AppStatus>("get_status");
      setStatus(s);
      setError(null);
    } catch (e) {
      setError(String(e));
      setStatus(DEFAULT_STATUS);
    }
  }, []);

  useEffect(() => {
    refresh();
    const id = setInterval(refresh, intervalMs);
    return () => clearInterval(id);
  }, [refresh, intervalMs]);

  return { status, error, refresh };
}
