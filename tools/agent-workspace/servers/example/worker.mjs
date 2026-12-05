// Chariot ES module backend example for a shared list of items.
// Deploy with deploy_backend (servers/NAME/worker.mjs).
//
//   GET  /health     -> 200 "ok"
//   GET  /items      -> JSON array of the newest 50 items
//   GET  /items.txt  -> newline-delimited "id\ttime\ttext"
//   POST /items      -> {"text": "..."} or plain text; 201 with the saved item

const COLLECTION = "items";
const RECORD_ID = "list";
const KEEP = 500;

function reply(status, body, contentType = "application/json") {
  return new Response(body, {
    status,
    headers: { "content-type": contentType },
  });
}

async function loadItems(env) {
  const rec = await env.records.call({ op: "get", collection: COLLECTION, id: RECORD_ID });
  return Array.isArray(rec?.value) ? rec.value : [];
}

export default {
  async fetch(request, env) {
    const url = new URL(request.url);
    if (request.method === "GET" && url.pathname === "/health") {
      return reply(200, "ok", "text/plain; charset=utf-8");
    }
    if (request.method === "GET" && (url.pathname === "/items" || url.pathname === "/items.txt")) {
      const items = (await loadItems(env)).slice(-50).reverse();
      if (url.pathname === "/items.txt") {
        const lines = items.map((i) => `${i.id}\t${i.time}\t${i.text}\n`).join("");
        return reply(200, lines, "text/plain; charset=utf-8");
      }
      return reply(200, JSON.stringify(items));
    }
    if (request.method === "POST" && url.pathname === "/items") {
      const raw = await request.text();
      if (!raw || raw.length > 65536) {
        return reply(413, JSON.stringify({ error: "empty or too large" }));
      }
      let text = raw;
      if ((request.headers.get("content-type") || "").startsWith("application/json")) {
        try {
          const parsed = JSON.parse(raw);
          if (typeof parsed?.text !== "string") {
            return reply(400, JSON.stringify({ error: 'send {"text": "..."}' }));
          }
          text = parsed.text;
        } catch {
          return reply(400, JSON.stringify({ error: 'send {"text": "..."}' }));
        }
      }
      text = text.replace(/[\t\r\n]+/g, " ").trim();
      const items = await loadItems(env);
      const nextId = items.length ? items[items.length - 1].id + 1 : 1;
      const item = { id: nextId, time: Math.floor(Date.now() / 1000), text };
      await env.records.call({
        op: "put",
        collection: COLLECTION,
        id: RECORD_ID,
        value: [...items, item].slice(-KEEP),
        request_id: crypto.randomUUID(),
      });
      return reply(201, JSON.stringify(item));
    }
    return reply(404, JSON.stringify({ error: "not found" }));
  },
};
