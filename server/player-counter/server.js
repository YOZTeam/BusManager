// Bus Manager players counter.
//
// The game sends an anonymous heartbeat every two minutes (a random id made at each start, nothing
// else but the game version). A player counts as online for 5 minutes after the last heartbeat.
// The website reads GET /count. No IP address or other identifier is stored.
//
//   PORT=26100 ALLOW_ORIGIN=https://busmanager.yoz-team.online node server.js

"use strict";
const http = require("http");

const PORT = Number(process.env.PORT || 26100);
const ALLOW_ORIGIN = process.env.ALLOW_ORIGIN || "https://busmanager.yoz-team.online";
const TTL_MS = Number(process.env.TTL_MS || 5 * 60 * 1000);
const MAX_PER_MINUTE = Number(process.env.MAX_PER_MINUTE || 30);
const ID_RE = /^[a-f0-9]{16,64}$/;

function createCounter(now = () => Date.now()) {
  const seen = new Map(); // id -> last heartbeat (ms)
  const hits = new Map(); // client key -> [window start, count], only kept in memory
  let peak = 0;
  return {
    ping(id) {
      if (typeof id !== "string" || !ID_RE.test(id)) return false;
      seen.set(id, now());
      peak = Math.max(peak, this.online());
      return true;
    },
    bye(id) {
      return seen.delete(id);
    },
    online() {
      const limit = now() - TTL_MS;
      for (const [id, t] of seen) if (t < limit) seen.delete(id);
      return seen.size;
    },
    peak() {
      return peak;
    },
    // Simple per-client limit so one machine cannot inflate the number.
    allow(key) {
      const t = now();
      const h = hits.get(key);
      if (!h || t - h[0] > 60_000) {
        hits.set(key, [t, 1]);
        return true;
      }
      h[1] += 1;
      return h[1] <= MAX_PER_MINUTE;
    },
    sweep() {
      this.online();
      const t = now();
      for (const [k, h] of hits) if (t - h[0] > 60_000) hits.delete(k);
    },
  };
}

function createServer(counter) {
  return http.createServer((req, res) => {
    const headers = {
      "Access-Control-Allow-Origin": ALLOW_ORIGIN,
      "Access-Control-Allow-Methods": "GET, POST, OPTIONS",
      "Access-Control-Allow-Headers": "Content-Type",
      "Cache-Control": "no-store",
    };
    const send = (code, body) => {
      res.writeHead(code, { ...headers, "Content-Type": "application/json" });
      res.end(JSON.stringify(body));
    };
    if (req.method === "OPTIONS") return send(204, {});
    const path = (req.url || "").split("?")[0];
    if (req.method === "GET" && path === "/count") {
      return send(200, { online: counter.online(), peak: counter.peak() });
    }
    if (req.method === "POST" && (path === "/ping" || path === "/bye")) {
      const key = req.socket.remoteAddress || "?";
      if (!counter.allow(key)) return send(429, { error: "slow down" });
      let body = "";
      req.on("data", (c) => {
        body += c;
        if (body.length > 1024) req.destroy();
      });
      req.on("end", () => {
        let id;
        try {
          id = JSON.parse(body).id;
        } catch {
          return send(400, { error: "bad json" });
        }
        const ok = path === "/ping" ? counter.ping(id) : (counter.bye(id), true);
        return ok ? send(200, { ok: true }) : send(400, { error: "bad id" });
      });
      return;
    }
    return send(404, { error: "not found" });
  });
}

module.exports = { createCounter, createServer };

if (require.main === module) {
  const counter = createCounter();
  setInterval(() => counter.sweep(), 30_000).unref();
  createServer(counter).listen(PORT, () => console.log(`player counter on :${PORT}`));
}
