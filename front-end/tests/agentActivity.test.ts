import test from "node:test";
import assert from "node:assert/strict";
import { agentLine, elapsed, isStalled, STALL_MS } from "../src/lib/agentActivity";
import type { McpActivity, McpStatus, McpWorking } from "../src/lib/types";

const T0 = 1_800_000_000_000;
const MIN = 60_000;

const call = (over: Partial<McpWorking> = {}): McpWorking => ({
  id: 1,
  client: "claude-code",
  tool: "silence",
  label: "Cutting silences",
  startedAtMs: T0,
  newsAtMs: T0,
  mayBeQuiet: false,
  fraction: null,
  message: null,
  stopping: false,
  ...over,
});
const step = (over: Partial<McpActivity> = {}): McpActivity => ({
  id: 1,
  at: "10:00:00",
  endedAtMs: T0,
  client: "claude-code",
  tool: "silence",
  label: "Cutting silences",
  ok: true,
  stopped: false,
  millis: 900,
  ...over,
});
const status = (over: Partial<McpStatus>): McpStatus =>
  ({ enabled: true, connected: ["claude-code"], activity: [], working: [], ...over }) as McpStatus;

test("a running call shows its sentence and its clock", () => {
  const line = agentLine(status({ working: [call()] }), 0, T0 + 42_000);
  assert.deepEqual([line?.state, line?.text, line?.clock], ["working", "Cutting silences", "0:42"]);
  const two = agentLine(status({ working: [call(), call({ id: 2 })] }), 0, T0);
  assert.equal(two?.text, "Cutting silences, and 1 more");
});

test("a call is stuck after five minutes without news, on a fake clock", () => {
  assert.equal(isStalled(call(), T0 + STALL_MS - 1), false);
  assert.equal(isStalled(call(), T0 + STALL_MS), true);
  // News starts the wait again, however long the call has run.
  assert.equal(isStalled(call({ newsAtMs: T0 + 20 * MIN }), T0 + 24 * MIN), false);
  // Rendering and exporting may say nothing for long; a call being stopped is on its way out.
  assert.equal(isStalled(call({ mayBeQuiet: true }), T0 + 60 * MIN), false);
  assert.equal(isStalled(call({ stopping: true }), T0 + 60 * MIN), false);
  const line = agentLine(status({ working: [call({ id: 2, newsAtMs: T0 + 6 * MIN }), call()] }), 0, T0 + 6 * MIN);
  assert.deepEqual([line?.state, line?.text, line?.call?.id], ["stalled", "No news for 6 min. It may be stuck.", 1]);
});

test("between calls it thinks, then waits for the user, then says nothing", () => {
  const s = status({ activity: [step()] });
  assert.equal(agentLine(s, 0, T0 + 20_000)?.state, "between");
  assert.deepEqual([agentLine(s, 0, T0 + 2 * MIN)?.text, agentLine(s, 0, T0 + 2 * MIN)?.clock], ["Waiting for you", "2:00"]);
  assert.equal(agentLine(s, 0, T0 + 11 * MIN), null);
  assert.equal(agentLine(status({ activity: [step()], connected: [] }), 0, T0 + 20_000), null);
  // Proposals wait however long.
  assert.equal(agentLine(s, 2, T0 + 60 * MIN)?.text, "Waiting for you: 2 proposals");
});

test("a failed last step the agent does nothing about stopped it", () => {
  const failed = status({ activity: [step({ ok: false, error: "No API key" })] });
  assert.equal(agentLine(failed, 0, T0 + 5_000)?.state, "between");
  assert.equal(agentLine(failed, 0, T0 + 40_000)?.text, "The agent stopped: No API key");
  // The user's own Stop is no failure.
  const stopped = status({ activity: [step({ ok: false, stopped: true, error: "Stopped" })] });
  assert.notEqual(agentLine(stopped, 0, T0 + 40_000)?.state, "stopped");
});

test("nothing is said while agents are off", () => {
  assert.equal(agentLine(null, 0, T0), null);
  assert.equal(agentLine(status({ enabled: false, working: [call()] }), 0, T0), null);
});

test("elapsed reads minutes and hours", () => {
  assert.deepEqual([elapsed(0), elapsed(42_900), elapsed(725_000), elapsed(3_723_000)], ["0:00", "0:42", "12:05", "1:02:03"]);
});
