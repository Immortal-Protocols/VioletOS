// The OS Store's service on this Mac, for the emulator and for trying it:
//
//   node tools/os-store/host.mjs --port 8787 --data build/os-store/service.json [--github build/os-store/github] [--all-checked]
//
// Its records live in one file. With --github, bare repositories in a folder (OWNER/REPO) stand in for GitHub, so nothing
// leaves the Mac; without it, it reads the real one. --all-checked says of everything at once that it was checked.
// In the emulator the store is http://store.violet (tools/net_relay.py: VIOLET_NET_HOSTS='{"store.violet":"127.0.0.1:8787"}').
import { execFile } from 'node:child_process'
import { existsSync, readFileSync, readdirSync, renameSync, writeFileSync } from 'node:fs'
import { createServer } from 'node:http'
import { resolve } from 'node:path'
import { fileURLToPath } from 'node:url'
import store from './worker.mjs'

/** Records in memory, written to a file after each change. */
export function records(file) {
  const all = file && existsSync(file) ? JSON.parse(readFileSync(file, 'utf8')) : {}
  return { async call({ op, collection, id, value }) {
    const k = `${collection}/${id}`
    if (op === 'get') return k in all ? { value: structuredClone(all[k]) } : null
    all[k] = structuredClone(value)
    if (file) { writeFileSync(file + '.new', JSON.stringify(all)); renameSync(file + '.new', file) }
    return { ok: true }
  } }
}

/** Repositories in a folder, as worker.mjs reads GitHub's. */
export function folder(root) {
  const git = (repo, ...args) => new Promise((done) => execFile('git', ['-C', resolve(root, repo), ...args], { encoding: 'buffer', maxBuffer: 16 << 20 }, (e, out) => done(e ? null : out)))
  const named = (repo) => { const [o, r] = repo.toLowerCase().split('/'); const owner = readdirSync(root).find((d) => d.toLowerCase() === o), it = owner && readdirSync(resolve(root, owner)).find((d) => d.toLowerCase() === r); return it ? `${owner}/${it}` : null }
  return {
    async look(repo) { const name = named(repo); if (!name) return null; const commit = (await git(name, 'rev-parse', 'HEAD'))?.toString().trim(); if (!commit) return null; const files = (await git(name, 'ls-tree', '-l', commit)).toString().trim().split('\n').map((l) => l.split(/\s+/)); return { repo: name, commit, sizes: Object.fromEntries(files.map((f) => [f[4], +f[3]])) } },
    async text(repo, commit, name) { return (await git(repo, 'cat-file', 'blob', `${commit}:${name}`))?.toString() ?? null },
    picture: (repo, commit) => `/p/${repo}/${commit}.png`,
    async search() { return existsSync(root) ? readdirSync(root).flatMap((o) => (o.startsWith('.') ? [] : readdirSync(resolve(root, o)).map((r) => `${o}/${r}`))) : [] },
    async png(path) { const m = path.match(/^\/p\/([\w-]+\/[\w.-]+)\/([0-9a-f]{40})\.png$/); return m && !m[1].includes('..') ? git(m[1], 'cat-file', 'blob', `${m[2]}:phone.png`) : null },
  }
}

export function serve({ port = 0, data = '', github = '', key = 'here', allChecked = false }) {
  const env = { records: records(data), CHECKER_KEY: key, ...(github ? { source: folder(github) } : {}) }
  const ask = (path, how = {}) => store.fetch(new Request(`http://store.violet${path}`, how), env)
  const server = createServer(async (q, a) => {
    try {
      if (q.method === 'GET' && q.url.startsWith('/p/') && env.source) { const png = await env.source.png(q.url); a.writeHead(png ? 200 : 404, { 'content-type': 'image/png', 'content-length': png?.length || 0 }); return a.end(png || '') }
      const chunks = []; for await (const c of q) chunks.push(c)
      if (allChecked && q.url === '/index.json') { await (await ask('/index.json')).text(); for (const w of (await (await ask('/unchecked.json')).json()).waiting) await ask('/checked', { method: 'POST', headers: { authorization: `Bearer ${key}` }, body: JSON.stringify({ ...w, ok: true }) }) }
      const r = await ask(q.url, { method: q.method, headers: q.headers.authorization ? { authorization: q.headers.authorization } : {}, ...(q.method === 'POST' ? { body: Buffer.concat(chunks) } : {}) })
      const out = Buffer.from(await r.arrayBuffer()); a.writeHead(r.status, { 'content-type': r.headers.get('content-type'), 'content-length': out.length }); a.end(out)
    } catch (e) { console.error(q.method, q.url, e); a.writeHead(500); a.end() }
  })
  return new Promise((done) => server.listen(port, '127.0.0.1', () => done({ server, port: server.address().port, env })))
}

if (process.argv[1] === fileURLToPath(import.meta.url)) {
  const arg = (n, d) => { const i = process.argv.indexOf('--' + n); return i < 0 ? d : process.argv[i + 1] }
  const s = await serve({ port: +arg('port', 8787), data: arg('data', ''), github: arg('github', ''), key: process.env.CHECKER_KEY || 'here', allChecked: process.argv.includes('--all-checked') })
  console.log(`the OS Store is at http://127.0.0.1:${s.port}`)
}
