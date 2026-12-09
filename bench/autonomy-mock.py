#!/usr/bin/env python3
"""A scripted Chat Completions server for `bench/autonomy-dogfood.sh`: no network, no real model.

    autonomy-mock.py <scenario.json> <port-file> <log.jsonl>

The scenario is {"items": [{"match": "<text in the prompt>", "plan": {...GoalPlan...},
"command": "<shell>"}]}. The server answers like the roles of the autopilot do:

  - a request that offers `StructuredOutput` with a `prs` property is the planner: it answers with the
    `plan` of the item whose `match` is in the request;
  - one with an `ok` property is the cold review: `ok: true`;
  - one whose last user message opens a phase of the item script (checks, review, show, learn)
    just says it is done, the executor already did the work;
  - any other request is the executor of an item: the `command` of the item runs through the Bash
    tool, then the model says it is done.

Each request is logged as one JSON line: {"kind", "match", "model"}.
"""
import json
import re
import sys
import threading
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer

scenario = json.load(open(sys.argv[1]))
log_path = sys.argv[3]
lock = threading.Lock()

PHASES = (
    "Run the project's checks",
    "Use the `run` skill",
    "Did this item teach",
    "A cold review found",
)


def text_of(content):
    if isinstance(content, list):
        return "".join(part.get("text", "") for part in content)
    return content or ""


def last_prompt(messages):
    """The last user message that is a prompt: the context the harness attaches comes as reminders."""
    texts = (text_of(m["content"]) for m in reversed(messages) if m["role"] == "user")
    prompts = (re.sub(r"<system-reminder>.*?</system-reminder>", "", t, flags=re.S).strip() for t in texts)
    return next((t for t in prompts if t), "")


def classify(body):
    """The kind of request, the item it concerns and what the model must say."""
    messages = body.get("messages", [])
    tools = {t["function"]["name"]: t["function"] for t in body.get("tools", [])}
    everything = "\n".join(text_of(m.get("content")) for m in messages)
    item = next((i for i in scenario["items"] if i["match"] in everything), None)
    last_user = last_prompt(messages)
    if messages and messages[-1]["role"] == "tool":
        return "tool-result", item
    if "StructuredOutput" in tools:
        props = tools["StructuredOutput"].get("parameters", {}).get("properties", {})
        if "prs" in props:
            return "plan", item
        if "ok" in props:
            return "review", item
        return "structured", item
    if any(last_user.lstrip().startswith(phase) for phase in PHASES):
        return "phase", item
    return "executor", item


def chunk(delta, finish=None):
    return {
        "id": "mock",
        "object": "chat.completion.chunk",
        "model": "mock",
        "choices": [{"index": 0, "delta": delta, "finish_reason": finish}],
    }


def tool_call(name, arguments):
    return [
        chunk({"role": "assistant", "tool_calls": [{
            "index": 0, "id": "call_1", "type": "function",
            "function": {"name": name, "arguments": json.dumps(arguments)},
        }]}),
        chunk({}, "tool_calls"),
    ]


def say(text):
    return [chunk({"role": "assistant", "content": text}), chunk({}, "stop")]


class Handler(BaseHTTPRequestHandler):
    def log_message(self, *args):
        pass

    def do_POST(self):
        body = json.loads(self.rfile.read(int(self.headers["content-length"])))
        kind, item = classify(body)
        with lock, open(log_path, "a") as log:
            log.write(json.dumps({
                "kind": kind,
                "match": item["match"] if item else None,
                "model": body.get("model"),
                "first": last_prompt(body.get("messages", []))[:60],
            }) + "\n")
        if kind == "plan" and item:
            chunks = tool_call("StructuredOutput", item["plan"])
        elif kind == "review":
            chunks = tool_call("StructuredOutput", {"ok": True, "problems": []})
        elif kind == "structured":
            chunks = say("{}")
        elif kind == "executor" and item:
            chunks = tool_call("Bash", {"command": item["command"], "description": "do the item"})
        else:
            chunks = say("Done.")
        chunks.append({"id": "mock", "object": "chat.completion.chunk", "model": "mock",
                       "choices": [], "usage": {"prompt_tokens": 100, "completion_tokens": 20,
                                                "total_tokens": 120}})
        self.send_response(200)
        self.send_header("content-type", "text/event-stream")
        self.end_headers()
        for c in chunks:
            self.wfile.write(f"data: {json.dumps(c)}\n\n".encode())
        self.wfile.write(b"data: [DONE]\n\n")


server = ThreadingHTTPServer(("127.0.0.1", 0), Handler)
open(sys.argv[2], "w").write(str(server.server_address[1]))
server.serve_forever()
