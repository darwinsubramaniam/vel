import { useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { Card, CardContent, CardHeader, CardTitle } from "./ui/card";
import { Button } from "./ui/button";

type Phase = "idle" | "waiting";

interface Props {
  /** Called after clicking "Check Again" so the parent can re-poll status. */
  onCheck: () => void;
}

export function PermissionsGate({ onCheck }: Props) {
  const [phase, setPhase] = useState<Phase>("idle");

  async function handleOpen() {
    await invoke("request_permissions");
    setPhase("waiting");
  }

  return (
    <Card>
      <CardHeader>
        <CardTitle className="text-base">Accessibility Required</CardTitle>
      </CardHeader>
      <CardContent className="space-y-4">
        {phase === "idle" && (
          <>
            <p className="text-sm text-muted-foreground">
              vel needs Accessibility permission to capture keyboard and mouse events on the server and inject them on the client.
            </p>
            <Button className="w-full" onClick={handleOpen}>
              Open System Settings
            </Button>
          </>
        )}

        {phase === "waiting" && (
          <>
            <p className="text-sm text-muted-foreground">
              System Settings is open. Go to{" "}
              <span className="font-medium text-foreground">
                Privacy &amp; Security → Accessibility
              </span>{" "}
              and enable vel, then click Check.
            </p>
            <div className="flex gap-2">
              <Button variant="outline" className="flex-1" onClick={() => setPhase("idle")}>
                Back
              </Button>
              <Button className="flex-1" onClick={onCheck}>
                Check
              </Button>
            </div>
          </>
        )}
      </CardContent>
    </Card>
  );
}

/** Shown as a non-blocking banner when permission was granted after launch. */
export function RestartBanner() {
  return (
    <Card className="border-yellow-500/50 bg-yellow-500/5">
      <CardContent className="pt-4 pb-4">
        <p className="text-sm text-yellow-700 dark:text-yellow-400">
          Accessibility permission granted — restart vel to enable input capture.
        </p>
      </CardContent>
    </Card>
  );
}
