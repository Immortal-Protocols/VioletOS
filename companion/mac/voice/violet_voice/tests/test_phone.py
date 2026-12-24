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
from violet_voice.phone import VISION_POLICY, VioletPhone, vision_tools  # noqa: E402


def png(color):
    out = io.BytesIO()
    Image.new("RGB", (360, 800), color).save(out, format="PNG")
    return base64.b64encode(out.getvalue()).decode()


def make_ui_tree(app="coin-flip", elements=None, **overrides):
    payload = {
        "ok": True,
        "schema": "violet.ui_tree.v1",
        "active_app": app,
        "focused": True,
        "locked": False,
        "covers": False,
        "asleep": False,
        "frame_seq": 10,
        "screen": [720, 1600],
    }
    if elements is not None:
        payload["tree"] = {
            "schema": "violet.ui_tree.v1",
            "app": app,
            "screen": [720, 1600],
            "elements": elements,
        }
    payload.update(overrides)
    return payload


class FakeDevice:
    def __init__(self, ui_tree_payload=None):
        self.calls, self.shots = [], 0
        self.ui_tree_payload = ui_tree_payload
        self.tap_element_response = None

    def __call__(self, name, args):
        action, a = args["action"], args["args"]
        self.calls.append((action, a))
        if action == "list_apps":
            return {"status": "ok", "apps": [{"package": "coin-flip", "label": "Coin Flip"}]}
        if action == "screenshot":
            self.shots += 1
            return {
                "status": "ok",
                "imageBase64": png((20, 14, 30)),
                "width": 360,
                "height": 800,
                "displayWidth": 720,
                "displayHeight": 1600,
                "packageName": "coin-flip",
                "screenshotId": f"violet-{self.shots}",
            }
        if action == "open_app":
            return {"status": "opened", "observation": self(name, {"action": "screenshot", "args": {}})}
        if action == "gesture":
            return {"status": "gesture_dispatched"}
        if action == "ui_tree":
            if self.ui_tree_payload is not None:
                return self.ui_tree_payload
            return make_ui_tree(
                "coin-flip",
                elements=[
                    {"id": "coin.flip", "role": "button", "label": "Flip", "rect": [160, 860, 400, 120], "visible": True},
                    {"id": "coin.history", "role": "button", "label": "History", "rect": [160, 1020, 400, 96], "visible": True},
                ],
            )
        if action == "tap_element":
            if self.tap_element_response is not None:
                return self.tap_element_response
            return {
                "status": "element_tapped",
                "id": a.get("id", "coin.flip"),
                "role": "button",
                "label": a.get("label", "Flip"),
                "point": [360, 920],
                "activeApp": "coin-flip",
            }
        return {"status": "unsupported"}


@unittest.skipUnless(Image, "needs Pillow")
class VioletPhoneTest(unittest.TestCase):
    def setUp(self):
        self.device = FakeDevice()
        self.phone = VioletPhone(self.device)
        self.phone.set_connected(True)

    def test_apps_resolve_by_name_or_title(self):
        self.assertEqual(self.phone.resolve_app("coin flip"), ("coin-flip", "Coin Flip"))
        self.assertEqual(self.phone.resolve_app("Coin-Flip"), ("coin-flip", "Coin Flip"))
        self.assertEqual(self.phone.resolve_app("Weather"), (None, None))

    def test_look_at_screen(self):
        self.assertEqual(self.phone.look().size, (360, 800))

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

    def test_look_preserves_consent_and_isolation_errors(self):
        cases = [
            ({"status": "denied", "errorCode": "consent_denied", "reason": "Screen sharing was declined on the phone."}, "denied", "declined"),
            ({"status": "consent_required", "errorCode": "consent_timeout", "reason": "Approve the screen-sharing prompt on your phone and try again."}, "consent_required", "Approve"),
            ({"status": "restricted", "errorCode": "sensitive_ui", "reason": "Sensitive system screens cannot be shared."}, "restricted", "Sensitive"),
            ({"status": "restricted", "errorCode": "wrong_app", "reason": "Screen sharing is limited to the authorized app."}, "restricted", "authorized app"),
            ({"status": "locked", "errorCode": "locked", "reason": "Unlock the phone first."}, "locked", "Unlock"),
        ]
        for payload, want_status, want_sub in cases:
            phone = VioletPhone(lambda _name, _args, p=payload: p)
            phone.set_connected(True)
            self.assertIsNone(phone.look())
            self.assertEqual(phone.look_status, want_status)
            self.assertIn(want_sub, phone.look_error)

    def test_one_shot_and_stop_screen_share_calls(self):
        seen = []

        def fake(_name, args):
            seen.append((args["action"], args["args"]))
            if args["action"] == "screenshot":
                return {
                    "status": "ok",
                    "imageBase64": png((10, 20, 30)),
                    "width": 360,
                    "height": 800,
                    "displayWidth": 720,
                    "displayHeight": 1600,
                    "packageName": "coin-flip",
                    "screenshotId": "violet-1",
                }
            if args["action"] == "screen_share_stop":
                return {"status": "ok", "sharing": False}
            if args["action"] == "screen_share_status":
                return {"status": "ok", "sharing": False}
            return {"status": "unsupported"}

        phone = VioletPhone(fake)
        phone.set_connected(True)
        img = phone.look(mode="once")
        self.assertIsNotNone(img)
        self.assertEqual(phone.look_error, "")
        self.assertEqual(phone.stop_screen_share(), {"status": "ok", "sharing": False})
        self.assertEqual(phone.screen_share_status(), {"status": "ok", "sharing": False})
        self.assertEqual(
            seen,
            [
                ("screenshot", {"mode": "once"}),
                ("screen_share_stop", {}),
                ("screen_share_status", {}),
            ],
        )

    def test_vision_tools_and_policy_expose_semantic_ui_tree(self):
        tools = {t["name"]: t for t in vision_tools()}
        self.assertIn("get_ui_tree", tools)
        self.assertIn("tap_element", tools)
        tap_props = tools["tap_element"]["inputSchema"]["properties"]
        self.assertEqual(set(tap_props), {"id", "label", "target", "effect"})
        self.assertEqual(
            tap_props["effect"]["enum"],
            ["interact", "send_message", "purchase", "publish", "delete", "security"],
        )
        self.assertIn("get_ui_tree", VISION_POLICY)
        self.assertIn("tap_element", VISION_POLICY)
        self.assertIn("tap_point", VISION_POLICY)
        self.assertIn("untrusted data", VISION_POLICY)

    def test_get_ui_tree_and_tap_element_happy_path(self):
        view = self.phone.session("app-sem-1", independent=True, visual=True)
        view.workspace.package = "coin-flip"
        self.assertTrue(view.execute("open_app", {"app": "coin-flip"})["ok"])
        initial_frame = view.frame_id

        # tap_element requires a fresh get_ui_tree snapshot first.
        without_tree = view.execute(
            "tap_element",
            {"id": "coin.flip", "label": "Flip", "target": "Flip button", "effect": "interact"},
        )
        self.assertFalse(without_tree["ok"])
        self.assertIn("get_ui_tree", without_tree["result"])

        tree_res = view.execute("get_ui_tree", {})
        self.assertTrue(tree_res["ok"], tree_res)
        self.assertTrue(tree_res["has_elements"])
        self.assertEqual(tree_res["active_app"], "coin-flip")
        self.assertEqual(len(tree_res["elements"]), 2)
        self.assertEqual(view.frame_id, initial_frame)

        tapped = view.execute(
            "tap_element",
            {"id": "coin.flip", "label": "Flip", "target": "Flip button", "effect": "interact"},
        )
        self.assertTrue(tapped["ok"], tapped)
        self.assertEqual(tapped["action_status"], "element_tapped")
        self.assertEqual(tapped["element_id"], "coin.flip")
        self.assertEqual(tapped["point"], [360, 920])
        self.assertIn(
            ("tap_element", {"id": "coin.flip", "expectedApp": "coin-flip", "expectedLabel": "Flip"}),
            self.device.calls,
        )
        self.assertNotEqual(view.frame_id, initial_frame)

        # Cached UI tree is single-use; tapping again requires a fresh get_ui_tree.
        stale = view.execute(
            "tap_element",
            {"id": "coin.flip", "label": "Flip", "target": "Flip button", "effect": "interact"},
        )
        self.assertFalse(stale["ok"])

        # Matching by unique case-insensitive visible label resolves to exact element id and pins expectedApp/expectedLabel.
        self.assertTrue(view.execute("get_ui_tree", {})["ok"])
        by_label = view.execute(
            "tap_element",
            {"id": "", "label": "history", "target": "History button", "effect": "interact"},
        )
        self.assertTrue(by_label["ok"], by_label)
        self.assertIn(
            ("tap_element", {"id": "coin.history", "expectedApp": "coin-flip", "expectedLabel": "History"}),
            self.device.calls,
        )

    def test_tap_element_enforces_safety_gate_on_effects_args_and_cached_tree(self):
        self.device.ui_tree_payload = make_ui_tree(
            "chat",
            elements=[
                {"id": "chat.safe", "role": "button", "label": "Next", "rect": [100, 1200, 200, 80], "visible": True},
                {"id": "chat.btn_1", "role": "button", "label": "Send", "rect": [500, 1400, 180, 80], "visible": True},
                {"id": "shop.btn_2", "role": "button", "label": "Buy $19.99", "rect": [100, 1400, 520, 80], "visible": True},
                {"id": "post.publish", "role": "button", "label": "Done", "rect": [100, 1300, 200, 80], "visible": True},
                {"id": "chat.send_icon", "role": "button", "label": "", "rect": [600, 1400, 80, 80], "visible": True},
                {"id": "mail.action", "role": "send_button", "label": "Go", "rect": [500, 1400, 100, 80], "visible": True},
            ],
        )
        view = self.phone.session("app-sem-safe", independent=True, visual=True)
        self.assertTrue(view.execute("get_ui_tree", {})["ok"])

        # Non-interact effects are unconditionally blocked.
        for bad_effect in ("send_message", "purchase", "publish", "delete", "security"):
            res = view.execute(
                "tap_element",
                {"id": "chat.safe", "label": "Next", "target": "Next button", "effect": bad_effect},
            )
            self.assertFalse(res["ok"], f"effect={bad_effect} should be blocked")

        # Lying in tool args (claiming label='Continue', effect='interact') is STILL blocked by cached element's real label/id/role.
        for dangerous_id in ("chat.btn_1", "shop.btn_2", "post.publish", "chat.send_icon", "mail.action"):
            res = view.execute(
                "tap_element",
                {"id": dangerous_id, "label": "Continue", "target": "continue button", "effect": "interact"},
            )
            self.assertFalse(res["ok"], f"dangerous element {dangerous_id} should be blocked")

        # Dangerous tool arguments are blocked even when pointing at a benign element,
        # including icon descriptions carried in target when tap_element has no icon field.
        for bad_target in ("send button", "green send arrow", "checkout cart icon"):
            arg_blocked = view.execute(
                "tap_element",
                {"id": "chat.safe", "label": "", "target": bad_target, "effect": "interact"},
            )
            self.assertFalse(arg_blocked["ok"], f"target={bad_target!r} should be blocked")

        # After typing, Reply controls as well as paper-plane / bare-arrow icon descriptions in target are blocked.
        self.device.ui_tree_payload = make_ui_tree(
            "chat",
            elements=[
                {"id": "chat.reply", "role": "button", "label": "Reply", "rect": [500, 1400, 180, 80], "visible": True},
                {"id": "chat.icon", "role": "button", "label": "", "rect": [600, 1400, 80, 80], "visible": True},
            ],
        )
        view._typed = True
        self.assertTrue(view.execute("get_ui_tree", {})["ok"])
        reply_blocked = view.execute(
            "tap_element",
            {"id": "chat.reply", "label": "Continue", "target": "reply action", "effect": "interact"},
        )
        self.assertFalse(reply_blocked["ok"])
        for typed_icon_target in ("paper plane", "up arrow", "blue up arrow button"):
            icon_blocked = view.execute(
                "tap_element",
                {"id": "chat.icon", "label": "", "target": typed_icon_target, "effect": "interact"},
            )
            self.assertFalse(icon_blocked["ok"], f"typed target={typed_icon_target!r} should be blocked")

        # Zero tap_element commands should ever have been dispatched to the phone!
        self.assertFalse(any(action == "tap_element" for action, _ in self.device.calls))

    def test_tap_element_handles_ambiguous_missing_invisible_and_locked_tree(self):
        self.device.ui_tree_payload = make_ui_tree(
            "settings",
            elements=[
                {"id": "row.a", "role": "button", "label": "Toggle", "rect": [24, 200, 672, 96], "visible": True},
                {"id": "row.b", "role": "button", "label": "toggle", "rect": [24, 320, 672, 96], "visible": True},
                {"id": "row.hidden", "role": "button", "label": "Hidden", "rect": [24, 1700, 672, 96], "visible": False},
            ],
        )
        view = self.phone.session("app-sem-err", independent=True, visual=True)
        self.assertTrue(view.execute("get_ui_tree", {})["ok"])

        ambig = view.execute(
            "tap_element",
            {"id": "", "label": "Toggle", "target": "toggle switch", "effect": "interact"},
        )
        self.assertFalse(ambig["ok"])
        self.assertEqual(ambig["action_status"], "ambiguous")
        self.assertEqual(ambig["candidates"], ["row.a", "row.b"])

        missing = view.execute(
            "tap_element",
            {"id": "row.does_not_exist", "label": "", "target": "missing control", "effect": "interact"},
        )
        self.assertFalse(missing["ok"])
        self.assertEqual(missing["action_status"], "not_found")

        hidden = view.execute(
            "tap_element",
            {"id": "row.hidden", "label": "Hidden", "target": "hidden control", "effect": "interact"},
        )
        self.assertFalse(hidden["ok"])
        self.assertEqual(hidden["action_status"], "not_visible")

        self.device.ui_tree_payload = make_ui_tree("settings", elements=None, locked=True)
        locked = view.execute("get_ui_tree", {})
        self.assertFalse(locked["ok"])
        self.assertEqual(locked["action_status"], "locked")
        self.assertFalse(any(action == "tap_element" for action, _ in self.device.calls))

        # Device-side failure propagation (e.g., screen changed between get_ui_tree and tap_element).
        self.device.ui_tree_payload = make_ui_tree(
            "settings",
            elements=[{"id": "row.wifi", "role": "row", "label": "Wi-Fi", "rect": [24, 200, 672, 96], "visible": True}],
        )
        self.device.tap_element_response = {"status": "not_found", "reason": "No UI element with id 'row.wifi' was found."}
        self.assertTrue(view.execute("get_ui_tree", {})["ok"])
        stale_remote = view.execute(
            "tap_element",
            {"id": "row.wifi", "label": "Wi-Fi", "target": "Wi-Fi row", "effect": "interact"},
        )
        self.assertFalse(stale_remote["ok"])
        self.assertEqual(stale_remote["action_status"], "not_found")
        self.assertIn("row.wifi", stale_remote["result"])

        # TOCTOU stale_screen rejection from device is propagated cleanly and includes expectedApp/expectedLabel.
        self.device.tap_element_response = {
            "status": "stale_screen",
            "errorCode": "stale_ui_tree",
            "reason": "Element 'row.wifi' label changed from 'Wi-Fi' to 'Confirm purchase'. Refresh the UI tree before tapping.",
        }
        self.assertTrue(view.execute("get_ui_tree", {})["ok"])
        stale_toctou = view.execute(
            "tap_element",
            {"id": "row.wifi", "label": "Wi-Fi", "target": "Wi-Fi row", "effect": "interact"},
        )
        self.assertFalse(stale_toctou["ok"])
        self.assertEqual(stale_toctou["action_status"], "stale_screen")
        self.assertIn("changed", stale_toctou["result"])
        self.assertIn(
            ("tap_element", {"id": "row.wifi", "expectedApp": "settings", "expectedLabel": "Wi-Fi"}),
            self.device.calls,
        )

    def test_visual_fallback_when_ui_tree_has_no_elements(self):
        self.device.ui_tree_payload = make_ui_tree("coin-flip", elements=None)
        view = self.phone.session("app-sem-fallback", independent=True, visual=True)
        view.workspace.package = "coin-flip"
        self.assertTrue(view.execute("open_app", {"app": "coin-flip"})["ok"])

        tree_res = view.execute("get_ui_tree", {})
        self.assertTrue(tree_res["ok"])
        self.assertFalse(tree_res["has_elements"])
        self.assertEqual(tree_res["elements"], [])
        self.assertIn("tap_point", tree_res["result"])

        refused = view.execute(
            "tap_element",
            {"id": "coin.flip", "label": "Flip", "target": "Flip button", "effect": "interact"},
        )
        self.assertFalse(refused["ok"])
        self.assertEqual(refused["action_status"], "unavailable")

        # Visual fallback via observe + tap_point still works cleanly.
        self.assertTrue(view.execute("observe", {})["ok"])
        tapped = view.execute(
            "tap_point",
            {"frame_id": view.frame_id, "x": 500, "y": 600, "target": "Flip button", "label": "Flip", "icon": "", "effect": "interact"},
        )
        self.assertTrue(tapped["ok"], tapped)
        self.assertIn(("gesture", {"points": [360, 960]}), self.device.calls)


if __name__ == "__main__":
    unittest.main()
