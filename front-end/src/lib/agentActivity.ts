import type { McpStatus, McpWorking } from "./types";

/** A call with no news for this long may be stuck. */
export const STALL_MS = 5 * 60_000;
/** An agent reads and thinks this long between two calls before it counts as waiting. */
const BETWEEN_MS = 60_000;
/** A failed call the agent does nothing about for this long ended its run. */
const STOPPED_MS = 30_000;
/** An agent that did nothing for this long has nothing to say any more. */
const QUIET_MS = 10 * 60_000;

/** What an agent is doing, in one sentence. */
export interface AgentLine {
  state: "working" | "stalled" | "between" | "waiting" | "stopped";
  text: string;
  /** How long it has been so (`0:42`). */
  clock: string | null;
  /** The call it is about. */
  call?: McpWorking;
}

/** `0:42`, `12:05`, `1:02:03`. */
export function elapsed(ms: number): string {
  const s = Math.max(0, Math.floor(ms / 1000));
  const two = (n: number) => String(n).padStart(2, "0");
  const minutes = Math.floor(s / 60);
  return minutes < 60 ? `${minutes}:${two(s % 60)}` : `${Math.floor(minutes / 60)}:${two(minutes % 60)}:${two(s % 60)}`;
}

/** Whether a running call has said nothing for too long (rendering and exporting may). */
export function isStalled(call: McpWorking, now: number): boolean {
  return !call.mayBeQuiet && !call.stopping && now - call.newsAtMs >= STALL_MS;
}

/** The line a stalled call shows. */
export function stallText(call: McpWorking, now: number): string {
  return `No news for ${Math.floor((now - call.newsAtMs) / 60_000)} min. It may be stuck.`;
}

/** What to say about the agents at `now`, with `waiting` proposals for the user; null when no
 *  agent has done anything for a while. */
export function agentLine(status: McpStatus | null, waiting: number, now: number): AgentLine | null {
  if (!status?.enabled) return null;
  const stalled = status.working.find((call) => isStalled(call, now));
  if (stalled) return { state: "stalled", text: stallText(stalled, now), clock: null, call: stalled };
  const call = status.working[0];
  if (call) {
    const more = status.working.length - 1;
    const text = call.stopping ? `Stopping: ${call.label}` : call.label;
    return { state: "working", text: more ? `${text}, and ${more} more` : text, clock: elapsed(now - call.startedAtMs), call };
  }
  const last = status.activity[0];
  const quiet = last ? now - last.endedAtMs : Infinity;
  if (last && !last.ok && !last.stopped && quiet >= STOPPED_MS && quiet < QUIET_MS) {
    return { state: "stopped", text: `The agent stopped: ${last.error ?? "its last step failed"}`, clock: null };
  }
  if (waiting > 0) {
    return { state: "waiting", text: `Waiting for you: ${waiting} proposal${waiting === 1 ? "" : "s"}`, clock: null };
  }
  if (!last || status.connected.length === 0 || quiet >= QUIET_MS) return null;
  if (quiet < BETWEEN_MS) return { state: "between", text: "Thinking about the next step", clock: elapsed(quiet) };
  return { state: "waiting", text: "Waiting for you", clock: elapsed(quiet) };
}
