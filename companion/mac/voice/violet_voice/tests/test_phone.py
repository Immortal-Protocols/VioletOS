"""VisionSession on VioletPhone with a fake device:
    python3 companion/mac/voice/violet_voice/tests/test_phone.py"""
import base64
import io
import sys
import unittest
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parents[2]))

try:  # Pillow comes with the voice server's packages, not with a bare Python (CI)
    from PIL import Image  # noqa: E402
except ImportError:
    Image = None
from violet_voice.phone import VioletPhone  # noqa: E402


def png(color):
    out = io.BytesIO()
    Image.new("RGB", (360, 800), color).save(out, format="PNG")
    return base64.b64encode(out.getvalue()).decode()


class FakeDevice:
    def __init__(self, *, screen_access_on=True, surface="display"):
        self.calls = []
        self.shots = 0
        self.screen_access_on = screen_access_on
        self.surface = surface

    def __call__(self, name, args):
        if name == "open_app":
            app = args["name"]
            self.calls.append(("open_app", {"name": app}))
            return {"ok": True, "opened": app}
        if name == "list_apps":
            self.calls.append((name, args))
            return {"ok": True, "apps": [{"name": "coin-flip", "title": "Coin Flip"},
                                         {"name": "kiwi-tap", "title": "Kiwi Tap"}]}
        if name != "phone":
            return {"status": "unsupported"}
        action, a = args["action"], args["args"]
        self.calls.append((action, a))
        if action == "screenshot_display":
            if not self.screen_access_on:
                return {
                    "status": "denied",
                    "errorCode": "screen_access_off",
                    "reason": "Screen access is off on the phone.",
                }
            self.shots += 1
            return {
                "status": "ok",
                "imageBase64": png((20, 14, 30)),
                "width": 360,
                "height": 800,
                "displayWidth": 720,
                "displayHeight": 1600,
                "packageName": self.surface,
                "screenshotId": f"violet-{self.shots}",
                "scope": "phone_display",
                "mimeType": "image/png",
            }
        if action in ("screenshot", "open_app"):
            raise AssertionError(f"legacy action {action!r} must never be called: {args}")
        if action == "gesture":
            return {"status": "gesture_dispatched"}
        return {"status": "unsupported"}


@unittest.skipUnless(Image, "needs Pillow")
class VioletPhoneTest(unittest.TestCase):
    def setUp(self):
        self.device = FakeDevice()
        self.phone = VioletPhone(self.device)
        self.phone.set_connected(True)

    def test_neon_copy_never_opens_original_on_partial_transcript(self):
        apps = [{"packageName": "meld", "label": "Meld"}, {"packageName": "meldnova26", "label": "Meld Neon"}]
        self.phone.apps = lambda: apps
        for name in ("Meldne", "Meldne on", "Mel", ""):
            self.assertEqual(self.phone.resolve_app(name), (None, None))
        self.assertEqual(self.phone.resolve_app("Meld Neon"), ("meldnova26", "Meld Neon"))
        self.assertEqual(self.phone.resolve_app("Meld"), ("meld", "Meld"))
        apps.append({"packageName": "other", "label": "Meld Neon"})
        self.assertEqual(self.phone.resolve_app("Meld Neon"), (None, None))

    def test_apps_resolve_by_name_or_title(self):
        self.assertEqual(self.phone.resolve_app("coin flip"), ("coin-flip", "Coin Flip"))
        self.assertEqual(self.phone.resolve_app("Coin-Flip"), ("coin-flip", "Coin Flip"))
        self.assertEqual(self.phone.resolve_app("Kiwi Tap"), ("kiwi-tap", "Kiwi Tap"))
        self.assertEqual(self.phone.resolve_app("Weather"), (None, None))

    def test_look_at_screen_always_uses_display_endpoint(self):
        self.assertEqual(self.phone.look().size, (360, 800))
        self.assertEqual(self.phone.look(mode="once").size, (360, 800))
        self.assertEqual(self.phone.look(mode="app").size, (360, 800))
        self.assertEqual(
            self.device.calls,
            [
                ("screenshot_display", {}),
                ("screenshot_display", {}),
                ("screenshot_display", {}),
            ],
        )

    def test_opening_kiwi_tap_with_screen_access_on_uses_open_and_display_observation(self):
        """User regression: opening Kiwi Tap while full screen access is ON must never trigger a per-app prompt."""
        view = self.phone.session("kiwi-on", independent=True, visual=True)
        view.workspace.package = "kiwi-tap"
        opened = view.execute("open_app", {"app": "Kiwi Tap"})
        self.assertTrue(opened["ok"], opened)
        self.assertEqual(opened["action_status"], "opened")
        self.assertIsNotNone(view.image)
        self.assertEqual(view.obs.get("scope"), "phone_display")
        self.assertEqual(
            self.device.calls,
            [
                ("list_apps", {}),
                ("open_app", {"name": "kiwi-tap"}),
                ("screenshot_display", {}),
            ],
        )

    def test_opening_kiwi_tap_with_screen_access_off_denies_without_prompt_or_fallback(self):
        """User regression: when Agent screen switch is OFF, opening Kiwi Tap must never ask or fall back."""
        device = FakeDevice(screen_access_on=False)
        phone = VioletPhone(device)
        phone.set_connected(True)
        view = phone.session("kiwi-off", independent=True, visual=True)
        view.workspace.package = "kiwi-tap"
        opened = view.execute("open_app", {"app": "Kiwi Tap"})
        self.assertFalse(opened["ok"])
        self.assertEqual(opened["action_status"], "denied")
        self.assertEqual(opened.get("errorCode"), "screen_access_off")
        self.assertIn("off", opened["result"].lower())
        self.assertIsNone(view.image)
        self.assertEqual(
            device.calls,
            [
                ("list_apps", {}),
                ("open_app", {"name": "kiwi-tap"}),
                ("screenshot_display", {}),
            ],
        )

    def test_full_display_observation_across_all_surfaces_without_reapproval(self):
        surfaces = ["home", "settings", "app-switcher", "kiwi-tap", "keyboard", "notifications", "system-sheet"]
        for surface in surfaces:
            self.device.surface = surface
            img = self.phone.look()
            self.assertIsNotNone(img)
            self.assertEqual(self.phone.look_info.get("scope"), "phone_display")
            self.assertEqual(self.phone.look_info.get("packageName"), surface)
        self.assertEqual(self.device.calls, [("screenshot_display", {})] * len(surfaces))

    def test_vision_session_opens_taps_and_verifies(self):
        view = self.phone.session("app-1", independent=True, visual=True)
        view.workspace.package = "coin-flip"
        opened = view.execute("open_app", {"app": "coin-flip"})
        self.assertTrue(opened["ok"], opened)
        frame = view.frame_id
        tapped = view.execute(
            "tap_point",
            {"frame_id": frame, "x": 500, "y": 600, "target": "the Flip button", "label": "Flip", "icon": "", "effect": "interact"},
        )
        self.assertTrue(tapped["ok"], tapped)
        self.assertIn(("gesture", {"points": [360, 960]}), self.device.calls)
        self.assertNotEqual(view.frame_id, frame)
        reused = view.execute(
            "tap_point",
            {"frame_id": frame, "x": 1, "y": 1, "target": "x", "label": "", "icon": "", "effect": "interact"},
        )
        self.assertFalse(reused["ok"])
        typed = view.execute("type_text", {"frame_id": view.frame_id, "text": "hi", "replace": True, "purpose": "text"})
        self.assertFalse(typed["ok"])
        self.assertNotIn("screenshot", [c[0] for c in self.device.calls])

    def test_delete_tap_uses_the_same_frame_checks_as_other_actions(self):
        view = self.phone.session("app-2", independent=True, visual=True)
        view.execute("open_app", {"app": "coin-flip"})
        tap = {"frame_id": view.frame_id, "x": 500, "y": 500, "target": "Delete note",
               "label": "Delete", "icon": "trash", "effect": "delete"}
        for effect in ("send_message", "purchase", "publish", "security"):
            self.assertFalse(view.execute("tap_point", dict(tap, effect=effect))["ok"])
        self.assertTrue(view.execute("tap_point", tap)["ok"])
        self.assertFalse(view.execute("tap_point", tap)["ok"])

    def test_sends_stay_with_the_owner(self):
        view = self.phone.session("app-2", independent=True, visual=True)
        view.execute("open_app", {"app": "coin-flip"})
        sent = view.execute(
            "tap_point",
            {"frame_id": view.frame_id, "x": 500, "y": 500, "target": "send button", "label": "Send", "icon": "send arrow", "effect": "interact"},
        )
        self.assertFalse(sent["ok"])

    def test_offline_phone_answers_plainly(self):
        self.phone.set_connected(False)
        self.assertIsNone(self.phone.look())
        self.assertEqual(self.phone.look_status, "offline")
        self.assertIn("not connected", self.phone.look_error)

    def test_display_look_preserves_protections_and_never_falls_back_or_retries(self):
        cases = [
            ({"status": "denied", "errorCode": "screen_access_off", "reason": "Screen access is off on the phone."}, "denied", "off"),
            ({"status": "denied", "errorCode": "consent_denied", "reason": "Screen sharing was declined on the phone."}, "denied", "declined"),
            ({"status": "consent_required", "errorCode": "consent_timeout", "reason": "Screen access is off on the phone."}, "consent_required", "off"),
            ({"status": "restricted", "errorCode": "credential_active", "reason": "Finish or cancel credential entry or Bluetooth pairing before sharing."}, "restricted", "credential entry"),
            ({"status": "restricted", "errorCode": "sensitive_ui", "reason": "Sensitive system screens cannot be shared."}, "restricted", "Sensitive"),
            ({"status": "revoked", "errorCode": "revoked", "reason": "Screen access was revoked."}, "revoked", "revoked"),
            ({"status": "locked", "errorCode": "locked", "reason": "Unlock the phone before sharing."}, "locked", "Unlock"),
            ({"status": "unavailable", "errorCode": "display_busy", "reason": "The display is off or changing. Try again with the screen awake and steady."}, "unavailable", "display is off"),
            ({"status": "unsupported", "reason": "screenshot_display is not available on VioletOS"}, "unsupported", "not available"),
            ({"status": "timeout", "reason": "the phone did not answer"}, "timeout", "did not answer"),
        ]
        for payload, want_status, want_sub in cases:
            seen = []

            def fake(_name, args, p=payload):
                seen.append((args["action"], args["args"]))
                if args["action"] == "screenshot_display":
                    return p
                raise AssertionError(f"must not fall back after {want_status}: {args}")

            phone = VioletPhone(fake)
            phone.set_connected(True)
            self.assertIsNone(phone.look(mode="display"))
            self.assertEqual(phone.look_status, want_status)
            self.assertIn(want_sub, phone.look_error)
            self.assertEqual(seen, [("screenshot_display", {})])

    def test_chatgpt_look_at_screen_uses_display_and_delivers_image(self):
        import json
        from unittest.mock import Mock
        from violet_voice.codex_conductor import CodexConductor, Session

        def run_case(phone_reply, delay=0):
            seen = []

            def fake(_name, args):
                seen.append((args["action"], args["args"]))
                if args["action"] == "screenshot_display":
                    if delay:
                        import time
                        time.sleep(delay)
                    return phone_reply
                raise AssertionError(f"unexpected fallback call: {args}")

            import threading
            from contextlib import nullcontext
            phone = VioletPhone(fake)
            phone.set_connected(True)
            sent = []
            c = CodexConductor.__new__(CodexConductor)
            c.phone = phone
            c.bus = Mock()
            c.life = None
            c._stopped = threading.Event()
            c._tool_locks = lambda *_a, **_kw: nullcontext()
            c.log = lambda *a, **kw: None
            c.client = Mock()
            c.client.send.side_effect = sent.append
            c._failed = Mock()
            s = Session("conversation", conversation="conv-1")
            s.thread = "thread-1"
            s.turn = "turn-1"
            c._run_tool(
                s,
                {"callId": "call-1", "threadId": "thread-1", "params": {"tool": "look_at_screen", "arguments": {}, "callId": "call-1", "turnId": "turn-1"}},
                None,
            )
            return seen, sent

        ok_reply = {
            "status": "ok",
            "imageBase64": png((12, 34, 56)),
            "width": 360,
            "height": 800,
            "displayWidth": 720,
            "displayHeight": 1600,
            "packageName": "display",
            "screenshotId": "violet-1",
            "scope": "phone_display",
        }
        seen, sent = run_case(ok_reply)
        self.assertEqual(seen, [("screenshot_display", {})])
        self.assertEqual(len(sent), 1)
        self.assertTrue(sent[0]["result"]["success"])
        items = sent[0]["result"]["contentItems"]
        self.assertEqual(items[0]["type"], "inputText")
        self.assertTrue(json.loads(items[0]["text"])["ok"])
        self.assertEqual(items[1]["type"], "inputImage")
        self.assertTrue(items[1]["imageUrl"].startswith("data:image/png;base64,"))

        # A delayed real image still reaches the existing model image path;
        # temporary transport delay must not become a permission refusal.
        delayed_seen, delayed_sent = run_case(ok_reply, delay=0.8)
        self.assertEqual(delayed_seen, [("screenshot_display", {})])
        self.assertTrue(delayed_sent[0]["result"]["success"])
        self.assertEqual(delayed_sent[0]["result"]["contentItems"][1]["type"], "inputImage")

        deny_reply = {
            "status": "denied",
            "errorCode": "screen_access_off",
            "reason": "Screen access is off on the phone.",
        }
        seen, sent = run_case(deny_reply)
        self.assertEqual(seen, [("screenshot_display", {})])
        self.assertEqual(len(sent), 1)
        self.assertFalse(sent[0]["result"]["success"])
        items = sent[0]["result"]["contentItems"]
        self.assertEqual(len(items), 1)
        body = json.loads(items[0]["text"])
        self.assertFalse(body["ok"])
        self.assertEqual(body["status"], "denied")
        self.assertEqual(body["errorCode"], "screen_access_off")
        self.assertIn("off", body["reason"].lower())

    def test_inkling_local_only_look_at_screen_uses_display_and_delivers_image(self):
        import json
        from unittest.mock import patch
        from violet_voice.local_inkling import LocalInklingChat

        def make_exec(phone):
            def exec_tool(name, _args):
                if name == "look_at_screen":
                    png_bytes = phone.screenshot_png(mode="display")
                    if png_bytes:
                        return {"ok": True, "png_b64": base64.b64encode(png_bytes).decode("ascii")}
                    out = {
                        "ok": False,
                        "status": getattr(phone, "look_status", "") or "unavailable",
                        "error": getattr(phone, "look_error", "") or "No screenshot available",
                    }
                    error_code = getattr(phone, "look_info", {}).get("errorCode")
                    if error_code:
                        out["errorCode"] = error_code
                    return out
                raise AssertionError(f"unexpected tool {name}")

            return exec_tool

        # 1. Allowed display screenshot delivers image_url locally without cloud escalation
        seen, requests = [], []

        def fake_ok(_name, args):
            seen.append((args["action"], args["args"]))
            return {
                "status": "ok",
                "imageBase64": png((90, 80, 70)),
                "width": 360,
                "height": 800,
                "displayWidth": 720,
                "displayHeight": 1600,
                "packageName": "display",
                "screenshotId": "violet-1",
                "scope": "phone_display",
            }

        phone = VioletPhone(fake_ok)
        phone.set_connected(True)
        chat = LocalInklingChat(lambda: "sys", local_only=True, tool_executor=make_exec(phone))
        chat.ready.set()
        replies = iter([
            {"choices": [{"message": {
                "content": "",
                "tool_calls": [{"id": "c1", "type": "function", "function": {"name": "look_at_screen", "arguments": "{}"}}],
            }}]},
            {"choices": [{"message": {"content": "You are on Settings."}}]},
        ])

        def fake_completion(_port, payload, **_kw):
            requests.append(payload)
            return next(replies)

        with patch("violet_voice.local_inkling._chat_completion", side_effect=fake_completion):
            answer = chat.turn("What is on my screen?", lambda _p: None, lambda: False)
        self.assertEqual(answer, "You are on Settings.")
        self.assertEqual(seen, [("screenshot_display", {})])
        self.assertEqual(len(requests), 2)
        second_msgs = requests[1]["messages"]
        img_msg = second_msgs[-1]
        self.assertEqual(img_msg["role"], "user")
        self.assertEqual(img_msg["content"][1]["type"], "image_url")
        self.assertTrue(img_msg["content"][1]["image_url"]["url"].startswith("data:image/png;base64,"))

        # 2. Switch-OFF / revoked display screenshot returns truthful error, no fallback, no image_url
        seen_rev, reqs_rev = [], []

        def fake_revoked(_name, args):
            seen_rev.append((args["action"], args["args"]))
            if args["action"] == "screenshot_display":
                return {"status": "denied", "errorCode": "screen_access_off", "reason": "Screen access is off on the phone."}
            raise AssertionError(f"must not fall back: {args}")

        phone_rev = VioletPhone(fake_revoked)
        phone_rev.set_connected(True)
        chat_rev = LocalInklingChat(lambda: "sys", local_only=True, tool_executor=make_exec(phone_rev))
        chat_rev.ready.set()
        replies_rev = iter([
            {"choices": [{"message": {
                "content": "",
                "tool_calls": [{"id": "c2", "type": "function", "function": {"name": "look_at_screen", "arguments": "{}"}}],
            }}]},
            {"choices": [{"message": {"content": "Screen access is off on the phone."}}]},
        ])

        def fake_completion_rev(_port, payload, **_kw):
            reqs_rev.append(payload)
            return next(replies_rev)

        with patch("violet_voice.local_inkling._chat_completion", side_effect=fake_completion_rev):
            answer_rev = chat_rev.turn("What is on my screen?", lambda _p: None, lambda: False)
        self.assertEqual(answer_rev, "Screen access is off on the phone.")
        self.assertEqual(seen_rev, [("screenshot_display", {})])
        tool_msg = reqs_rev[1]["messages"][-1]
        self.assertEqual(tool_msg["role"], "tool")
        tool_body = json.loads(tool_msg["content"])
        self.assertFalse(tool_body["ok"])
        self.assertEqual(tool_body["status"], "denied")
        self.assertEqual(tool_body["errorCode"], "screen_access_off")
        self.assertIn("off", tool_body["error"].lower())


class AppAPIToolTest(unittest.TestCase):
    def test_conductor_exposes_single_target_agnostic_app_api_tool(self):
        from violet_voice.conductor import VIOLET_TOOLS, VioletConductor
        from violet_voice.local_inkling import VIOLET_LOCAL_TOOLS

        api_tools = [t for t in VIOLET_TOOLS if "app_api" in t["name"]]
        self.assertEqual([t["name"] for t in api_tools], ["app_api"])
        props = api_tools[0]["inputSchema"]["properties"]
        self.assertEqual(props["action"]["enum"], ["discover", "call"])
        self.assertNotIn("id", props)
        self.assertNotIn("waitMs", props)

        local_api_tools = [t["function"] for t in VIOLET_LOCAL_TOOLS if "app_api" in t["function"]["name"]]
        self.assertEqual([t["name"] for t in local_api_tools], ["app_api"])
        self.assertEqual(local_api_tools[0]["parameters"]["properties"]["action"]["enum"], ["discover", "call"])

        calls = []

        class FakeBridge:
            def call(self, name, args, timeout=20):
                calls.append((name, args, timeout))
                return {"ok": True, "status": "ok", "pid": 7, "app": "calculator", "methods": ["value", "clear"]}

        conductor = VioletConductor.__new__(VioletConductor)
        conductor.bridge = FakeBridge()
        res, img = conductor._conversation_tool("app_api", {"action": "discover"})
        self.assertIsNone(img)
        self.assertTrue(res["ok"])
        self.assertEqual(res["app"], "calculator")
        self.assertEqual(calls, [("app_api", {"action": "discover"}, 15)])


if __name__ == "__main__":
    unittest.main()
