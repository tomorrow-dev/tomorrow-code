#!/usr/bin/env node
// A reverse proxy that behaves like the worst a VPS puts in front of the daemon, for `bench/stream.sh`:
//
//   stream-proxy.mjs <listen-port> <target-port> [--latency ms] [--buffer bytes] [--flush ms]
//                    [--gzip | --brotli] [--kbps n]
//
//   --latency ms    each chunk of the response is delayed by this much (one way), in order
//   --buffer bytes  the response is held until this many bytes are waiting, or --flush ms passed
//                   since the first byte waiting (nginx `proxy_buffering on` holds 4 KiB or 8 KiB)
//   --gzip/--brotli compresses the response, without flushing: the compressor keeps the bytes until
//                   its own window is full (nginx `gzip on` for text/event-stream)
//   --kbps n        the response goes out at n kilobits per second
//
// The request goes through untouched, with its Host.
import http from "node:http";
import zlib from "node:zlib";

const [listen, target, ...rest] = process.argv.slice(2);
const opt = (name, fallback) => {
  const at = rest.indexOf(`--${name}`);
  return at < 0 ? fallback : Number(rest[at + 1]);
};
const has = (name) => rest.includes(`--${name}`);
const latency = opt("latency", 0);
const buffer = opt("buffer", 0);
const flushMs = opt("flush", 5000);
const kbps = opt("kbps", 0);
if (!listen || !target) {
  console.error("usage: stream-proxy.mjs <listen-port> <target-port> [options]");
  process.exit(2);
}

/** Sends `chunk` to `res` after `latency` ms, keeping the order, at most `kbps` kilobits a second. */
function paced(res) {
  let ready = Date.now();
  return (chunk) => {
    const wire = kbps ? (chunk.length * 8) / kbps : 0;
    ready = Math.max(ready, Date.now() + latency) + wire;
    setTimeout(() => res.writable && res.write(chunk), Math.max(0, ready - Date.now()));
  };
}

http
  .createServer((req, res) => {
    const up = http.request(
      { host: "127.0.0.1", port: Number(target), path: req.url, method: req.method, headers: req.headers },
      (answer) => {
        const headers = { ...answer.headers };
        if (has("gzip")) headers["content-encoding"] = "gzip";
        if (has("brotli")) headers["content-encoding"] = "br";
        delete headers["content-length"];
        res.writeHead(answer.statusCode ?? 502, headers);
        const send = paced(res);
        let held = [];
        let size = 0;
        let timer;
        const release = () => {
          clearTimeout(timer);
          timer = undefined;
          if (size) send(Buffer.concat(held));
          held = [];
          size = 0;
        };
        const hold = (chunk) => {
          if (!buffer) return send(chunk);
          held.push(chunk);
          size += chunk.length;
          if (size >= buffer) release();
          else timer ??= setTimeout(release, flushMs);
        };
        const sink = has("gzip") ? zlib.createGzip() : has("brotli") ? zlib.createBrotliCompress() : null;
        if (sink) {
          sink.on("data", hold);
          sink.on("end", release);
          answer.pipe(sink);
        } else {
          answer.on("data", hold);
          answer.on("end", release);
        }
        answer.on("end", () => setTimeout(() => res.end(), latency + 50));
        res.on("close", () => up.destroy());
      },
    );
    up.on("error", () => res.destroy());
    req.pipe(up);
  })
  .listen(Number(listen), "127.0.0.1");
