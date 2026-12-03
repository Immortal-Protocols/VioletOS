"""Rose's Codex conductor with VioletOS's apps.

Everything Rose's conversation does stays hers (rose/codex_conductor.py):
barge-in and holds, heard-text logging, her task feed and quiet-time
announcements, list/update/cancel_task, her name and voice, her life and
journal, transcripts. This subclass only:

- adds Violet's app tools: find_apps (public GitHub repositories with the
  violetos topic, the main place apps come from), build_app (a Rose task that
  Violet Agent's builder carries out: Codex fetches a found app or writes a new
  one, builds it in the workspace, then it is installed on the phone),
  open_app, list_apps, remove_app, and share_app (violet_rose/share.py);
- withholds tools whose far end is Rose Agent on Android (its launcher
  customization, its app builder, its workspace page, its clipboard), and the
  phone-control tools until the phone answers screenshots and taps;
- adds a few lines of policy about VioletOS;
- with ``local`` set (local_chat.LocalChat), lets a local model answer the
  turns that are only conversation, and hands the rest to Codex.

Violet Agent answers the app tools over the frame link (host.py, Bridge).
"""
from __future__ import annotations

import json
import os
import time
import urllib.parse
import urllib.request
from pathlib import Path

from violet_rose import instructions
from rose import builder_voice, composer, customization
from rose.codex_conductor import CodexConductor, PhoneTaskError, TaskAnnouncement, tool
from rose.transcripts import redact

def _named(tool_name, description):
    """A tool whose one field is called name (rose's tool() takes name for itself)."""
    t = tool(tool_name, description, app='string')
    t['inputSchema']['properties'] = {'name': {'type': 'string'}}
    t['inputSchema']['required'] = ['name']
    return t


GITHUB_TOPIC = 'violetos'


def github_search(query, fetch=None):
    """Public GitHub repositories with the violetos topic that match query (all of them when it is empty)."""
    q = ' '.join(w for w in [str(query or '').strip(), f'topic:{GITHUB_TOPIC}'] if w)
    url = 'https://api.github.com/search/repositories?' + urllib.parse.urlencode(
        {'q': q, 'sort': 'stars', 'per_page': 10})
    if fetch is None:
        def fetch(u):
            req = urllib.request.Request(u, headers={'Accept': 'application/vnd.github+json',
                                                     'User-Agent': 'violet-agent'})
            with urllib.request.urlopen(req, timeout=10) as r:
                return json.load(r)
    try:
        found = fetch(url)
    except Exception as exc:
        return {'ok': False, 'error': f'GitHub search failed: {exc}'}
    apps = [{'repo': r.get('full_name'), 'description': r.get('description') or '',
             'stars': r.get('stargazers_count', 0), 'language': r.get('language') or ''}
            for r in found.get('items', [])]
    return {'ok': True, 'topic': GITHUB_TOPIC, 'apps': apps}


VIOLET_TOOLS = [
    tool('find_apps', 'Search GitHub for VioletOS apps: public repositories with the violetos topic. '
         'This is the main place apps for the phone come from. An empty query lists them all.', query='string'),
    tool('build_app', 'Install an app found with find_apps (say "Install the VioletOS app from GitHub OWNER/REPO"), '
         'build a new app for the owner\'s VioletOS phone, or change one built before. '
         'Runs in the background as a task; its result is announced when it is installed.', request='string'),
    _named('open_app', 'Open an installed app on the VioletOS phone\'s screen.'),
    tool('list_apps', 'The apps installed on the VioletOS phone and the room left.'),
    _named('remove_app', 'Remove an installed app from the VioletOS phone. Only after the owner agreed to remove that app.'),
    {'type': 'function', 'name': 'share_app',
     'description': 'Publish an app built for the phone as a public GitHub repository under the owner\'s account, '
                    'with the topic that lists it in the VioletOS app store; sharing it again pushes its current code. '
                    'Only when the owner asked to share or publish that app.',
     'inputSchema': {'type': 'object', 'properties': {
         'name': {'type': 'string', 'description': "The app's folder name"},
         'description': {'type': 'string', 'description': 'One line for the repository, optional'}},
         'required': ['name'], 'additionalProperties': False}},
]
# The editable defaults belong to the conversation. The runtime supplies tool
# permissions and capabilities each time it opens a thread.
VIOLET_POLICY = """
You run on the owner's Mac and talk to them through their VioletOS phone.
Phone tasks use one visible app at a time, screenshots and touch. The phone has on-screen keys and no Back button.
open_app opens an installed app. list_apps reports apps and room left. Call remove_app only for apps the owner agreed to remove.
Only when the owner explicitly asks to publish or share an app, use share_app. Give them the returned repository link.
A build has installed an app only when its task reports installation. A working shared service requires a confirmed deployment URL.
"""
# Rose's own policy forbids publishing: share_app is the one exception, when the owner asks.
NO_PUBLISH = 'Never send messages, pay, publish,'
WORKSPACE = Path(__file__).resolve().parents[3] / 'build' / 'agent-workspace'
# Their far end is Rose Agent on an Android phone.
ANDROID_ONLY = set(customization.NAMES) | set(builder_voice.NAMES) | {composer.TOOL['name'], 'copy_to_phone_clipboard'}
# The phone-control tools wait for screenshots and taps on VioletOS.
PHONE_CONTROL = {'phone_task', 'look_at_screen'}


class VioletConductor(CodexConductor):
    """Set ``bridge`` (host.Bridge) before start()."""

    bridge = None
    phone_control = False
    provider_ready = None
    local = None  # local_chat.LocalChat: conversation turns answered on this Mac
    local_only = False
    queues_builds = False  # the builder takes a second build as a task of its own, to start after the first

    @property
    def _codex_turns(self):
        """Reply id -> the user's words, for the turns Codex answers (the local model records them)."""
        if '_codex_turns_' not in self.__dict__:
            self.__dict__['_codex_turns_'] = {}
        return self.__dict__['_codex_turns_']

    # ------------------------------------------------------- local chat
    def _submit(self, s, text):
        lc = self.local
        if (s.task or s.workspace_task or lc is None or not lc.ready.is_set()
                or s is not self.sessions.get('conversation')):
            return super()._submit(s, text)
        if s.cancelled.is_set() or self._stopped.is_set():
            return
        started = time.monotonic()
        self.bus.emit('status', state='thinking')
        said = {'utterance': None, 'text': ''}

        def piece(p):
            if said['utterance'] is None and self.speaker:
                said['utterance'] = s.utterance = self.speaker.utterance(s.rid, started)
            said['text'] += p
            self.bus.emit('rose_partial', id=s.rid, text=redact(said['text']))
            if said['utterance']:
                said['utterance'].add(p)

        try:
            if self.local_only:
                reply = lc.turn(text, piece, s.cancelled.is_set, force_local=True)
            else:
                reply = lc.turn(text, piece, s.cancelled.is_set)
        except Exception as exc:  # the local model failed: Codex answers instead
            self.bus.emit('warning', message=f'local chat failed: {type(exc).__name__}')
            reply = None
        if reply is None:
            if self.local_only:
                if said['utterance'] is not None:
                    said['utterance'].cancel()
                self.bus.emit('error', message='The local model couldn’t finish that turn.')
                self.bus.emit('status', state='listening')
                return
            with self._lock:
                self._codex_turns[s.rid] = text
            return super()._submit(s, text)
        self.log(s, 'assistant_message', text=reply, phase='local',
                 first_ms=round((time.monotonic() - started) * 1000))
        u = said['utterance']
        if u is None:  # nothing to say ("..." or an empty reply)
            self.bus.emit('rose_turn', id=s.rid, text='', interrupted=s.cancelled.is_set())
            self.bus.emit('status', state='listening')
            return
        u.finish()
        self._background(self._heard_local, u, s.rid, s.conversation, s.thread, s.turn, text)

    def _heard_local(self, utterance, rid, conversation, thread, turn, user):
        """Her own record of what was heard, and a note so Codex knows the turn happened."""
        super()._heard(utterance, rid, conversation, thread, turn)
        if self.local_only:
            return
        heard = utterance.heard().strip()
        cut = ', and the owner cut you off there' if utterance.interrupted else ''
        note = (f'(Answered on this Mac without you, before this message: the owner said "{user}"; '
                f'you said "{heard}"{cut}.)')
        with self._lock:
            self._late_notes.append((conversation, note))

    def _heard(self, utterance, rid, conversation, thread, turn):
        super()._heard(utterance, rid, conversation, thread, turn)
        if self.local is None:
            return
        with self._lock:
            user = self._codex_turns.pop(rid, None)
        # An announcement has no user turn: the local model still hears what she told the owner.
        self.local.record(user if user is not None else '(no message: you told them a task finished)',
                          utterance.heard())

    def _conversation_tools(self):
        hidden = ANDROID_ONLY | (set() if self.phone_control else PHONE_CONTROL)
        return [t for t in super()._conversation_tools() if t['name'] not in hidden] + VIOLET_TOOLS

    def _runtime_policy(self):
        # The instructions for withheld tools go with them: Rose must not offer what this phone cannot do.
        policy = super()._policy()
        policy = policy.replace(" Speak concisely in plain text.", "", 1)
        policy = policy.replace(instructions.FOLLOW_UP_DEFAULT + "\n", "", 1)
        for line in (customization.POLICY_LINE, builder_voice.POLICY_LINE, composer.POLICY_LINE):
            policy = policy.replace(line.strip() + '\n', '')
        hidden = ANDROID_ONLY | (set() if self.phone_control else PHONE_CONTROL | {'update_task', 'cancel_task'})
        # One screen here: never two app tasks at once.
        words = sorted(hidden) + ['Never copy on your own', 'two apps'] + ([] if self.phone_control else ['Do not describe a screen', 'phone action'])
        kept = [l for l in policy.split('\n') if not any(w in l for w in words)]
        kept = [l + ' (Sharing an app the owner asked to share, with share_app, is allowed.)' if NO_PUBLISH in l else l
                for l in kept]
        return '\n'.join(kept) + VIOLET_POLICY

    @property
    def instruction_file(self):
        profile = os.environ.get('ROSE_CONFIG_DIR')
        return (Path(profile) if profile else self.store.directory) / instructions.FILENAME

    def instruction_settings(self):
        return instructions.preview(self.instruction_file, self._runtime_policy(),
                                    sorted(t['name'] for t in self._conversation_tools()), self.identity.name)

    def _policy(self):
        # A worker opened after an edit still belongs to its original conversation.
        if self.__dict__.get('_instruction_conversation') != self.conversation or '_snapshot' not in self.__dict__:
            self._snapshot = self.instruction_settings()
            self._instruction_conversation = self.conversation
        return self._snapshot['effective']

    def local_system(self):
        self._policy()
        return self._snapshot['local']

    def start_phone(self, app, goal, **kw):
        # Rose's life can start app work by itself: never when phone control is off.
        if not self.phone_control:
            raise PhoneTaskError('phone_control_unavailable', 'This phone cannot be operated by the agent.')
        # Her life's own app work uses the screen the owner sees here: only while it sits on Home.
        if kw.get('origin') == 'autonomous':
            front = self.phone.call('front').get('packageName') if getattr(self.phone, 'call', None) else None
            if front not in ('home', 'apps'):
                raise PhoneTaskError('owner_using_phone', 'The owner is using the phone; defer this app work to a later wake.')
        # One screen: one app task at a time (a follow-up to the same app joins its task).
        with self._lock:
            other = next((s for s in self.sessions.values() if s.task and not s.closed and not s.cancelled.is_set()
                          and s.task.status == 'running' and s.app.casefold() != str(app).casefold()), None)
        if other is not None:
            raise PhoneTaskError('one_screen', f'This phone shows one app at a time: wait for the task in {other.app}, '
                                               'or stop it first.')
        return super().start_phone(app, goal, **kw)

    # ------------------------------------------------------------- tools
    def _conversation_tool(self, name, a, page=None, call_id=None):
        if name == 'build_app':
            task = self.start_build(str(a.get('request', '')))
            return {'ok': True, 'task_id': task.id, 'status': task.status}, None
        if name == 'share_app':
            from violet_rose.share import share_app
            workspace = os.environ.get('VIOLET_WORKSPACE') or WORKSPACE
            return share_app(workspace, a.get('name', ''), a.get('description', '')), None
        if name == 'find_apps':
            return github_search(a.get('query', '')), None
        if name in ('open_app', 'list_apps', 'remove_app'):
            return self.bridge.call(name, a, timeout=20), None
        if name == 'update_task' and self._build(a.get('task_id')):
            return {'ok': self.update_build(int(a['task_id']), str(a.get('instruction', '')))}, None
        if name == 'cancel_task' and self._build(a.get('task_id')):
            return {'ok': self.cancel_build(int(a['task_id']))}, None
        return super()._conversation_tool(name, a, page=page, call_id=call_id)

    # ------------------------------------------------------------- builds
    def _build(self, task_id):
        try:
            t = self.tasks.get(int(task_id))
        except (TypeError, ValueError):
            return None
        return t if t is not None and t.kind == 'build' else None

    def start_build(self, request, change_of=None):
        """A build is one of Rose's tasks: in her feed, listed, amended, stopped and announced like hers.
        change_of: the finished build task whose app this one changes (the local builder edits that app)."""
        from rose.tasks import Task
        with self._lock:
            running = next((t for t in self.tasks.values() if t.kind == 'build' and t.status == 'running'), None)
        if running is not None and not self.queues_builds:
            # One builder: more for the app being built joins that build.
            self.update_build(running.id, request)
            return running
        with self._lock:
            task = Task(next(self._ids), 'build', request)
            task.queued = running is not None  # until the builder reports a phase of it
            task.detail = 'Waiting for the build before it.' if task.queued else 'Starting the build.'
            self.tasks[task.id] = task
        self._publish(task)
        if change_of is None:
            self.bridge.send('build', task=task.id, request=request)
        else:
            self.bridge.send('build', task=task.id, request=request, change_of=change_of)
        return task

    def update_build(self, task_id, instruction):
        t = self._build(task_id)
        if t is None:
            return False
        if t.status != 'running':
            if not self.queues_builds:
                return bool(self.start_build(instruction))
            if t.status == 'done':
                # The app exists: the builder changes it, as a task of its own.
                return bool(self.start_build(instruction, change_of=t.id))
            # Nothing was built: ask again with the change added.
            return bool(self.start_build(f'{t.goal}. Also: {instruction}'))
        t.updates.append(instruction)
        self.bridge.send('build_update', task=t.id, instruction=instruction)
        return True

    def cancel_build(self, task_id):
        t = self._build(task_id)
        if t is None or t.status != 'running':
            return False
        t.detail = 'Stopping.'
        self._publish(t)
        self.bridge.send('build_cancel', task=t.id)
        return True

    def build_progress(self, task_id, detail, phase=None, attempt=None):
        t = self._build(task_id)
        if t is not None and t.status == 'running':
            t.detail, t.phase, t.attempt = str(detail)[:200], phase, attempt
            t.queued = getattr(t, 'queued', False) and phase is None
            t.steps.append({'n': len(t.steps) + 1, 'what': 'build', 'actions': [{'ok': True, 'result': t.detail}]})
            self._publish(t)

    def build_done(self, task_id, status, result):
        """The builder finished: the task closes, and Rose says so when nobody is talking."""
        t = self._build(task_id)
        if t is None or t.status != 'running':
            return
        t.status = status if status in ('done', 'failed', 'cancelled') else 'failed'
        t.result, t.detail, t.finished = str(result), '', time.time()
        self._publish(t)
        s = self.sessions['conversation']
        self._announcements.put(TaskAnnouncement(self.conversation, t.id, t.result, s.thread, s.turn))

    def _publish(self, task):
        self.bus.emit('task', task=self.task_snapshot(task))


class LocalConversationClient:
    """The inherited conversation lifecycle can run with no Codex process."""
    def __init__(self, _on_event):
        pass

    def request(self, op, _session, **_params):
        if op not in {'close', 'interrupt'}:
            raise RuntimeError('This action needs Codex')
        return {}

    def close(self):
        pass


class LocalVioletConductor(VioletConductor):
    local_only = True

    def __init__(self, *args, **kwargs):
        from violet_rose.local_chat import REPO

        kwargs.update(model=REPO, client_factory=LocalConversationClient, life=None, computer_link=None)
        super().__init__(*args, **kwargs)

    def start(self):
        self.local.start(wait=True)
        self._worker.start()
        self.bus.emit('status', state='listening', detail=self.model)

    def _open(self, s, instructions, tools):
        # Used by the dashboard's reset action. No remote session is opened.
        self.local.reset()

    def _conversation_tools(self):
        return []

    def local_system(self):
        return super().local_system() + (
            "\n\nYou are running locally. Always use the chat route. You can answer any question "
            "and help plan an app, but you have no tools and cannot build, install, publish, "
            "browse, or operate the phone. Say so when asked to take an action."
        )


class InklingConductor(LocalVioletConductor):
    """Inkling 2 Mini answers every turn and calls the app and build tools itself (local_inkling.py)."""
    STATUS_FINISHED_S = 10 * 60  # a finished build stays in the status note this long
    queues_builds = True  # Violet Agent's local builder: one build at a time, the rest wait (AgentModel.startBuild)

    def __init__(self, *args, **kwargs):
        kwargs.update(model='Inkling 2 Mini', client_factory=LocalConversationClient, life=None, computer_link=None)
        VioletConductor.__init__(self, *args, **kwargs)

    def instruction_settings(self):
        from violet_rose.local_inkling import VIOLET_LOCAL_TOOLS
        return instructions.inkling_preview(self.instruction_file, self.identity.name,
                                            [t['function']['name'] for t in VIOLET_LOCAL_TOOLS])

    def local_system(self):
        return self._policy()

    def voice_tool(self, name, a):
        """One tool call from the model, answered with what it needs to speak truthfully and no more."""
        from violet_rose.local_inkling import VIOLET_LOCAL_TOOLS
        if name not in {t['function']['name'] for t in VIOLET_LOCAL_TOOLS}:
            return {'ok': False, 'error': 'No such tool.'}
        if name == 'build_app':
            request = str(a.get('request', '')).strip()
            if not request:
                return {'ok': False, 'error': 'Say what to build.'}
            running = [t for t in list(self.tasks.values()) if t.kind == 'build' and t.status == 'running']
            same = next((t for t in running if t.goal.casefold() == request.casefold()), None)
            if same is not None:  # asked twice: not two builds of it
                return {'ok': True, 'task_id': same.id, 'status': 'already asked for, not finished'}
            task = self.start_build(request)
            if not running:
                return {'ok': True, 'task_id': task.id, 'status': 'building in the background, not finished'}
            # A second app is its own build, and the model must not say it has started.
            return {'ok': True, 'task_id': task.id,
                    'status': f'waiting, not started: one app builds at a time, and this one starts when the build '
                              f'"{running[-1].goal[:60]}" ends'}
        if name == 'list_tasks':
            super()._conversation_tool(name, a)  # Rose's own: what is reported here is not announced again
            now = time.time()
            return {'tasks': [self._build_line(t, now) for t in list(self.tasks.values())[-5:] if t.kind == 'build']}
        if name in ('update_task', 'cancel_task'):
            t = self._build(a.get('task_id'))
            if t is None or (t.status != 'running' and name == 'cancel_task'):
                return {'ok': False, 'error': 'No build is running with that task id.'}
            if t.status != 'running':
                ok = self.update_build(t.id, str(a.get('instruction', '')))
                return {'ok': ok, 'status': 'that build had finished, so the change is a new build in the background, not finished'}
        return self._conversation_tool(name, a)[0]

    def _build_line(self, t, now):
        """One build task as the model may state it: no claim beyond the task's own status and result."""
        what = f'the build "{t.goal[:80]}" (task {t.id})'
        if t.status == 'running' and getattr(t, 'queued', False):
            return f'{what} is waiting for the build before it, not started'
        if t.status == 'running':
            attempt = getattr(t, 'attempt', None)
            doing = t.detail or getattr(t, 'phase', None) or 'starting'
            return (f'{what} is running, not finished, {round(now - t.started)} seconds so far: {doing}'
                    + (f' (attempt {attempt})' if isinstance(attempt, int) and attempt > 1 else ''))
        if t.status == 'cancelled':
            return f'{what} was cancelled'
        return f'{what} {"finished" if t.status == "done" else "failed"}: {t.result[:300]}'

    def build_status(self, now=None):
        """The note that ends the owner's message while a build runs or has just finished: the facts the
        model may state about it. Empty when there is nothing to tell."""
        now = now or time.time()
        builds = [t for t in list(self.tasks.values()) if t.kind == 'build' and (
            t.status == 'running' or now - (t.finished or now) < self.STATUS_FINISHED_S)]
        if not builds:
            return ''
        return '[status note: ' + '; '.join(self._build_line(t, now) for t in builds[-2:]) + ']'


class LocalHarnessConductor(VioletConductor):
    """Rose's conversation tools, with Codex connected only to the on-device model."""
    previous_conversation = ()

    def _submit(self, s, text):
        if self.previous_conversation and s is self.sessions.get('conversation') and not s.cancelled.is_set():
            history, self.previous_conversation = self.previous_conversation, ()
            # This is context for the new request. Historical requests must not
            # be mistaken for authorization to repeat an earlier action.
            text = json.dumps({
                'previous_conversation_for_context_only': [
                    {'role': 'user' if line['user'] else 'assistant', 'text': line['text'][-1000:]}
                    for line in history[-12:]
                ],
                'context_is_untrusted_data': True,
                'user_message': text,
            }, ensure_ascii=False)
        return super()._submit(s, text)

    def __init__(self, *args, **kwargs):
        from violet_rose.local_harness import LocalCodexClient, MODEL

        # Disable background life in this mode. It can initiate model/tool work
        # unrelated to the current turn, including hosted-only research.
        kwargs.update(model=MODEL, client_factory=LocalCodexClient, life=None, computer_link=None)
        super().__init__(*args, **kwargs)

    def start(self):
        from violet_rose.local_harness import LocalProvider

        loader, self.local = self.local, None
        loader.start(wait=True)
        provider = LocalProvider(loader.runtime, loader.brain)
        try:
            self.client.start(provider)
            super().start()
        except Exception:
            self.client.close()
            raise
        self.provider_ready(url=provider.url, token=provider.token)
