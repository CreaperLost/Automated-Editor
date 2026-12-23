import React, { useCallback, useEffect, useRef, useState } from "react";
import { Sparkles } from "lucide-react";
import { api } from "../../lib/ipc";
import { afterRewrite, graphicOnScreen, type RewrittenGraphic } from "../../lib/graphicUpdate";
import { listenTo } from "../../lib/windowSync";
import { useProjectStore } from "../../stores/projectStore";
import { useGraphicsUpdates } from "../graphics/graphicsEvents";

const SHOWN_MS = 2_000;
const CHECK_MS = 1_000;

/** Says "Updated: <name>" over the preview for 2 s once a graphic an agent rewrote is drawn
 *  again, when it is on screen at the playhead (AGT-6). The playhead stays where it is. */
export const GraphicUpdated: React.FC = () => {
  const waiting = useRef(new Map<string, RewrittenGraphic>());
  const [checking, setChecking] = useState(false);
  const [shown, setShown] = useState<{ name: string } | null>(null);

  useEffect(
    () =>
      listenTo<{ graphic: string; name: string }>("aeroedits-agent-graphic", ({ graphic, name }) => {
        waiting.current.set(graphic, { graphic, name, sinceMs: Date.now(), rendering: false });
        setChecking(true);
      }),
    [],
  );

  const check = useCallback(async () => {
    const project = useProjectStore.getState().openedProject;
    if (!project) return;
    for (const update of [...waiting.current.values()]) {
      const state = await api
        .projectGraphicGet(project.projectHandle, update.graphic)
        .then((view) => view.render.state)
        .catch(() => null);
      // Rewritten again while this was asked: the newer one waits for its own render.
      if (waiting.current.get(update.graphic) !== update) continue;
      if (state === "queued" || state === "rendering") update.rendering = true;
      const next = state === null ? "forget" : afterRewrite(update, state, Date.now());
      if (next === "wait") continue;
      waiting.current.delete(update.graphic);
      const { openedProject, currentTimeUs } = useProjectStore.getState();
      if (next === "show" && openedProject && graphicOnScreen(openedProject.sequence, update.graphic, currentTimeUs)) {
        setShown({ name: update.name });
      }
    }
    if (waiting.current.size === 0) setChecking(false);
  }, []);

  useGraphicsUpdates(() => {
    if (waiting.current.size > 0) void check();
  });
  useEffect(() => {
    if (!checking) return;
    const timer = window.setInterval(() => void check(), CHECK_MS);
    return () => window.clearInterval(timer);
  }, [checking, check]);

  useEffect(() => {
    if (!shown) return;
    const timer = window.setTimeout(() => setShown(null), SHOWN_MS);
    return () => window.clearTimeout(timer);
  }, [shown]);

  if (!shown) return null;
  return (
    <div className="pointer-events-none absolute inset-x-0 top-3 z-10 flex justify-center px-3" role="status">
      <span className="inline-flex max-w-full items-center gap-1.5 rounded-full border border-accent/50 bg-studio-900 px-3 py-1 text-label text-studio-100 shadow-lg">
        <Sparkles className="h-3.5 w-3.5 shrink-0 text-accent-fg" aria-hidden />
        <span className="truncate">Updated: {shown.name}</span>
      </span>
    </div>
  );
};
