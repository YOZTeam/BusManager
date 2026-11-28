"use strict";
const test = require("node:test");
const assert = require("node:assert");
const { createCounter, createServer } = require("./server");

test("players count for five minutes after their last heartbeat", () => {
  let t = 0;
  const c = createCounter(() => t);
  assert.ok(c.ping("a".repeat(16)));
  assert.ok(c.ping("b".repeat(16)));
  assert.strictEqual(c.online(), 2);
  t = 4 * 60_000;
  c.ping("a".repeat(16));
  t = 6 * 60_000;
  assert.strictEqual(c.online(), 1);
  assert.strictEqual(c.peak(), 2);
  c.bye("a".repeat(16));
  assert.strictEqual(c.online(), 0);
});

test("bad ids are refused and clients are rate limited", () => {
  const c = createCounter(() => 0);
  assert.strictEqual(c.ping("../etc/passwd"), false);
  assert.strictEqual(c.ping(42), false);
  assert.strictEqual(c.online(), 0);
  let ok = 0;
  for (let i = 0; i < 100; i++) if (c.allow("1.2.3.4")) ok++;
  assert.strictEqual(ok, 30);
  assert.ok(c.allow("5.6.7.8"));
});

test("http: ping then count", async () => {
  const server = createServer(createCounter());
  await new Promise((r) => server.listen(0, r));
  const base = `http://127.0.0.1:${server.address().port}`;
  const post = (p, body) =>
    fetch(base + p, { method: "POST", body: JSON.stringify(body) });
  assert.strictEqual((await post("/ping", { id: "c0ffee00c0ffee00" })).status, 200);
  assert.strictEqual((await post("/ping", { id: "nope" })).status, 400);
  const r = await fetch(base + "/count");
  assert.deepStrictEqual((await r.json()).online, 1);
  assert.strictEqual((await fetch(base + "/other")).status, 404);
  server.close();
});
