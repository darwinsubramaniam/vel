import { invoke } from "@tauri-apps/api/core";
import { useVelStatus } from "./hooks/useVelStatus";
import { Badge } from "./components/ui/badge";
import { Button } from "./components/ui/button";
import { Card, CardContent, CardHeader, CardTitle } from "./components/ui/card";
import { TopologyEditor } from "./components/TopologyEditor";
import { PermissionsGate, RestartBanner } from "./components/PermissionsGate";

export default function App() {
  const { status, refresh } = useVelStatus();

  if (!status) {
    return (
      <div className="min-h-screen bg-background text-foreground flex items-center justify-center">
        <p className="text-muted-foreground text-sm">Loading…</p>
      </div>
    );
  }

  async function startServer() {
    await invoke("start_server");
    refresh();
  }

  async function stopServer() {
    await invoke("stop_server");
    refresh();
  }

  async function startClient() {
    await invoke("start_client");
    refresh();
  }

  async function stopClient() {
    await invoke("stop_client");
    refresh();
  }

  // When permission is not granted, show only the wizard.
  if (!status.permissions_granted) {
    return (
      <div className="min-h-screen bg-background text-foreground flex items-center justify-center p-6">
        <div className="w-full max-w-sm space-y-4">
          <h1 className="text-2xl font-bold tracking-tight">vel</h1>
          <PermissionsGate onCheck={refresh} />
        </div>
      </div>
    );
  }

  return (
    <div className="min-h-screen bg-background text-foreground flex items-center justify-center p-6">
      <div className="w-full max-w-sm space-y-4">
        <div className="flex items-center justify-between">
          <h1 className="text-2xl font-bold tracking-tight">vel</h1>
          <Badge variant={status.mode === "idle" ? "secondary" : "success"}>
            {status.mode}
          </Badge>
        </div>

        {status.needs_restart && <RestartBanner />}

        {status.mode === "idle" && (
          <Card>
            <CardContent className="pt-6 flex flex-col gap-3">
              <Button onClick={startServer}>
                Start as Server
              </Button>
              <Button variant="outline" onClick={startClient}>
                Start as Client
              </Button>
            </CardContent>
          </Card>
        )}

        {status.mode === "server" && (
          <>
            <Card>
              <CardHeader>
                <CardTitle className="text-base">Server</CardTitle>
              </CardHeader>
              <CardContent className="space-y-4">
                <p className="text-sm text-muted-foreground">
                  Listening on port <span className="font-mono font-semibold text-foreground">{status.port}</span>
                </p>
                <div>
                  <p className="text-xs text-muted-foreground mb-2">
                    {status.peers.length === 0 ? "No clients connected" : `${status.peers.length} client${status.peers.length > 1 ? "s" : ""} connected`}
                  </p>
                  {status.peers.map((peer) => (
                    <div key={peer.id} className="flex items-center gap-2 py-1">
                      <span className="h-2 w-2 rounded-full bg-green-500" />
                      <span className="text-sm">{peer.name}</span>
                    </div>
                  ))}
                </div>
                <Button variant="destructive" className="w-full" onClick={stopServer}>
                  Stop Server
                </Button>
              </CardContent>
            </Card>
            <TopologyEditor onSaved={refresh} />
          </>
        )}

        {status.mode === "client" && (
          <Card>
            <CardHeader>
              <CardTitle className="text-base">Client</CardTitle>
            </CardHeader>
            <CardContent className="space-y-4">
              <p className="text-sm text-muted-foreground">
                Connected to <span className="font-semibold text-foreground">{status.server_name}</span>
              </p>
              <Button variant="destructive" className="w-full" onClick={stopClient}>
                Disconnect
              </Button>
            </CardContent>
          </Card>
        )}
      </div>
    </div>
  );
}
