// node --test tools/os-store/test.mjs
import { strict as is } from 'node:assert'
import { execFileSync } from 'node:child_process'
import { mkdirSync, mkdtempSync, rmSync, writeFileSync } from 'node:fs'
import { tmpdir } from 'node:os'
import { join } from 'node:path'
import { after, test } from 'node:test'
import { serve } from './host.mjs'
import { read } from './worker.mjs'

const root = mkdtempSync(join(tmpdir(), 'os-store-')), hub = join(root, 'github'); after(() => rmSync(root, { recursive: true, force: true }))
const git = (dir, ...a) => execFileSync('git', ['-C', dir, '-c', 'user.name=a', '-c', 'user.email=a@b.c', ...a], { env: { ...process.env, GIT_CONFIG_GLOBAL: '/dev/null' } }).toString().trim()
function repo(name, about, files = { 'change.patch': 'x'.repeat(2000), 'phone.png': 'png' }) {
  const dir = join(hub, name); mkdirSync(dir, { recursive: true }); try { git(dir, 'rev-parse', 'HEAD') } catch { git(dir, 'init', '-q', '-b', 'main') }
  for (const [f, t] of Object.entries({ 'violet.json': JSON.stringify({ violet: 1, name: 'Snowfall', line: 'It snows', category: 'Fun', sign: 'flake', ...about }), ...files })) writeFileSync(join(dir, f), t)
  git(dir, 'add', '-A'); git(dir, 'commit', '-q', '-m', 'one'); return git(dir, 'rev-parse', 'HEAD')
}
const A = 'a'.repeat(32), B = 'b'.repeat(32)

test('from a repository to a phone, by way of a checker', async () => {
  const one = repo('Ann/snow', {}); mkdirSync(join(root, 'd'), { recursive: true })
  const s = await serve({ github: hub, data: join(root, 'd/records.json'), key: 'k' }), at = `http://127.0.0.1:${s.port}`
  const get = async (p) => (await fetch(at + p)).json(), post = async (p, b, h = {}) => { const r = await fetch(at + p, { method: 'POST', body: JSON.stringify(b), headers: h }); return [r.status, await r.json()] }
  // found by itself, and it waits
  let [x] = (await get('/index.json')).changes
  is.deepEqual([x.repo, x.by, x.commit, x.checked, x.name, x.category, x.size, x.version], ['Ann/snow', 'Ann', one, false, 'Snowfall', 'Fun', 2000, '1.0'])
  is.equal(await (await fetch(at + x.picture)).text(), 'png')
  is.deepEqual((await get('/unchecked.json')).waiting, [{ repo: 'Ann/snow', commit: one }])
  // only the checker says it is fine
  is.equal((await post('/checked', { repo: 'ann/snow', commit: one, ok: true }))[0], 403)
  is.equal((await post('/checked', { repo: 'ann/snow', commit: one, ok: true }, { authorization: 'Bearer k' }))[0], 200)
  is.equal((await get('/index.json')).changes[0].checked, true)
  // a new version: people keep getting the one that was checked
  const two = repo('Ann/snow', { news: 'Softer' })
  is.equal((await post('/add', { repo: 'Ann/snow' }))[0], 200); [x] = (await get('/index.json')).changes
  is.deepEqual([x.commit, x.version], [one, '1.0'])
  await post('/checked', { repo: 'Ann/snow', commit: two, ok: true }, { authorization: 'Bearer k' }); [x] = (await get('/index.json')).changes
  is.deepEqual([x.commit, x.version, x.news], [two, '1.1', 'Softer'])
  // one voice a phone
  await post('/rate', { repo: 'Ann/snow', stars: 5, phone: A }); await post('/rate', { repo: 'ann/SNOW', stars: 2, phone: A }); await post('/rate', { repo: 'Ann/snow', stars: 5, phone: B })
  await post('/installed', { repo: 'Ann/snow', phone: A }); await post('/installed', { repo: 'Ann/snow', phone: A }); [x] = (await get('/index.json')).changes
  is.deepEqual([x.stars, x.installs], [3.5, 1])
  is.equal((await post('/rate', { repo: 'Ann/snow', stars: 9, phone: A }))[0], 400); is.equal((await post('/rate', { repo: 'no/thing', stars: 5, phone: A }))[0], 400)
  is.equal((await post('/add', { repo: '../x' }))[0], 400); is.equal((await post('/add', { repo: 'no/thing' }))[0], 400)
  s.server.close()
  // and all of it is there after a restart
  const again = await serve({ github: hub, data: join(root, 'd/records.json'), key: 'k' }); [x] = (await (await fetch(`http://127.0.0.1:${again.port}/index.json`)).json()).changes
  is.deepEqual([x.stars, x.installs, x.commit], [3.5, 1, two]); again.server.close()
})

test('what is not taken in, and why', () => {
  const sizes = { 'change.patch': 9, 'phone.png': 9 }, ok = { violet: 1, name: 'n', line: 'l' }, why = (j, s = sizes) => { try { read(JSON.stringify({ ...ok, ...j }), s); return '' } catch (e) { return e.message } }
  is.equal(why({}), ''); is.match(why({ name: 'x'.repeat(25) }), /24/); is.match(why({ line: 'a\nb' }), /one line/); is.match(why({ category: 'Best' }), /category/); is.match(why({ violet: 2 }), /cannot|can read/)
  is.match(why({}, { 'phone.png': 9 }), /change.patch/); is.match(why({}, { 'change.patch': 9 }), /picture/); is.match(why({ kind: 'system' }, { 'phone.png': 9 }), /made of changes/)
  const s = read(JSON.stringify({ ...ok, kind: 'system', with: [{ repo: 'A/b', commit: 'c'.repeat(40) }, { repo: '../x', commit: 'c'.repeat(40) }], sign: '../x', from: 'https://x' }), sizes)
  is.deepEqual([s.with, s.sign, s.from], [[{ repo: 'a/b', commit: 'c'.repeat(40) }], 'system', ''])
})
