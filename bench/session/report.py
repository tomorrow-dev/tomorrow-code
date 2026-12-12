"""Read the runs of bench/session/run.sh and print one Markdown row per run, then a JSON summary.

Costs at the claude-sonnet-5-5 rate: $2 / Mtok input, $10 output, $0.10 cache read, $2.50 cache write 5 min (1.25x), $4 cache write 1 h (2x).
"""
import collections, json, pathlib, sys

RATE = {"in": 2.0, "out": 10.0, "cr": 0.10, "cw": 2.50, "cw1h": 4.0}


def measure(run):
    events = [json.loads(line) for line in (run / "stream.jsonl").read_text().splitlines() if line.strip()]
    ttft = answer = None; total = events[-1]["t"] if events else None
    calls = 0; tok = collections.Counter(); systems = collections.Counter(); asks = 0; tools = 0
    waiting = None; dead = 0.0; result = {}
    for item in events:
        t, e = item["t"], item["e"]
        kind = e.get("type")
        if kind == "stream_event":
            ev = e.get("event", {})
            if ev.get("type") == "message_start":
                calls += 1
                u = ev.get("message", {}).get("usage", {})
                tok["in"] += u.get("input_tokens", 0) or 0
                tok["cr"] += u.get("cache_read_input_tokens", 0) or 0
                hour = (u.get("cache_creation") or {}).get("ephemeral_1h_input_tokens", 0) or 0
                tok["cw1h"] += hour
                tok["cw"] += (u.get("cache_creation_input_tokens", 0) or 0) - hour
            elif ev.get("type") == "message_delta":
                tok["out"] += (ev.get("usage") or {}).get("output_tokens", 0) or 0
            elif ev.get("type") == "content_block_delta":
                if ttft is None:
                    ttft = t
                answer = t
                if waiting is not None:
                    dead += t - waiting; waiting = None
        elif kind == "assistant":
            for block in e.get("message", {}).get("content", []):
                if block.get("type") == "tool_use":
                    tools += 1
                    if block.get("name") == "AskUserQuestion":
                        asks += 1
        elif kind == "user":
            content = e.get("message", {}).get("content", [])
            if isinstance(content, list) and any(b.get("type") == "tool_result" for b in content if isinstance(b, dict)):
                waiting = t
        elif kind == "system" and e.get("subtype") != "init":
            systems[e.get("subtype") or "?"] += 1
        elif kind == "result":
            result = e
    text = result.get("result") or ""
    if text.rstrip().endswith("?"):
        asks += 1
    cost = sum(tok[k] * RATE[k] for k in RATE) / 1e6
    status = dict(line.split("=") for line in (run / "status").read_text().split())
    return {
        "run": run.name, "ttft": ttft, "answer": answer, "total": total, "dead": round(dead, 1), "calls": calls, "tools": tools,
        **{k: tok[k] for k in RATE}, "cost": round(cost, 4), "cost_reported": result.get("total_cost_usd"),
        "asks": asks, "systems": dict(systems), "exit": status.get("exit"), "verify": status.get("verify"),
        "turns": result.get("num_turns"), "final": text[-400:],
    }


def main():
    out = pathlib.Path(sys.argv[1])
    rows = [measure(run) for run in sorted(out.iterdir()) if (run / "stream.jsonl").exists()]
    print("| run | TTFT s | réponse s | total s | mort s | appels | outils | in | out | cache lu | cache écrit | $ | $ annoncé | questions | events | vérif |")
    print("|" + "---|" * 16)
    for r in rows:
        print(f"| {r['run']} | {r['ttft']} | {r['answer']} | {r['total']} | {r['dead']} | {r['calls']} | {r['tools']} | {r['in']} | {r['out']} "
              f"| {r['cr']} | {r['cw']}+{r['cw1h']}h | {r['cost']} | {r['cost_reported']} | {r['asks']} | {r['systems'] or ''} | {r['verify'] or '-'} |")
    (out / "summary.json").write_text(json.dumps(rows, indent=1, ensure_ascii=False))


main()
