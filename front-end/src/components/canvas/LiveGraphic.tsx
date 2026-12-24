import React, { useCallback, useEffect, useRef, useState } from "react";
import { api, isTauriEnvironment } from "../../lib/ipc";
import type { LiveGraphicPage, LiveGraphicWaiting } from "../../lib/types";
import { useProjectStore } from "../../stores/projectStore";
import { useGraphicsUpdates } from "../graphics/graphicsEvents";
import { useFittedCanvas } from "./fittedCanvas";
import { followClock, type LiveClock } from "./liveClock";

/** How long before a graphic its page is opened, so it is there when the playhead is. */
const AHEAD_US = 4_000_000;
/** The page stays this long after its video is ready, until the preview has drawn it. */
const SWAP_MS = 200;
/** A page that has not drawn by now is given up: the preview's own placeholder stays. */
const GIVE_UP_MS = 8_000;

interface Open {
  waiting: LiveGraphicWaiting;
  page: LiveGraphicPage;
}

/// A graphic whose video is not drawn yet, playing as its own page over the preview (GFX-13).
/// The page runs in a sandboxed frame: no app commands, no network. `aspect` is the canvas shape.
export const LiveGraphic: React.FC<{ aspect: number }> = ({ aspect }) => {
  const box = useRef<HTMLDivElement | null>(null);
  const canvas = useFittedCanvas(box, aspect);
  const handle = useProjectStore((s) => s.openedProject?.projectHandle);
  const revision = useProjectStore((s) => s.openedProject?.revision);
  const [open, setOpen] = useState<Open | null>(null);
  const [ready, setReady] = useState(false);
  const waiting = useRef<LiveGraphicWaiting[]>([]);
  const current = useRef<Open | null>(null);
  const opening = useRef(false);
  const givenUp = useRef(new Set<string>());

  const put = useCallback((next: Open | null) => {
    current.current = next;
    setReady(false);
    setOpen(next);
  }, []);

  /** Opens the page the playhead is on or nearly at; closes one that is no longer needed. */
  const settle = useCallback(async () => {
    if (!handle || opening.current) return;
    const at = useProjectStore.getState().currentTimeUs;
    const next = waiting.current.find(
      (w) => !givenUp.current.has(w.version) && at >= w.startUs - AHEAD_US && at < w.endUs,
    );
    const now = current.current;
    if (now?.waiting.clipId === next?.clipId && now?.waiting.version === next?.version) {
      if (now && next) now.waiting = next;
      return;
    }
    opening.current = true;
    try {
      if (now) {
        // Its video first, drawn under the page; then the page goes.
        await api.graphicLiveShow(null);
        await new Promise((done) => setTimeout(done, SWAP_MS));
        put(null);
      }
      if (next) put({ waiting: next, page: await api.graphicLiveOpen(handle, next.clipId) });
      else if (now) await api.graphicLiveClose();
    } catch {
      if (next) givenUp.current.add(next.version);
    } finally {
      opening.current = false;
    }
  }, [handle, put]);

  const look = useCallback(async () => {
    if (!handle || !isTauriEnvironment()) return;
    waiting.current = await api.graphicLiveWaiting(handle).catch(() => []);
    await settle();
  }, [handle, settle]);

  useEffect(() => {
    void look();
  }, [look, revision]);
  useGraphicsUpdates(() => void look());

  // The playhead reaching a graphic, checked without drawing this component on every tick.
  useEffect(() => {
    const timer = window.setInterval(() => {
      if (waiting.current.length || current.current) void settle();
    }, 250);
    return () => window.clearInterval(timer);
  }, [settle]);

  useEffect(
    () => () => {
      current.current = null;
      void api.graphicLiveClose().catch(() => undefined);
    },
    [handle],
  );

  return (
    <div ref={box} className="pointer-events-none absolute inset-0 overflow-hidden rounded-[inherit]" aria-hidden>
      {open && canvas.w > 0 && (
        <LiveFrame
          key={open.page.token}
          open={open}
          canvas={canvas}
          shown={ready}
          onReady={() => setReady(true)}
          onFailed={() => {
            givenUp.current.add(open.waiting.version);
            void settle();
          }}
        />
      )}
    </div>
  );
};

const LiveFrame: React.FC<{
  open: Open;
  canvas: { x: number; y: number; w: number; h: number };
  shown: boolean;
  onReady: () => void;
  onFailed: () => void;
}> = ({ open, canvas, shown, onReady, onFailed }) => {
  const frame = useRef<HTMLIFrameElement | null>(null);
  const { page, waiting } = open;
  const loads = useRef(0);
  const calls = useRef({ onReady, onFailed });
  calls.current = { onReady, onFailed };

  useEffect(() => {
    let isReady = false;
    const heard = (event: MessageEvent) => {
      if (event.source !== frame.current?.contentWindow) return;
      if (event.data?.liveReady) {
        isReady = true;
        calls.current.onReady();
      } else if (typeof event.data?.liveFailed === "string") calls.current.onFailed();
    };
    window.addEventListener("message", heard);
    const timer = window.setTimeout(() => !isReady && calls.current.onFailed(), GIVE_UP_MS);
    return () => {
      window.removeEventListener("message", heard);
      window.clearTimeout(timer);
    };
  }, []);

  // The page follows the preview's clock on every screen refresh.
  useEffect(() => {
    if (!shown) return;
    let clock: LiveClock | undefined;
    let wanted = 0;
    let sent = Number.NaN;
    let inside: boolean | undefined;
    const tick = () => {
      wanted = requestAnimationFrame(tick);
      const { currentTimeUs, isPlaying, playbackSpeed } = useProjectStore.getState();
      clock = followClock(clock, { atUs: currentTimeUs, playing: isPlaying, speed: playbackSpeed }, performance.now());
      const local = clock.shownUs - waiting.startUs;
      const here = local >= 0 && clock.shownUs < waiting.endUs;
      if (here !== inside) {
        inside = here;
        if (frame.current) frame.current.style.opacity = here ? "1" : "0";
        void api.graphicLiveShow(here ? waiting.clipId : null).catch(() => undefined);
      }
      if (here && local !== sent) {
        sent = local;
        frame.current?.contentWindow?.postMessage({ seek: local / 1e6 }, "*");
      }
    };
    wanted = requestAnimationFrame(tick);
    return () => cancelAnimationFrame(wanted);
  }, [shown, waiting]);

  return (
    <iframe
      ref={frame}
      title="Graphic"
      src={page.url}
      sandbox="allow-scripts"
      referrerPolicy="no-referrer"
      tabIndex={-1}
      // A page that goes anywhere else is refused by the browser; what it leaves covers the preview.
      onLoad={() => ++loads.current > 1 && onFailed()}
      data-live-graphic
      className="absolute border-0 pointer-events-none"
      style={{
        left: canvas.x,
        top: canvas.y,
        width: page.width,
        height: page.height,
        transform: `scale(${canvas.w / page.width}, ${canvas.h / page.height})`,
        transformOrigin: "0 0",
        // Not `visibility`: a hidden frame may never draw.
        opacity: 0,
        // The page's own scheme: under the app's dark one a frame gets a solid background.
        colorScheme: "light",
      }}
    />
  );
};
