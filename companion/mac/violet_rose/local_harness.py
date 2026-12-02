"""Connect Codex app-server to Rose's existing MLX runtime over loopback."""
from __future__ import annotations

import base64
import concurrent.futures
import hmac
import io
import itertools
import json
import os
import queue
import re
import secrets
import subprocess
import threading
import time
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer

MODEL = "violet-local"
IMAGE_MARKER = "<|vision_start|><|image_pad|><|vision_end|>"
LIMIT = 32 * 1024 * 1024


def provider_args(url):
    options = {
        "model_provider": "violet_local",
        "model": MODEL,
        "model_context_window": 65536,
        "model_providers.violet_local.name": "Violet local model",
        "model_providers.violet_local.base_url": url,
        "model_providers.violet_local.wire_api": "responses",
        "model_providers.violet_local.env_key": "VIOLET_LOCAL_TOKEN",
        "model_providers.violet_local.supports_websockets": False,
        "web_search": "disabled",
        "features.hooks": False,
        "features.apps": False,
        "features.plugins": False,
        "project_doc_max_bytes": 0,
        "cli_auth_credentials_store": "ephemeral",
    }
    # A local provider deliberately has neither ChatGPT credentials nor an
    # OpenAI base URL. Codex reads the one-time loopback key from its env.
    return [arg for key, value in options.items() for arg in ("-c", f"{key}={json.dumps(value)}")]


def call_name(item):
    return item["namespace"] + "__" + item["name"] if item.get("namespace") else item["name"]


def tools_for_template(tools):
    definitions = {}

    def add(items, namespace=None):
        for item in items:
            if item["type"] == "namespace":
                add(item["tools"], item["name"])
                continue
            if item["type"] not in ("function", "custom"):
                continue
            alias = namespace + "__" + item["name"] if namespace else item["name"]
            if alias in definitions:
                raise ValueError("Duplicate tool name")
            function = {"name": alias, "description": item.get("description", ""),
                        "parameters": item.get("parameters") or {"type": "object", "properties": {}}}
            if item["type"] == "custom":
                function["parameters"] = {"type": "object", "required": ["input"], "properties": {
                    "input": {"type": "string", "description": "Exact freeform input"}}}
            definitions[alias] = (item["name"], namespace, item["type"], function)

    add(tools)
    return definitions


def prompt_messages(body):
    messages, images = [], []

    def content(parts):
        if isinstance(parts, str):
            return parts
        result = []
        for part in parts or ():
            if part["type"] in ("input_text", "output_text", "text"):
                result.append({"type": "text", "text": part["text"]})
            elif part["type"] == "input_image":
                url = part["image_url"]
                if not re.match(r"^data:image/(?:png|jpeg|webp);base64,", url):
                    raise ValueError("Local model only accepts inline images")
                images.append(base64.b64decode(url.split(",", 1)[1], validate=True))
                result.append({"type": "image"})
        return result if any(part["type"] == "image" for part in result) else "\n".join(
            part["text"] for part in result)

    if body.get("instructions"):
        messages.append({"role": "system", "content": body["instructions"]})
    source = body.get("input", [])
    if isinstance(source, str):
        source = [{"role": "user", "content": source}]
    for item in source:
        kind = item.get("type", "message")
        if kind == "message":
            role = "system" if item["role"] == "developer" else item["role"]
            messages.append({"role": role, "content": content(item["content"])})
        elif kind in ("function_call", "custom_tool_call"):
            if not messages or messages[-1]["role"] != "assistant":
                messages.append({"role": "assistant", "content": ""})
            arguments = ({"input": item["input"]} if kind == "custom_tool_call"
                         else json.loads(item["arguments"]))
            messages[-1].setdefault("tool_calls", []).append(
                {"type": "function", "id": item["call_id"],
                 "function": {"name": call_name(item), "arguments": arguments}})
        elif kind in ("function_call_output", "custom_tool_call_output"):
            messages.append({"role": "tool", "tool_call_id": item["call_id"], "content": content(item["output"])})
    if not messages:
        raise ValueError("No model input")
    # Qwen accepts one opening system message. Later developer messages are
    # formatted as labeled user messages so the template keeps their text.
    opening = []
    while messages and messages[0]["role"] == "system":
        opening.append(messages.pop(0)["content"])
    if opening:
        messages.insert(0, {"role": "system", "content": "\n\n".join(opening)})
    for message in messages[1:]:
        if message["role"] == "system":
            message["role"] = "user"
            message["content"] = "Developer instructions:\n" + message["content"]
    return messages, images


def tool_arguments(raw, definition):
    properties = definition["parameters"].get("properties", {})
    result = {}
    for key, value in raw.items():
        expected = properties.get(key, {}).get("type")
        if expected in (None, "string"):
            result[key] = value
        else:
            result[key] = json.loads(value)
    return result


class LocalProvider:
    def __init__(self, runtime, brain):
        self.runtime, self.brain = runtime, brain
        self.token = secrets.token_urlsafe(32)
        provider = self

        class Handler(BaseHTTPRequestHandler):
            def log_message(self, *args):
                pass

            def do_POST(self):
                if self.path not in ("/responses", "/responses/compact"):
                    return self.send_error(404)
                if not hmac.compare_digest(self.headers.get("Authorization", ""), "Bearer " + provider.token):
                    return self.send_error(401)
                try:
                    size = int(self.headers["Content-Length"])
                    if size <= 0 or size > LIMIT:
                        return self.send_error(413)
                    body = json.loads(self.rfile.read(size))
                    if body.get("model") != MODEL or body.get("previous_response_id"):
                        return self.send_error(400)
                    if self.path.endswith("/compact"):
                        return self.send_error(501, "Start a new conversation when the local context fills")
                    provider.respond(self, body)
                except (BrokenPipeError, ConnectionResetError):
                    pass
                except Exception as exc:
                    print(f"[violet] local provider: {type(exc).__name__}: {exc}", flush=True)
                    self.close_connection = True

        self.server = ThreadingHTTPServer(("127.0.0.1", 0), Handler)
        self.url = f"http://127.0.0.1:{self.server.server_port}"
        threading.Thread(target=self.server.serve_forever, name="violet-local-provider", daemon=True).start()

    def close(self):
        self.server.shutdown()
        self.server.server_close()

    def respond(self, handler, body):
        from PIL import Image
        from rose.brain import Sampling, SpeechSplitter, parse_tool_calls
        from rose.runtime import TALK

        messages, image_bytes = prompt_messages(body)
        defs = tools_for_template(body.get("tools", []))
        response_id = "resp_" + secrets.token_hex(12)
        created = int(time.time())
        output, serial = [], itertools.count()
        pieces = queue.Queue()
        cancelled = threading.Event()
        finish = object()
        brain = self.brain

        def generate():
            try:
                template_tools = [{"type": "function", "function": value[3]} for value in defs.values()]
                prompt = brain.tok.apply_chat_template(
                    messages, tools=template_tools or None, chat_template=brain.template,
                    tokenize=False, add_generation_prompt=True, enable_thinking=False)
                segments = prompt.split(IMAGE_MARKER) if image_bytes else [prompt]
                if len(segments) != len(image_bytes) + 1:
                    raise ValueError("Image placeholders do not match local inputs")
                sequence = brain.sequence("codex-local")
                for index, text in enumerate(segments):
                    if cancelled.is_set():
                        return
                    if index:
                        with Image.open(io.BytesIO(image_bytes[index - 1])) as image:
                            yield from sequence.append_image(image)
                    if text:
                        yield from sequence.append_text(text)
                tokens, sent = [], ""
                for token in sequence.generate(Sampling(temperature=0.35, max_tokens=4096), cancel=cancelled.is_set):
                    if token in brain.eos:
                        break
                    tokens.append(token)
                    text = brain.decode(tokens)
                    if not text.endswith("\ufffd") and text.startswith(sent):
                        pieces.put(text[len(sent):])
                        sent = text
                    yield None
                pieces.put((len(sequence.tokens) - len(tokens), len(tokens)))
            except Exception as exc:
                pieces.put(exc)
            finally:
                pieces.put(finish)

        handler.send_response(200)
        handler.send_header("Content-Type", "text/event-stream")
        handler.send_header("Cache-Control", "no-store")
        handler.end_headers()

        def emit(kind, **data):
            event = {"type": kind, "sequence_number": next(serial), **data}
            handler.wfile.write(("event: " + kind + "\ndata: " + json.dumps(event) + "\n\n").encode())
            handler.wfile.flush()

        def response(status, usage=None):
            return {"id": response_id, "object": "response", "model": MODEL, "created_at": created,
                    "status": status, "output": output, "usage": usage, "error": None}

        emit("response.created", response=response("in_progress"))
        self.runtime.submit(generate, priority=TALK, name="codex-local")
        splitter, text_item, usage = SpeechSplitter(), None, None
        try:
            while (piece := pieces.get(timeout=180)) is not finish:
                if isinstance(piece, Exception):
                    raise piece
                if isinstance(piece, tuple):
                    in_tokens, out_tokens = piece
                    usage = {"input_tokens": in_tokens, "output_tokens": out_tokens, "total_tokens": in_tokens + out_tokens,
                             "input_tokens_details": {"cached_tokens": 0}, "output_tokens_details": {"reasoning_tokens": 0}}
                    continue
                delta = splitter.feed(piece)
                if not delta:
                    continue
                if text_item is None:
                    text_item = {"id": "msg_" + secrets.token_hex(12), "type": "message", "role": "assistant",
                                 "status": "in_progress", "content": [{"type": "output_text", "text": "", "annotations": []}]}
                    output.append(text_item)
                    emit("response.output_item.added", output_index=0, item=text_item)
                    emit("response.content_part.added", item_id=text_item["id"], output_index=0, content_index=0,
                         part=text_item["content"][0])
                text_item["content"][0]["text"] += delta
                emit("response.output_text.delta", item_id=text_item["id"], output_index=0, content_index=0, delta=delta)

            calls = [call for call in parse_tool_calls(splitter.calls_text) if call.name in defs]
            if text_item is not None:
                text_item.update(status="completed", phase="commentary" if calls else "final_answer")
                emit("response.output_item.done", output_index=0, item=text_item)
            for call in calls:
                name, namespace, kind, definition = defs[call.name]
                args = tool_arguments(call.arguments, definition)
                item = {"id": "fc_" + secrets.token_hex(12), "call_id": "call_" + secrets.token_hex(12),
                        "name": name, "status": "completed"}
                if namespace:
                    item["namespace"] = namespace
                if kind == "custom":
                    item.update(type="custom_tool_call", input=args.get("input", ""))
                else:
                    item.update(type="function_call", arguments=json.dumps(args))
                index = len(output)
                output.append(item)
                emit("response.output_item.added", output_index=index, item=item)
                emit("response.output_item.done", output_index=index, item=item)
            emit("response.completed", response=response("completed", usage))
        except (BrokenPipeError, ConnectionResetError):
            pass
        except Exception as exc:
            print(f"[violet] local generation failed: {type(exc).__name__}: {exc}", flush=True)
            emit("response.failed", response={**response("failed"), "error": {
                "code": "local_model_failed", "message": "Local model generation failed. See rose.log."}})
        finally:
            cancelled.set()


class LocalCodexClient:
    """The subset of the Rose bridge used by local, permission-scoped sessions."""
    def __init__(self, on_event):
        self.event = on_event
        self.provider = None
        self.proc = None
        self.ids = itertools.count(1)
        self.pending, self.sessions, self.threads, self.turns = {}, {}, {}, {}
        self.lock = threading.RLock()

    def start(self, provider):
        self.provider = provider
        binary = os.environ["VIOLET_CODEX_BIN"]
        self.proc = subprocess.Popen([binary, "app-server", *provider_args(provider.url),
                                      "-c", "features.shell_tool=false", "-c", "features.multi_agent=false",
                                     "-c", 'default_permissions="violet_local_voice"',
                                     "-c", 'permissions.violet_local_voice={ filesystem={ ":root"="deny", ":minimal"="read" }, network={ enabled=false } }'],
                                     env={**os.environ, "VIOLET_LOCAL_TOKEN": provider.token}, stdin=subprocess.PIPE,
                                     stdout=subprocess.PIPE, text=True, encoding="utf-8", bufsize=1)
        threading.Thread(target=self.read, name="violet-local-codex", daemon=True).start()
        self.rpc("initialize", {"clientInfo": {"name": "violet-local", "version": "1.0"},
                                "capabilities": {"experimentalApi": True}})
        self.write({"method": "initialized"})

    def write(self, message):
        with self.lock:
            self.proc.stdin.write(json.dumps(message) + "\n")
            self.proc.stdin.flush()

    def rpc(self, method, params, _timeout=45):
        with self.lock:
            ident = next(self.ids)
            future = self.pending[ident] = concurrent.futures.Future()
        try:
            self.write({"id": ident, "method": method, "params": params})
            return future.result(timeout=_timeout)
        finally:
            with self.lock:
                self.pending.pop(ident, None)

    def read(self):
        try:
            for line in self.proc.stdout:
                message = json.loads(line)
                ident, method = message.get("id"), message.get("method")
                if ident is not None and method is None:
                    with self.lock:
                        future = self.pending.pop(ident, None)
                    if future is not None:
                        if "error" in message:
                            future.set_exception(RuntimeError(message["error"]["message"]))
                        else:
                            future.set_result(message.get("result", {}))
                elif method:
                    self.notification(method, ident, message.get("params") or {})
        finally:
            with self.lock:
                for future in self.pending.values():
                    future.set_exception(RuntimeError("Local harness stopped"))
                self.pending.clear()
            self.event({"event": "bridge_failure"})

    def notification(self, method, ident, params):
        thread = params.get("threadId")
        session = self.threads.get(thread)
        if method == "item/tool/call" and session is not None:
            self.event({"event": "tool", "session": session, "threadId": thread, "callId": ident, "params": params})
        elif ident is not None:
            self.write({"id": ident, "error": {"code": -32000, "message": "Approval is unavailable in this session"}})
        elif session is not None:
            common = {"session": session, "threadId": thread}
            if method == "turn/started":
                self.turns[session] = params["turn"]["id"]
                self.event({**common, "event": "started", "turnId": self.turns[session]})
            elif method == "turn/completed":
                self.turns.pop(session, None)
                self.event({**common, "event": "done", "turn": params["turn"]})
            elif method == "item/agentMessage/delta":
                self.event({**params, **common, "event": "delta"})
            elif method == "item/completed" and params.get("item", {}).get("type") == "agentMessage":
                item = params["item"]
                self.event({**common, "event": "message", "text": item["text"],
                            "phase": item.get("phase"), "turnId": params.get("turnId")})

    def request(self, op, session, **params):
        if op == "open":
            result = self.rpc("thread/start", {"cwd": params["cwd"], "model": MODEL, "modelProvider": "violet_local",
                              "approvalPolicy": "never", "permissions": "violet_local_voice", "runtimeWorkspaceRoots": [],
                              "environments": [], "ephemeral": True, "developerInstructions": params["instructions"],
                              "dynamicTools": [{"type": "function", **tool} for tool in params["tools"]]})
            if result.get("activePermissionProfile", {}).get("id") != "violet_local_voice" or result.get("runtimeWorkspaceRoots"):
                raise RuntimeError("Codex did not activate the local voice permission profile")
            thread = result["thread"]["id"]
            self.sessions[session], self.threads[thread] = thread, session
            return {"threadId": thread, "model": MODEL, "authMode": "local"}
        if op == "submit":
            turn = self.rpc("turn/start", {"threadId": self.sessions[session],
                                           "input": [{"type": "text", "text": params["text"]}]})
            return {"turnId": turn["turn"]["id"]}
        if op == "interrupt":
            if session in self.turns:
                self.rpc("turn/interrupt", {"threadId": self.sessions[session], "turnId": self.turns[session]})
            return {}
        if op == "close":
            thread = self.sessions.pop(session, None)
            if thread:
                self.threads.pop(thread, None)
                self.rpc("thread/archive", {"threadId": thread})
            return {}
        raise ValueError(f"Unsupported local harness operation: {op}")

    def send(self, message):
        if message["op"] == "tool_result":
            self.write({"id": message["callId"], "result": message["result"]})

    def close(self):
        if self.proc is not None:
            self.proc.stdin.close()
            try:
                self.proc.wait(timeout=5)
            except subprocess.TimeoutExpired:
                self.proc.kill()
                self.proc.wait()
        if self.provider is not None:
            self.provider.close()
