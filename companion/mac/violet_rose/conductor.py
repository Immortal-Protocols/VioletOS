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
     'description': 'Publish a Python app built for the phone as a public GitHub repository under the owner\'s account, '
                    'with the topic that lists it in the VioletOS app store; sharing it again pushes its current code. '
                    'Only when the owner asked to share or publish that app.',
     'inputSchema': {'type': 'object', 'properties': {
         'name': {'type': 'string', 'description': "The app's folder name"},
         'description': {'type': 'string', 'description': 'One line for the repository, optional'}},
         'required': ['name'], 'additionalProperties': False}},
]
VIOLET_POLICY = """
Phone tasks here work on the screen the owner sees, one app at a time, by screenshots and touch. Apps on this phone
have their own on-screen keys: there is no typing into fields from outside and no Back button.
You live on the owner's VioletOS phone (a Moto G Pure running VioletOS), and run on their Mac.
Apps for this phone are shared on GitHub as public repositories with the violetos topic: that is the main way you
find apps to install. When the owner asks for an app, or what apps there are, call find_apps first (a few words of what
they want, or empty to see them all). When one fits, name it and install it with build_app: "Install the VioletOS app
from GitHub OWNER/REPO". Only when nothing found fits, or the owner asks you to make one, call build_app with what they
asked for, in their words (say "in Python" when they asked for Python). For a change to an app, call build_app at once.
Then say one short line. The build runs as a task: keep talking with the
owner meanwhile, report it with list_tasks if asked, amend it with update_task, stop it with cancel_task. A build is
done only when its task says installed.
open_app opens an installed app; list_apps lists them with the room left. When an install fails for lack of room,
offer to remove apps the owner no longer wants, and call remove_app only for apps the owner agreed to remove.
When the owner asks to share or publish an app (on GitHub, in the app store), call share_app with its name: that is
publishing the owner asked for, and the result gives the repository's link. Only Python apps can be shared: for another
app, build_app first to convert it to Python, then share_app.
A full-stack app (a feed, chat or scores shared between phones or people) is one build_app request: say it needs a
shared backend. The builder deploys the backend on Chariot and gives its public URL. Its data is shared only when the
build result names that URL; such an app stays Rust, so don't convert it to Python for share_app.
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
    local = None  # local_chat.LocalChat: conversation turns answered on this Mac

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
            reply = lc.turn(text, piece, s.cancelled.is_set)
        except Exception as exc:  # the local model failed: Codex answers instead
            self.bus.emit('warning', message=f'local chat failed: {type(exc).__name__}')
            reply = None
        if reply is None:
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

    def _policy(self):
        # The instructions for withheld tools go with them: Rose must not offer what this phone cannot do.
        policy = super()._policy()
        for line in (customization.POLICY_LINE, builder_voice.POLICY_LINE, composer.POLICY_LINE):
            policy = policy.replace(line.strip() + '\n', '')
        hidden = ANDROID_ONLY | (set() if self.phone_control else PHONE_CONTROL | {'update_task', 'cancel_task'})
        # One screen here: never two app tasks at once.
        words = sorted(hidden) + ['Never copy on your own', 'two apps'] + ([] if self.phone_control else ['Do not describe a screen', 'phone action'])
        kept = [l for l in policy.split('\n') if not any(w in l for w in words)]
        kept = [l + ' (Sharing an app the owner asked to share, with share_app, is allowed.)' if NO_PUBLISH in l else l
                for l in kept]
        return '\n'.join(kept) + VIOLET_POLICY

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

    def start_build(self, request):
        """A build is one of Rose's tasks: in her feed, listed, amended, stopped and announced like hers."""
        from rose.tasks import Task
        with self._lock:
            running = next((t for t in self.tasks.values() if t.kind == 'build' and t.status == 'running'), None)
        if running is not None:
            # One builder: more for the app being built joins that build.
            self.update_build(running.id, request)
            return running
        with self._lock:
            task = Task(next(self._ids), 'build', request)
            task.detail = 'Starting the build.'
            self.tasks[task.id] = task
        self._publish(task)
        self.bridge.send('build', task=task.id, request=request)
        return task

    def update_build(self, task_id, instruction):
        t = self._build(task_id)
        if t is None or t.status != 'running':
            return bool(t and self.start_build(instruction))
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

    def build_progress(self, task_id, detail):
        t = self._build(task_id)
        if t is not None and t.status == 'running':
            t.detail = str(detail)[:200]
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
