# Answers that stream slowly on a VPS: measure, then fix the proxy

The web client shows an answer as the model writes it. Between the model and your browser the pieces go through the daemon, then whatever you put in front of it (Tailscale Serve, nginx, Caddy, Cloudflare). A proxy that buffers or compresses an event stream holds the pieces back and delivers them in batches: the answer seems slow, then jumps. This guide measures where the time goes and gives the proxy settings that leave the stream alone.

## What `tmrw` does for you

- The stream is sent with `Cache-Control: no-cache, no-transform` and `X-Accel-Buffering: no`, never compressed by the daemon, with `TCP_NODELAY`.
- A `: ping` comment goes out after 15 s of silence, so a proxy that cuts idle connections keeps it.
- A streaming block goes out as what it added since the last frame, not as the whole block each time: the bytes on the wire grow with the answer, not with its square.
- When connections cannot keep up (more than 8 KiB waiting on a client), the pieces are spaced out from 50 ms to 200 ms.
- When the page sees pieces wait at least a second and then arrive together, twice, it offers **Whole answer**: each answer then shows at once when it ends. It is off by default, and also at **Settings > Advanced > Whole answer** (`completeAnswers`). It applies from the next turn.

## Measure on the VPS

Run these on the server, in this order. Keep each output. The stream of the daemon is served to paired devices only: make a token for the measures once, and keep it in the environment of the shell.

```sh
export TMRW_WEB_TOKEN="$(tmrw web pair --token probe)"
```

**1. The stream, straight from the daemon (no proxy).** In a second terminal, start an answer that takes a while (`tmrw --bg "Write a 40-line summary of this repository"`), note the session id (the `s=` of the address of its page in the web client), then:

```sh
tmrw doctor stream "http://127.0.0.1:7420/api/session/events?id=<session-id>&since=0" 30
```

It prints the status and headers (look for `cache-control: no-cache, no-transform`, and no `content-encoding`), then one line: how many network chunks arrived, the first one in ms, the gaps between chunks (p50, p95, max) and the `bursts`. `bursts` is the number of times the stream, after at least 5 chunks, stayed silent for at least 1 s and then delivered 3 chunks or more within 20 ms; the chunks that open an answer, after the silence of the model, do not count. The verdict also says so when half of the chunks come 0.5 s or more after the one before, where the daemon sends one every 50 ms.

**2. The same stream through your proxy**, from the same server, with the address your browser uses (`https://<machine>.<tailnet>.ts.net`, your domain):

```sh
tmrw doctor stream "https://<your-address>/api/session/events?id=<session-id>&since=0" 30
```

If `compressed:` shows up, or `bursts` is not 0 here while it was 0 in step 1, the proxy is the cause: go to the settings below. A proxy that asks you to sign in answers with an error status instead of a stream; then measure in the browser (step 4).

**3. Every stage of the chain.** Give the daemon a probe file, and restart it:

```sh
systemctl --user edit tmrw        # add:  [Service]  Environment=TMRW_STREAM_PROBE=/tmp/tmrw-stream
systemctl --user restart tmrw
```

Start an answer, watch it with step 1 or 2 (the command writes its own `client` marks to the file when it has the same variable: `TMRW_STREAM_PROBE=/tmp/tmrw-stream tmrw doctor stream ...`), then:

```sh
tmrw doctor stream /tmp/tmrw-stream
```

The table has one row per stage, in the order a piece goes through (`thinking`, `render` and `tool` hang off the chain): `turn` (the core began the turn), `ready` (request built), `sent` (handed to the HTTP client), `provider` (the body of the model's response), `thinking` (a reasoning delta), `core`, `render` (the TUI drew it), `heard` (the daemon), `flush` (after the 50 ms hold), `write` (the frame handed to the connection), `client` and `tool` (a tool result). Then what each stage of the main chain (`turn` to `client`) adds, first piece and last piece. Read it like this:

| What you see | What it means |
| --- | --- |
| `provider -> core` large | the agent loop is busy: look at the machine (CPU, memory) |
| `heard -> flush` around 50 ms | the normal hold; more than 200 ms means the connections cannot keep up |
| `write -> client` large, and `bursts` above 0 | the network or a proxy between the daemon and the reader |
| `provider` itself late or in bursts | the model's API, not tmrw |

Remove the variable and restart when you are done: the probe appends a line per piece.

**4. In the browser.** Open the session, let an answer stream, and in the developer console run `tmrwStream()`: it returns when each piece of text arrived (ms from the first one), the bursts it saw, and how long the page took to paint each piece.

**5. The whole thing, locally and reproducibly.** From a checkout, `bench/stream.sh` starts an isolated daemon with a scripted model and puts `bench/stream-proxy.mjs` in front of it with 100 or 300 ms of latency, buffering, gzip, brotli and a 256 kbit/s link, and prints the table of each scenario.

### What the bench measured here

On the machine of the developer (no VPS), 200 words of 6 characters, one every 25 ms, from `bench/stream.sh`:

| Scenario | Chunks at the client | Gap p50 / p95 | First chunk | Verdict |
| --- | --- | --- | --- | --- |
| direct | 95 | 49.9 / 51.6 ms | 37 ms | not held back |
| proxy, 300 ms latency | 118 | 49.9 / 52.2 ms | 344 ms | not held back (the latency only shifts it) |
| proxy, 8 KiB buffer, 4 s flush | 4 | 4054 / 7796 ms | 4144 ms | held back |
| proxy, gzip | 1 in 22 s | | 111 ms | compressed, held back |

Inside the daemon the hold is 50 ms (`heard -> flush`), the frame is written at once (`flush -> write` under 1 ms), and the 1290 characters of text cost 13.4 KB on the wire: about 140 bytes of envelope per frame, where the whole block each time would have cost the sum of the growing text.

## Proxy settings

Whatever the proxy, three things must hold for `/api/*`: no response buffering, no compression, a read timeout of at least an hour.

### Tailscale Serve

Nothing to change: Serve does not buffer or compress. `tailscale serve --bg 7420` (or the **Serve** offer of `tmrw`). If the stream is late with Serve alone, the cause is elsewhere (step 3).

### nginx

```nginx
location / {
    proxy_pass http://127.0.0.1:7420;
    proxy_http_version 1.1;
    proxy_set_header Host $host;
    proxy_set_header Connection "";
    proxy_buffering off;
    proxy_cache off;
    gzip off;
    proxy_read_timeout 3600s;
}
```

`proxy_buffering off` holds for the whole server block; `gzip off` matters when `gzip on` is set higher (nginx compresses `text/event-stream` only if you list it in `gzip_types`). Reload with `nginx -s reload`. The daemon already answers `X-Accel-Buffering: no`, which nginx honours, unless `proxy_ignore_headers X-Accel-Buffering` is set.

### Caddy

```caddyfile
tmrw.example.com {
    reverse_proxy 127.0.0.1:7420 {
        flush_interval -1
    }
}
```

`flush_interval -1` flushes every write at once (Caddy also does it for `text/event-stream`). Do not add `encode` for this site, or exclude the stream: `@api path /api/*` then `encode @notapi ...` with a matcher that leaves `/api/*` out.

### Cloudflare

- The proxy (orange cloud) streams `text/event-stream` and honours `no-transform`, but the free plan closes a connection that is silent for 100 s: the 15 s `: ping` of the daemon keeps it open.
- In **Caching > Cache Rules**, bypass the cache for `/api/*`. Leave Rocket Loader and Auto Minify off for the zone.
- Behind Cloudflare *and* nginx, set both: nginx is the one that buffers.
- If answers still come in batches, switch to **Whole answer** (Settings > Advanced): it removes the dependence on the stream's timing.

## When nothing helps

Turn on **Whole answer**. The answer shows when it ends, with the same content; the terminal and the sessions' work are not touched.
