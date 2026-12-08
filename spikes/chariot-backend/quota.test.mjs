import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { DatabaseSync } from "node:sqlite";
import test from "node:test";
import { workspaceQuota } from "./quota.mjs";

test("durable reservations survive eviction and protect the owner's last 500 calls", () => {
  const sql = name => readFileSync(new URL(name, import.meta.url), "utf8");
  const db = new DatabaseSync(":memory:");
  db.exec(sql("workspace.sql"));
  const statement = db.prepare(sql("admit.sql"));
  const reserve = (month, pool) => Boolean(statement.get({ 1: month, 2: pool }));
  let consume = workspaceQuota(reserve);
  assert.equal(consume("2026-12", false), true);
  consume = workspaceQuota(reserve); // Discard the 24 unspent slots.
  for (let i = 0; i < 9475; i++) assert.equal(consume("2026-12", false), true);
  assert.equal(consume("2026-12", false), false);
  for (let i = 0; i < 500; i++) assert.equal(consume("2026-12", true), true);
  assert.equal(consume("2026-12", true), false);
  assert.equal(consume("2027-01", false), true);
  db.close();
});
