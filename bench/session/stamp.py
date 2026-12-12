"""Prefix each stream-json line read on stdin with its arrival time: {"t": seconds since start, "e": event}."""
import json, sys, time
start = time.monotonic()
for line in sys.stdin:
    t = time.monotonic() - start
    try:
        event = json.loads(line)
    except ValueError:
        event = {"raw": line.rstrip("\n")}
    sys.stdout.write(json.dumps({"t": round(t, 3), "e": event}) + "\n")
    sys.stdout.flush()
