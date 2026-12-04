import assert from "node:assert/strict";
import test from "node:test";
import { createGateway } from "./gateway.mjs";

test("apps share admission while dispatch retains app identity", async () => {
  const admitted = [];
  const invoked = [];
  const resetAt = new Date("2027-01-01T00:00:00Z");
  const gateway = createGateway({
    resolveApp: id => ["notes", "scores"].includes(id) && { id, workspaceId: "publisher" },
    authenticate: (request, app) => request.headers.get("X-Test-Audience") === app.id && "alice",
    admit(app, subject) {
      assert.equal(subject, "alice");
      admitted.push(app.workspaceId);
      return admitted.length <= 2 ? { allowed: true, release: "r1" } : { allowed: false, status: 429, resetAt };
    },
    invoke({ app, caller, release, path }) {
      invoked.push([app.id, caller, release, path]);
      return new Response(null, { status: 204 });
    },
  });
  const call = (host, audience) => gateway.fetch(new Request("https://" + host + "/items", {
    headers: { "X-Test-Audience": audience },
  }));
  assert.equal((await call("notes.apps.chariots.sh.example", "notes")).status, 404);
  assert.equal((await call("absent.apps.chariots.sh", "absent")).status, 404);
  assert.equal((await call("scores.apps.chariots.sh", "notes")).status, 401);
  for (const id of ["notes", "scores"]) {
    assert.equal((await call(id + ".apps.chariots.sh", id)).status, 204);
  }
  const limited = await call("notes.apps.chariots.sh", "notes");
  assert.equal(limited.status, 429);
  assert.equal(limited.headers.get("Retry-After"), resetAt.toUTCString());
  assert.deepEqual(admitted, ["publisher", "publisher", "publisher"]);
  assert.deepEqual(invoked, [
    ["notes", "alice", "r1", "/items"], ["scores", "alice", "r1", "/items"],
  ]);
});
