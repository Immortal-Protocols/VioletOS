// The OS Store's service: the list every phone reads, ratings and installs. An ES module for Chariot
// (docs/os-store.md), the same code on a Mac for the emulator and the tests (host.mjs).
//
//   GET  /health            "ok"
//   GET  /index.json        {"violet": 1, "changes": [...]}: every change and system, each at its newest checked commit
//   GET  /unchecked.json    what waits for a checker
//   POST /add               {"repo": "OWNER/REPO"}: read it and take it in; it says "being checked" until it is
//   POST /rate              {"repo", "stars": 1..5, "phone"}: one a phone, a later one replaces it
//   POST /installed         {"repo", "phone"}: counted once a phone
//   POST /checked           {"repo", "commit", "ok", "why"} with `Authorization: Bearer <env.CHECKER_KEY>`
//
// A change is a public repository with violet.json, change.patch and phone.png. The service holds no code and no
// pictures: it says which repository at which commit, and whoever builds it fetches exactly that commit. `phone`
// is a random number each phone made for this; nobody's name, address or account is asked for or kept.
const TOPIC = 'violetos-change', EVERY = 10 * 60e3, MOST = 5000
const CATEGORIES = ['Looks', 'Animations', 'Gestures', 'Fun', 'Other'], LIMITS = { name: 24, line: 28, text: 400, news: 200 }
const REPO = /^[A-Za-z0-9][A-Za-z0-9-]{0,38}\/[A-Za-z0-9._-]{1,100}$/, COMMIT = /^[0-9a-f]{40}$/, PHONE = /^[0-9a-f]{32}$/

const reply = (status, body) => new Response(typeof body === 'string' ? body : JSON.stringify(body), {
  status, headers: { 'content-type': typeof body === 'string' ? 'text/plain; charset=utf-8' : 'application/json', 'cache-control': status === 200 ? 'public, max-age=60' : 'no-store' } })
class Refused extends Error {}
const no = (why) => { throw new Refused(why) }

/** GitHub, read without an account: only what is public, only the three files. */
export const github = {
  async json(path) {
    const r = await fetch(`https://api.github.com${path}`, { headers: { accept: 'application/vnd.github+json', 'user-agent': 'violet-os-store' } })
    return r.ok ? r.json() : null
  },
  /** Its newest commit, its name as its owner writes it, and the files there with their sizes. */
  async look(repo) {
    const it = await this.json(`/repos/${repo}`)
    if (!it || it.private) return null
    const [head] = (await this.json(`/repos/${repo}/commits?per_page=1`)) || []
    const files = head && await this.json(`/repos/${repo}/contents/?ref=${head.sha}`)
    return Array.isArray(files) ? { repo: it.full_name, commit: head.sha, sizes: Object.fromEntries(files.map((f) => [f.name, f.size])) } : null
  },
  async text(repo, commit, name) { const r = await fetch(this.picture(repo, commit, name)); return r.ok ? r.text() : null },
  picture: (repo, commit, name = 'phone.png') => `https://raw.githubusercontent.com/${repo}/${commit}/${name}`,
  async search() { return ((await this.json(`/search/repositories?q=topic:${TOPIC}&sort=updated&per_page=100`))?.items || []).filter((r) => !r.private).map((r) => r.full_name) },
}

/** What violet.json says, checked as tools/os_store.py checks it; throws Refused with the reason in words. */
export function read(raw, sizes = {}) {
  let j; try { j = JSON.parse(raw) } catch { no('violet.json is not JSON.') }
  if (j?.violet !== 1) no('violet.json is not one this store can read.')
  const kind = j.kind ?? 'change', out = { kind }
  if (!['change', 'system'].includes(kind)) no('"kind" is change or system.')
  for (const [k, most] of Object.entries(LIMITS)) { const v = j[k] ?? ''; if (typeof v !== 'string' || /[\u0000-\u001f]/.test(v)) no(`"${k}" is one line of text.`); if ([...v].length > most) no(`"${k}" has more than ${most} letters.`); out[k] = v.trim() }
  if (!out.name || !out.line) no('It needs a name and a line.')
  out.category = j.category ?? 'Other'; if (kind === 'change' && !CATEGORIES.includes(out.category)) no(`"category" is one of ${CATEGORIES.join(', ')}.`)
  out.part = String(j.part ?? 'other').slice(0, 24); out.sign = /^[a-z0-9]{1,24}$/.test(j.sign ?? '') ? j.sign : 'system'
  out.from = typeof j.from === 'string' && REPO.test(j.from) ? j.from.toLowerCase() : ''
  if (kind === 'system') { out.with = (Array.isArray(j.with) ? j.with : []).slice(0, 16).filter((r) => REPO.test(r?.repo ?? '') && COMMIT.test(r?.commit ?? '')).map((r) => ({ repo: r.repo.toLowerCase(), commit: r.commit })) }
  if (kind === 'change' && !sizes['change.patch']) no('change.patch is missing.')
  if (kind === 'system' && !out.with.length && !sizes['change.patch']) no('A system is made of changes, or brings one of its own.')
  if (!sizes['phone.png']) no('phone.png, its picture, is missing.')
  out.size = sizes['change.patch'] || 0
  return out
}

export default {
  async fetch(request, env) {
    const url = new URL(request.url), source = env.source || github, now = env.now?.() ?? Date.now()
    const get = async (id, empty) => (await env.records.call({ op: 'get', collection: 'os-store', id }))?.value ?? empty
    const put = (id, value) => env.records.call({ op: 'put', collection: 'os-store', id, value, request_id: crypto.randomUUID() })
    const key = (repo) => 'people:' + repo.toLowerCase().replace(/[^a-z0-9.-]/g, '_')
    const body = async () => { const raw = await request.text(); if (raw.length > 4096) no('Too much.'); try { return JSON.parse(raw) || {} } catch { return no('Not JSON.') } }

    /** Take a repository in at its newest commit; what was checked stays in the list until the new one is. */
    const take = async (all, repo) => {
      const at = await source.look(repo); if (!at) no('That repository could not be read. Is it public?')
      const id = at.repo.toLowerCase(), had = all[id]
      if (had?.newest?.commit === at.commit) return had
      const about = read(await source.text(at.repo, at.commit, 'violet.json'), at.sizes)
      const versions = (had?.versions || 0) + 1
      return (all[id] = { repo: at.repo, checked: had?.checked || null, versions, newest: { ...about, commit: at.commit, version: `1.${versions - 1}`, date: Math.floor(now / 1000) } })
    }
    /** An entry as the phone reads it (apps/open/osstore/src/data.rs). */
    const item = (e, people) => { const v = e.checked || e.newest; return { repo: e.repo, by: e.repo.split('/')[0], ...v, picture: source.picture(e.repo, v.commit), checked: !!e.checked, stars: people?.stars || 0, installs: people?.installs || 0 } }

    try {
      if (request.method === 'GET' && url.pathname === '/health') return reply(200, 'ok')
      if (request.method === 'GET' && ['/index.json', '/unchecked.json'].includes(url.pathname)) {
        let all = await get('all', {}); const looked = await get('looked', 0)
        if (now - looked > EVERY && source.search) {
          await put('looked', now)
          for (const repo of await source.search().catch(() => [])) await take(all, repo).catch(() => {})
          await put('all', all)
        }
        const entries = Object.values(all).filter((e) => !e.gone)
        if (url.pathname === '/unchecked.json') return reply(200, { waiting: entries.filter((e) => e.newest.commit !== e.checked?.commit && e.refused !== e.newest.commit).map((e) => ({ repo: e.repo, commit: e.newest.commit })) })
        const sums = await get('sums', {})
        return reply(200, { violet: 1, changes: entries.map((e) => item(e, sums[e.repo.toLowerCase()])) })
      }
      if (request.method === 'POST' && url.pathname === '/add') {
        const { repo } = await body(); if (!REPO.test(repo ?? '')) no('Which repository? OWNER/REPO.')
        const all = await get('all', {}), e = await take(all, repo); await put('all', all)
        return reply(200, item(e, (await get('sums', {}))[e.repo.toLowerCase()]))
      }
      if (request.method === 'POST' && ['/rate', '/installed'].includes(url.pathname)) {
        const { repo, stars, phone } = await body(), all = await get('all', {}), e = all[String(repo).toLowerCase()]
        if (!e) no('That is not in the store.'); if (!PHONE.test(phone ?? '')) no('Which phone?')
        const people = await get(key(e.repo), { stars: {}, installs: [] })
        if (url.pathname === '/rate') { if (![1, 2, 3, 4, 5].includes(stars)) no('One to five stars.'); if (!(phone in people.stars) && Object.keys(people.stars).length >= MOST) delete people.stars[Object.keys(people.stars)[0]]; people.stars[phone] = stars }
        else if (!people.installs.includes(phone)) { people.installs.push(phone); people.more = (people.more || 0) + Math.max(0, people.installs.length - MOST); people.installs = people.installs.slice(-MOST) }
        await put(key(e.repo), people)
        const v = Object.values(people.stars), sums = await get('sums', {})
        sums[e.repo.toLowerCase()] = { stars: v.length ? Math.round((v.reduce((a, b) => a + b, 0) / v.length) * 10) / 10 : 0, installs: people.installs.length + (people.more || 0) }
        await put('sums', sums)
        return reply(200, sums[e.repo.toLowerCase()])
      }
      if (request.method === 'POST' && url.pathname === '/checked') {
        if (!env.CHECKER_KEY || request.headers.get('authorization') !== `Bearer ${env.CHECKER_KEY}`) return reply(403, { error: 'Only the store’s checker can say that.' })
        const { repo, commit, ok, why } = await body(), all = await get('all', {}), e = all[String(repo).toLowerCase()]
        if (!e || e.newest.commit !== commit) no('That commit is not the one that waits.')
        if (ok === true) e.checked = e.newest; else { e.refused = commit; e.why = String(why || '').slice(0, 300) }
        await put('all', all)
        return reply(200, { ok: true })
      }
      return reply(404, { error: 'Not here.' })
    } catch (e) {
      if (e instanceof Refused) return reply(400, { error: e.message })
      throw e
    }
  },
}
