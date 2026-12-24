import { api } from "./ipc";

/** The width every small picture of the finished edit is drawn at: one size keeps one renderer. */
const WIDTH = 224;

interface Ask {
  handle: string;
  atUs: number;
  done: (url: string) => void;
  failed?: () => void;
}

const waiting: Ask[] = [];
let busy = false;

function next() {
  if (busy) return;
  const ask = waiting.shift();
  if (!ask) return;
  busy = true;
  void api
    .projectFrameThumbnail(ask.handle, ask.atUs, WIDTH)
    .then(ask.done, () => ask.failed?.())
    .finally(() => {
      busy = false;
      next();
    });
}

/**
 * A small picture of the finished edit at `atUs`. Each one draws the whole frame, most of a second, so
 * they are asked for one at a time: a project with 60 graphics asked for 60 at once, and
 * switching projects waited behind them all. Returns how to stop wanting it: one still waiting
 * is then never asked for, one being drawn still answers.
 */
export function frameThumb(ask: Ask): () => void {
  waiting.push(ask);
  next();
  return () => {
    const at = waiting.indexOf(ask);
    if (at >= 0) waiting.splice(at, 1);
  };
}
