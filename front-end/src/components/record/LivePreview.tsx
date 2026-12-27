import React, { useEffect, useRef, useState } from "react";
import { Eye, EyeOff, Mic, Volume2, type LucideIcon } from "lucide-react";
import { api } from "../../lib/ipc";
import { levelText, meterFill, watchOf, type RecorderLook } from "../../lib/recording";
import type { RecorderDevices } from "../../lib/types";
import { useRecorder } from "../../stores/recorderStore";
import { Button, cn } from "../ui";

/** About ten pictures a second: enough to check the framing, light on the computer. */
const LOOK_MS = 100;
/** Choices settle before the recorder opens the devices again. */
const SETTLE_MS = 300;
const SHOWN_KEY = "aeroedits.record.preview";

const shownAtFirst = () => {
  try {
    return window.localStorage.getItem(SHOWN_KEY) !== "off";
  } catch {
    return true;
  }
};

/** One sound level, in a bar that is green, then amber near the top, then red. */
const Meter: React.FC<{ icon: LucideIcon; label: string; db: number | undefined; off: boolean }> = ({ icon: Icon, label, db, off }) => {
  const fill = off ? 0 : meterFill(db);
  return (
    <div className="flex items-center gap-2.5" title={off ? `${label}: not recorded` : `${label}: ${levelText(db)}`}>
      <Icon className={cn("h-4 w-4 shrink-0", off ? "text-studio-600" : "text-studio-300")} aria-hidden />
      <span className="w-32 shrink-0 whitespace-nowrap text-label text-studio-300">{label}</span>
      <div
        role="meter"
        aria-label={`${label} level`}
        aria-valuemin={0}
        aria-valuemax={100}
        aria-valuenow={Math.round(fill * 100)}
        aria-valuetext={off ? "Not recorded" : levelText(db)}
        className="relative h-2 min-w-0 flex-1 overflow-hidden rounded-full bg-studio-800"
      >
        <div
          className={cn("absolute inset-y-0 left-0 rounded-full transition-[width] duration-75", fill > 0.95 ? "bg-danger" : fill > 0.8 ? "bg-suggest" : "bg-success")}
          style={{ width: `${fill * 100}%` }}
        />
      </div>
      <span className="w-36 shrink-0 text-right text-meta text-studio-400 max-sm:hidden">{off ? "Off" : levelText(db)}</span>
    </div>
  );
};

/**
 * What the recorder sees and hears, before recording (REC-1): the screen with the camera in its
 * corner, and a meter for the microphone and the computer's sound. The recorder takes the
 * pictures in its own process and sends a small one when it changed.
 */
export const LivePreview: React.FC<{ devices: RecorderDevices }> = ({ devices }) => {
  const choices = useRecorder((s) => s.choices);
  const [shown, setShown] = useState(shownAtFirst);
  const [look, setLook] = useState<RecorderLook>();
  const [problem, setProblem] = useState<string>();
  const watch = watchOf(choices, devices);
  const wanted = JSON.stringify(shown ? watch : { on: false });
  const picture = useRef<string | undefined>(undefined);

  // The recorder opens what is chosen; changes settle first, and leaving turns it all off.
  useEffect(() => {
    const timer = window.setTimeout(() => {
      api
        .recorderAsk({ cmd: "preview", ...JSON.parse(wanted) })
        .then(() => setProblem(undefined))
        .catch((err) => setProblem(String(err)));
    }, SETTLE_MS);
    return () => window.clearTimeout(timer);
  }, [wanted]);
  useEffect(() => () => void api.recorderAsk({ cmd: "preview", on: false }).catch(() => undefined), []);

  useEffect(() => {
    if (!shown) {
      setLook(undefined);
      picture.current = undefined;
      return;
    }
    let live = true;
    let since: number | undefined;
    let timer: number | undefined;
    const ask = async () => {
      try {
        const answer = await api.recorderAsk<RecorderLook>({ cmd: "look", ...(since === undefined ? {} : { since }) });
        if (!live) return;
        since = answer.sequence;
        if (answer.picture) picture.current = answer.picture;
        setLook(answer);
      } catch {
        // The next look tries again; the page shows the recorder's own problems.
      }
      if (live) timer = window.setTimeout(ask, LOOK_MS);
    };
    void ask();
    return () => {
      live = false;
      window.clearTimeout(timer);
    };
  }, [shown]);

  const toggle = () => {
    const next = !shown;
    try {
      window.localStorage.setItem(SHOWN_KEY, next ? "on" : "off");
    } catch {
      // Not remembering it is harmless.
    }
    setShown(next);
  };
  const seen = shown ? (look?.picture ?? picture.current) : undefined;
  const nothingToSee = !watch.captureScreen && !watch.cameraId;

  return (
    <div className="space-y-3">
      <div className="relative aspect-video w-full overflow-hidden rounded-control border border-studio-700 bg-studio-950">
        {seen ? (
          <img src={seen} alt="What the recorder sees now" className="h-full w-full object-contain" />
        ) : (
          <div className="flex h-full w-full flex-col items-center justify-center gap-2 px-6 text-center">
            <p className="text-body text-studio-400">
              {!shown ? "The preview is off. The camera's light stays off too." : nothingToSee ? "Nothing to see: the screen and the camera are off." : problem ?? "Starting the preview…"}
            </p>
          </div>
        )}
        <Button size="sm" icon={shown ? EyeOff : Eye} onClick={toggle} className="absolute right-2 top-2 bg-studio-900/80 backdrop-blur" title={shown ? "Turn the preview and the meters off" : "See and hear what will be recorded"}>
          {shown ? "Hide" : "Show preview"}
        </Button>
      </div>
      {shown && (
        <div className="space-y-2">
          <Meter icon={Mic} label="Microphone" db={look?.micPeakDb} off={!watch.micId} />
          <Meter icon={Volume2} label="Computer sound" db={look?.systemAudioPeakDb} off={!watch.captureSystemAudio} />
        </div>
      )}
    </div>
  );
};
