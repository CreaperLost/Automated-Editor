#!/usr/bin/env bash
# run.sh <log-name> <prompt-file> [session-id]
# One headless EVAL-1 agent turn against the dev app's MCP server only (see docs/architecture.md).
# EVAL_DIR is the run's folder in scratch, holding mcp.json; the stream goes to
# $EVAL_DIR/logs/<log-name>.jsonl, then the turn's summary and what the agent read are printed.
# With a session id the turn goes on from a copy of that session, so two follow-ups of one edit
# don't see each other; the copy's own id is printed for the next turn. A tool that isn't allowed
# here is refused, never asked about. EVAL_MODEL picks the model; EVAL_MAX_USD stops the turn there.
E="${EVAL_DIR:?set EVAL_DIR to the run folder (with mcp.json)}"
HERE="$(cd "$(dirname "$0")" && pwd)"
mkdir -p "$E/agent-cwd" "$E/logs"
cd "$E/agent-cwd" || exit 1
resume=()
[ -n "$3" ] && resume=(--resume "$3" --fork-session)
cap=()
[ -n "$EVAL_MAX_USD" ] && cap=(--max-budget-usd "$EVAL_MAX_USD")
env $(env | grep -oE "^(CLAUDE[A-Z_]*|ANTHROPIC[A-Z_]*|AI_AGENT|BAGGAGE)=" | sed "s/=\$//; s/^/-u /" | tr "
" " ") claude -p "$(cat "$2")" "${resume[@]}" "${cap[@]}" \
  --model "${EVAL_MODEL:-claude-opus-5-6}" --permission-mode dontAsk \
  --mcp-config "$E/mcp.json" --strict-mcp-config \
  --tools "" --allowedTools mcp__aeroedits \
  --setting-sources project --disable-slash-commands \
  --output-format stream-json --verbose \
  < /dev/null > "$E/logs/$1.jsonl" 2> "$E/logs/$1.err"
python -X utf8 - "$E/logs/$1.jsonl" <<'PY'
import json, sys
calls, result, limits = [], None, []
for line in open(sys.argv[1], encoding="utf-8"):
    try: m = json.loads(line)
    except Exception: continue
    if m.get("type") == "assistant":
        for c in m["message"].get("content", []):
            if c.get("type") == "tool_use": calls.append(c["name"].replace("mcp__aeroedits__", ""))
    if m.get("type") == "result": result = m
    if m.get("type") == "rate_limit_event":
        limits.append((m.get("rate_limit_info") or {}).get("unifiedWindows") or {})
print("calls:", len(calls), " ".join(calls))
if result:
    u = result.get("usage", {})
    print("session:", result.get("session_id"), "turns:", result.get("num_turns"),
          "ms:", result.get("duration_ms"), "cost $:", result.get("total_cost_usd"))
    print("tokens in/cache-read/cache-write/out:", u.get("input_tokens"), u.get("cache_read_input_tokens"),
          u.get("cache_creation_input_tokens"), u.get("output_tokens"))
    # How full the plan's windows are, everything else running on the plan included.
    for window in dict.fromkeys(w for seen in limits for w in seen):
        used = [s[window]["utilization"] for s in limits if "utilization" in s.get(window, {})]
        if used:
            print(f"plan, {window.replace('_', ' ')}: {used[-1]:.0%} used",
                  f"({used[-1] - used[0]:+.0%} during the turn)" if len(used) > 1 else "")
    if not limits:
        print("plan: the stream named no limit (an API key pays by the dollar figure)")
    print("--- reply ---"); print(result.get("result", "")[:4000])
PY
# What the agent has read so far in this edit (all its turns' logs, in order).
python -X utf8 "$HERE/tokens.py" $(ls -tr "$E"/logs/*.jsonl)
