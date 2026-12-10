// Bus Manager players counter.
//
// The game sends an anonymous heartbeat every two minutes (a random id made at each start, nothing
// else but the game version). A player counts as online for 5 minutes after the last heartbeat.
// The website reads GET /count. No IP address or other identifier is stored.
//
// It also receives crash reports (POST /crash) that a player chose to send from the game's crash window:
// they are saved as text files in CRASH_DIR and, when CRASH_WEBHOOK_URL is set, posted to a Discord channel.
// (The webhook address stays on this server; it is never put in the game.)
//
//   PORT=26100 ALLOW_ORIGIN=https://busmanager.yoz-team.online node server.js
//   CRASH_DIR=./crashes CRASH_WEBHOOK_URL=https://discord.com/api/webhooks/... node server.js

"use strict";
const http = require("http");
const fs = require("fs");
const path = require("path");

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

const MAX_REPORT_BYTES = 100_000;
const REPORTS_PER_HOUR = Number(process.env.REPORTS_PER_HOUR || 5);
const KEEP_REPORTS = Number(process.env.KEEP_REPORTS || 300);

// Checks a crash report from the game and returns only the fields we keep, cut to a sane length.
function cleanReport(r) {
  if (!r || typeof r !== "object") return null;
  const str = (v, n) => (typeof v === "string" ? v.slice(0, n) : "");
  const id = str(r.id, 16);
  if (!/^[a-f0-9]{4,16}$/.test(id)) return null;
  const text = str(r.text, 90_000);
  if (text.length < 20) return null;
  return {
    id,
    version: str(r.version, 40),
    os: str(r.os, 120),
    message: str(r.message, 400),
    location: str(r.location, 300),
    comment: str(r.comment, 2000),
    text,
  };
}

// Where reports go: files in `dir` (the newest KEEP_REPORTS stay) and, if set, a Discord webhook.
function createCrashStore({ dir, webhook, forward = forwardToDiscord, now = () => Date.now() } = {}) {
  const hits = new Map();
  return {
    allow(key) {
      const t = now();
      const h = hits.get(key);
      if (!h || t - h[0] > 3_600_000) {
        hits.set(key, [t, 1]);
        return true;
      }
      h[1] += 1;
      return h[1] <= REPORTS_PER_HOUR;
    },
    async save(report) {
      if (dir) {
        fs.mkdirSync(dir, { recursive: true });
        fs.writeFileSync(path.join(dir, `crash-${now()}-${report.id}.txt`), report.text);
        const files = fs.readdirSync(dir).filter((f) => f.startsWith("crash-")).sort();
        for (const f of files.slice(0, Math.max(0, files.length - KEEP_REPORTS))) fs.unlinkSync(path.join(dir, f));
      }
      if (webhook) {
        try {
          await forward(webhook, report);
        } catch (e) {
          console.error("webhook failed:", e.message);
        }
      }
    },
  };
}

async function forwardToDiscord(webhook, r) {
  const summary =
    `**Crash report ${r.id}** - Bus Manager ${r.version} (${r.os})\n` +
    `\`${r.message.slice(0, 300)}\`\n${r.location}` +
    (r.comment ? `\n> ${r.comment.slice(0, 500).replace(/\n/g, "\n> ")}` : "");
  const form = new FormData();
  form.append("payload_json", JSON.stringify({ username: "Bus Manager crashes", content: summary.slice(0, 1900), allowed_mentions: { parse: [] } }));
  form.append("files[0]", new Blob([r.text], { type: "text/plain" }), `crash-${r.id}.txt`);
  const res = await fetch(webhook, { method: "POST", body: form });
  if (!res.ok) throw new Error(`Discord answered ${res.status}`);
}

function createServer(counter, crashes) {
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
    const urlPath = path;
    if (req.method === "GET" && path === "/count") {
      return send(200, { online: counter.online(), peak: counter.peak() });
    }
    if (req.method === "POST" && urlPath === "/crash") {
      if (!crashes) return send(404, { error: "not found" });
      const key = req.socket.remoteAddress || "?";
      if (!crashes.allow(key)) return send(429, { error: "too many reports" });
      let body = "";
      let tooBig = false;
      req.on("data", (c) => {
        body += c;
        if (body.length > MAX_REPORT_BYTES) {
          tooBig = true;
          req.destroy();
        }
      });
      req.on("end", async () => {
        if (tooBig) return;
        let report;
        try {
          report = cleanReport(JSON.parse(body));
        } catch {
          return send(400, { error: "bad json" });
        }
        if (!report) return send(400, { error: "bad report" });
        await crashes.save(report);
        return send(200, { ok: true, id: report.id });
      });
      return;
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

module.exports = { createCounter, createServer, createCrashStore, cleanReport };

if (require.main === module) {
  const counter = createCounter();
  setInterval(() => counter.sweep(), 30_000).unref();
  const crashes = createCrashStore({
    dir: process.env.CRASH_DIR || path.join(__dirname, "crashes"),
    webhook: process.env.CRASH_WEBHOOK_URL || "",
  });
  createServer(counter, crashes).listen(PORT, () => console.log(`player counter on :${PORT}`));
}
