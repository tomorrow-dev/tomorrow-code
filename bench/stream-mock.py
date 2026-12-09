#!/usr/bin/env python3
"""A Chat Completions server that streams one answer at a steady pace, for `bench/stream.sh`.

    stream-mock.py <port-file> [words=200] [interval-ms=25] [first-ms=3000]

Every request gets `words` words, one per SSE event, `interval-ms` apart, after `first-ms` of silence
(time to open the stream in the client under test). No tool call, no network.
"""
import json
import sys
import time
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer

port_file = sys.argv[1]
words = int(sys.argv[2]) if len(sys.argv) > 2 else 200
interval = (int(sys.argv[3]) if len(sys.argv) > 3 else 25) / 1000
first = (int(sys.argv[4]) if len(sys.argv) > 4 else 3000) / 1000


def chunk(delta, finish=None):
    return {"id": "mock", "object": "chat.completion.chunk", "model": "mock",
            "choices": [{"index": 0, "delta": delta, "finish_reason": finish}]}


class Handler(BaseHTTPRequestHandler):
    def log_message(self, *args):
        pass

    def do_POST(self):
        self.rfile.read(int(self.headers["content-length"]))
        self.send_response(200)
        self.send_header("content-type", "text/event-stream")
        self.end_headers()
        time.sleep(first)
        events = [chunk({"role": "assistant", "content": f"mot{i} "}) for i in range(words)]
        events.append(chunk({}, "stop"))
        events.append({"id": "mock", "object": "chat.completion.chunk", "model": "mock", "choices": [],
                       "usage": {"prompt_tokens": 100, "completion_tokens": words, "total_tokens": 100 + words}})
        for event in events:
            self.wfile.write(f"data: {json.dumps(event)}\n\n".encode())
            self.wfile.flush()
            time.sleep(interval)
        self.wfile.write(b"data: [DONE]\n\n")


server = ThreadingHTTPServer(("127.0.0.1", 0), Handler)
open(port_file, "w").write(str(server.server_address[1]))
server.serve_forever()
