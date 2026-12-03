// Private stdio IPC for violet_voice -> Codex app-server (voice conversation & journal sessions).
import { createInterface } from 'node:readline';
import { Codex } from './codex.mjs';
import { lifeResearchPolicy, publicPageReceipt } from './life-research.mjs';

const sessions = new Map();
const calls = new Map();
let nextCall = 0;
const send = value => process.stdout.write(JSON.stringify(value) + '\n');
const fail = () => ({ success: false, contentItems: [{ type: 'inputText', text: 'Tool unavailable or cancelled.' }] });
const cancelled = (session, callId) => send({ session, event: 'tool_cancelled', callId });

const cancelCalls = session => {
  for (const [id, call] of calls) {
    if (call.session === session) {
      clearTimeout(call.timer);
      call.resolve(fail());
      calls.delete(id);
      cancelled(session, id);
    }
  }
};

async function handle(m) {
  if (m.op === 'tool_result') {
    const call = calls.get(m.callId);
    if (call) {
      calls.delete(m.callId);
      clearTimeout(call.timer);
      call.resolve(m.result);
    }
    return;
  }
  if (m.op === 'open') {
    if (sessions.has(m.session)) throw Error('Session already exists');
    const research = m.purpose === 'public_research';
    const character = m.purpose === 'character_life';
    if (research && (!Array.isArray(m.tools) || m.tools.length)) throw Error('Research cannot have phone tools');
    const registeredTools = new Set((m.tools || []).map(tool => tool.name));
    const toolTimeoutMs = 60000;
    const publish = event => {
      if (sessions.get(m.session) === c) send({ session: m.session, threadId: c.thread, ...event });
    };
    const c = new Codex(m.cwd, {
      publicResearch: research,
      characterLife: character,
      model: m.model,
      developerInstructions: research ? lifeResearchPolicy : m.instructions,
      dynamicTools: (m.tools || []).map(tool => ({ type: 'function', ...tool })),
      handleToolCall: params => {
        if (!registeredTools.has(params.tool)) {
          return Promise.resolve({
            success: false,
            contentItems: [{ type: 'inputText', text: JSON.stringify({ status: 'error', reason: 'unknown_tool' }) }],
          });
        }
        return new Promise(resolve => {
          const callId = String(++nextCall);
          const timer = setTimeout(() => {
            calls.delete(callId);
            resolve(fail());
            cancelled(m.session, callId);
          }, toolTimeoutMs);
          calls.set(callId, { resolve, timer, session: m.session });
          publish({ event: 'tool', callId, params });
        }).then(async result => {
          try {
            const images = (result.contentItems || []).filter(x => x.type === 'inputImage').length;
            const forwarded = await c.forwardToolImages(params, result);
            if (images) publish({ event: 'tool_image', turnId: params.turnId, callId: params.callId, images });
            return forwarded;
          } catch {
            publish({ event: 'failure', fatal: true, message: 'Screenshot delivery failed' });
            await c.interruptForModelSwitch().catch(() => {});
            return fail();
          }
        });
      },
    });
    sessions.set(m.session, c);
    c.on('turnCreated', p => publish({ event: 'started', turnId: p.turnId }));
    c.on('textDelta', p => publish({ event: 'delta', ...p }));
    c.on('message', (text, phase, turnId) => publish({ event: 'message', text, phase, turnId }));
    c.on('done', turn =>
      publish({
        event: 'done',
        turn: { id: turn.id, status: turn.status, error: turn.error ? { message: 'Codex turn failed' } : null },
      })
    );
    c.on('failure', () => publish({ event: 'failure', message: 'Codex process stopped' }));
    if (research) {
      c.on('toolEvidence', item => {
        const source = publicPageReceipt(item);
        if (source) publish({ event: 'research_source', source });
      });
      let webCalls = 0;
      let refused = false;
      c.on('toolActivity', (method, params) => {
        if (refused || method !== 'item/started') return;
        const type = params.item?.type;
        if (type === 'webSearch' && ++webCalls <= 6) return;
        if (['agentMessage', 'reasoning', 'userMessage', 'plan'].includes(type)) return;
        refused = true;
        publish({ event: 'failure', message: 'Research tool boundary or budget exceeded' });
        c.interruptForModelSwitch().catch(() => {});
      });
    }
    if (character) {
      c.on('toolActivity', (method, params) => {
        if (method !== 'item/started') return;
        if (['agentMessage', 'reasoning', 'userMessage', 'plan', 'dynamicToolCall'].includes(params.item?.type)) return;
        publish({ event: 'failure', message: 'Character work requires registered app/memory tools' });
        c.interruptForModelSwitch().catch(() => {});
      });
    }
    try {
      await c.init();
      return { threadId: c.thread, model: c.selectedModel, serviceTier: c.actualServiceTier, authMode: c.authMode };
    } catch (error) {
      if ((research || character) && !(await c.closeConfirmed())) {
        throw Object.assign(Error('Research process stop unconfirmed'), { code: 'research_stop_unconfirmed' });
      }
      if (!research && !character) c.close();
      sessions.delete(m.session);
      throw error;
    }
  }
  const c = sessions.get(m.session);
  if (!c) throw Error('Unknown session');
  if (m.op === 'submit') return c.submit(m.text, { model: c.selectedModel, effort: 'medium', serviceTier: c.serviceTier });
  if (m.op === 'interrupt') {
    cancelCalls(m.session);
    return c.interruptForModelSwitch();
  }
  if (m.op === 'close') {
    cancelCalls(m.session);
    await new Promise(resolve => setImmediate(resolve));
    if (c.runtime.publicResearch || c.runtime.characterLife) {
      await c.interruptForModelSwitch().catch(() => {});
      if (!(await c.closeConfirmed())) throw Error('Research process stop unconfirmed');
      sessions.delete(m.session);
      return { stopped: true };
    }
    c.close();
    sessions.delete(m.session);
    return {};
  }
  throw Error('Unknown operation');
}

const KNOWN_CODES = [
  'chatgpt_login_required',
  'model_unavailable',
  'fast_unavailable',
  'model_mode_mismatch',
  'voice_isolation_unavailable',
  'research_isolation_unavailable',
  'research_stop_unconfirmed',
];

createInterface({ input: process.stdin }).on('line', line => {
  let m;
  try {
    m = JSON.parse(line);
  } catch {
    return;
  }
  Promise.resolve()
    .then(() => handle(m))
    .then(result => {
      if (m.id !== undefined) send({ id: m.id, result: result ?? {} });
    })
    .catch(error => {
      if (m.id !== undefined) {
        send({ id: m.id, error: KNOWN_CODES.includes(error.code) ? error.code : 'codex_request_failed' });
      }
    });
});

process.stdin.on('end', async () => {
  for (const session of sessions.keys()) cancelCalls(session);
  await new Promise(resolve => setImmediate(resolve));
  const stopped = await Promise.all(
    [...sessions.values()].map(c =>
      c.runtime.publicResearch || c.runtime.characterLife ? c.closeConfirmed() : (c.close(), true)
    )
  );
  process.exit(stopped.every(Boolean) ? 0 : 1);
});
