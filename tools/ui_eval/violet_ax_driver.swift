// Zero-dependency macOS AXUIElement driver for Non-Fragile Human-UI Eval Harness.
// Compile: swiftc -O violet_ax_driver.swift -o violet-ax-driver
// Supports one-shot subcommands and persistent NDJSON `daemon` mode (<2ms/query).
import AppKit
import ApplicationServices
import CoreGraphics
import Foundation

// MARK: - JSON Helpers

func jsonEncode(_ obj: Any) -> String {
    guard let data = try? JSONSerialization.data(withJSONObject: obj, options: [.sortedKeys]),
          let str = String(data: data, encoding: .utf8) else {
        return "{\"ok\":false,\"error\":\"json_encode_failed\"}"
    }
    return str
}

func emit(_ obj: Any) {
    print(jsonEncode(obj))
    fflush(stdout)
}

func fail(_ code: String, _ message: String, extra: [String: Any] = [:]) -> [String: Any] {
    var d: [String: Any] = ["ok": false, "error": code, "message": message]
    for (k, v) in extra { d[k] = v }
    return d
}

// MARK: - AX Helpers

func axCopyAttr(_ el: AXUIElement, _ attr: String) -> AnyObject? {
    var value: AnyObject?
    let err = AXUIElementCopyAttributeValue(el, attr as CFString, &value)
    return err == .success ? value : nil
}

func axString(_ el: AXUIElement, _ attr: String) -> String? {
    guard let v = axCopyAttr(el, attr) else { return nil }
    if let s = v as? String { return s }
    if let n = v as? NSNumber { return n.stringValue }
    return nil
}

func axBool(_ el: AXUIElement, _ attr: String) -> Bool? {
    guard let v = axCopyAttr(el, attr) else { return nil }
    if let b = v as? Bool { return b }
    if let n = v as? NSNumber { return n.boolValue }
    return nil
}

func axFrame(_ el: AXUIElement) -> CGRect? {
    var posVal: AnyObject?
    var sizeVal: AnyObject?
    guard AXUIElementCopyAttributeValue(el, kAXPositionAttribute as CFString, &posVal) == .success,
          AXUIElementCopyAttributeValue(el, kAXSizeAttribute as CFString, &sizeVal) == .success,
          let pv = posVal, let sv = sizeVal,
          CFGetTypeID(pv) == AXValueGetTypeID(),
          CFGetTypeID(sv) == AXValueGetTypeID() else {
        return nil
    }
    var pt = CGPoint.zero
    var sz = CGSize.zero
    guard AXValueGetValue(pv as! AXValue, .cgPoint, &pt),
          AXValueGetValue(sv as! AXValue, .cgSize, &sz) else {
        return nil
    }
    return CGRect(origin: pt, size: sz)
}

func axChildren(_ el: AXUIElement) -> [AXUIElement] {
    var out: [AXUIElement] = []
    if let kids = axCopyAttr(el, kAXChildrenAttribute) as? [AXUIElement] {
        out.append(contentsOf: kids)
    }
    if let sheets = axCopyAttr(el, "AXSheets") as? [AXUIElement] {
        for s in sheets where !out.contains(where: { CFEqual($0, s) }) {
            out.append(s)
        }
    }
    return out
}

func axActions(_ el: AXUIElement) -> [String] {
    var names: CFArray?
    guard AXUIElementCopyActionNames(el, &names) == .success,
          let arr = names as? [String] else {
        return []
    }
    return arr
}

func frameDict(_ r: CGRect?) -> Any {
    guard let r else { return NSNull() }
    return ["x": round(r.origin.x * 10) / 10,
            "y": round(r.origin.y * 10) / 10,
            "w": round(r.size.width * 10) / 10,
            "h": round(r.size.height * 10) / 10]
}

func elementSummary(_ el: AXUIElement) -> [String: Any] {
    var d: [String: Any] = [
        "role": axString(el, kAXRoleAttribute) ?? "",
        "subrole": axString(el, kAXSubroleAttribute) ?? "",
        "identifier": axString(el, kAXIdentifierAttribute) ?? "",
        "title": axString(el, kAXTitleAttribute) ?? "",
        "description": axString(el, kAXDescriptionAttribute) ?? "",
        "value": axString(el, kAXValueAttribute) ?? "",
        "enabled": axBool(el, kAXEnabledAttribute) ?? true,
        "focused": axBool(el, kAXFocusedAttribute) ?? false,
        "actions": axActions(el),
        "frame": frameDict(axFrame(el)),
    ]
    if let help = axString(el, kAXHelpAttribute), !help.isEmpty {
        d["help"] = help
    }
    return d
}

func collectText(_ el: AXUIElement, maxDepth: Int = 8) -> [String] {
    var texts: [String] = []
    func walk(_ node: AXUIElement, _ depth: Int) {
        if depth > maxDepth { return }
        if let v = axString(node, kAXValueAttribute), !v.isEmpty { texts.append(v) }
        else if let t = axString(node, kAXTitleAttribute), !t.isEmpty { texts.append(t) }
        for child in axChildren(node) { walk(child, depth + 1) }
    }
    walk(el, 0)
    return texts
}

// MARK: - App Resolution

func resolveApp(pid: Int32?, bundleId: String?, name: String?) -> (pid: Int32, app: AXUIElement)? {
    let resolvedPid: Int32?
    if let p = pid, p > 0 {
        resolvedPid = p
    } else if let b = bundleId, !b.isEmpty {
        resolvedPid = NSRunningApplication.runningApplications(withBundleIdentifier: b).first?.processIdentifier
    } else if let n = name, !n.isEmpty {
        resolvedPid = NSWorkspace.shared.runningApplications.first {
            ($0.localizedName ?? "").caseInsensitiveCompare(n) == .orderedSame
        }?.processIdentifier
    } else {
        resolvedPid = nil
    }
    guard let rp = resolvedPid else { return nil }
    let app = AXUIElementCreateApplication(rp)
    AXUIElementSetMessagingTimeout(app, 2.0)
    return (rp, app)
}

func appWindows(_ app: AXUIElement) -> [AXUIElement] {
    var wins: [AXUIElement] = []
    if let focused = axCopyAttr(app, kAXFocusedWindowAttribute), CFGetTypeID(focused) == AXUIElementGetTypeID() {
        wins.append(focused as! AXUIElement)
    }
    if let all = axCopyAttr(app, kAXWindowsAttribute) as? [AXUIElement] {
        for w in all where !wins.contains(where: { CFEqual($0, w) }) {
            wins.append(w)
        }
    }
    return wins
}

// MARK: - Search

struct Query {
    var id: String?
    var role: String?
    var title: String?
    var description: String?
    var index: Int = 0
    var maxDepth: Int = 24
}

func matches(_ el: AXUIElement, _ q: Query) -> Bool {
    if let wantId = q.id, !wantId.isEmpty {
        guard axString(el, kAXIdentifierAttribute) == wantId else { return false }
    }
    if let wantRole = q.role, !wantRole.isEmpty {
        guard axString(el, kAXRoleAttribute) == wantRole else { return false }
    }
    if let wantTitle = q.title, !wantTitle.isEmpty {
        let t = axString(el, kAXTitleAttribute) ?? ""
        let d = axString(el, kAXDescriptionAttribute) ?? ""
        guard t == wantTitle || d == wantTitle else { return false }
    }
    if let wantDesc = q.description, !wantDesc.isEmpty {
        guard axString(el, kAXDescriptionAttribute) == wantDesc else { return false }
    }
    return true
}

func findElements(in root: AXUIElement, query: Query, limit: Int = 64) -> [AXUIElement] {
    var found: [AXUIElement] = []
    var queue: [(AXUIElement, Int)] = []
    // Search sheets and frontmost window first so modals are never shadowed.
    let wins = appWindows(root)
    if wins.isEmpty {
        queue.append((root, 0))
    } else {
        for w in wins {
            if let sheets = axCopyAttr(w, "AXSheets") as? [AXUIElement] {
                for s in sheets { queue.append((s, 0)) }
            }
            queue.append((w, 0))
        }
    }

    var head = 0
    var visited = 0
    let maxVisited = 6000
    while head < queue.count && visited < maxVisited && found.count < limit {
        let (node, depth) = queue[head]
        head += 1
        visited += 1
        if matches(node, query) {
            found.append(node)
        }
        if depth < query.maxDepth {
            for child in axChildren(node) {
                queue.append((child, depth + 1))
            }
        }
    }
    return found
}

// MARK: - Actions

func clickElement(_ el: AXUIElement, allowHidFallback: Bool = false) -> [String: Any] {
    let actions = axActions(el)
    if actions.contains(kAXPressAction as String) {
        let err = AXUIElementPerformAction(el, kAXPressAction as CFString)
        if err == .success {
            return ["ok": true, "method": "AXPress", "element": elementSummary(el)]
        }
    }
    if actions.contains(kAXConfirmAction as String) {
        let err = AXUIElementPerformAction(el, kAXConfirmAction as CFString)
        if err == .success {
            return ["ok": true, "method": "AXConfirm", "element": elementSummary(el)]
        }
    }
    guard allowHidFallback else {
        return fail("ax_press_unavailable", "Element has no AXPress/AXConfirm action and HID mouse fallback is disabled to avoid hijacking the user's cursor.", extra: ["element": elementSummary(el)])
    }
    // Dynamic live-bounds fallback ONLY when explicitly opted in via allowHidFallback.
    guard let frame = axFrame(el), frame.width > 0, frame.height > 0 else {
        return fail("click_failed", "Element has no AXPress action and no valid AXFrame.", extra: ["element": elementSummary(el)])
    }
    let pt = CGPoint(x: frame.midX, y: frame.midY)
    guard let down = CGEvent(mouseEventSource: nil, mouseType: .leftMouseDown, mouseCursorPosition: pt, mouseButton: .left),
          let up = CGEvent(mouseEventSource: nil, mouseType: .leftMouseUp, mouseCursorPosition: pt, mouseButton: .left) else {
        return fail("cgevent_failed", "Unable to construct CGEvent click.")
    }
    down.post(tap: .cghidEventTap)
    usleep(25_000)
    up.post(tap: .cghidEventTap)
    return ["ok": true, "method": "CGEventDynamicCenter", "point": ["x": pt.x, "y": pt.y], "element": elementSummary(el)]
}

func setTextElement(_ el: AXUIElement, text: String, pressReturn: Bool, allowHidFallback: Bool = false) -> [String: Any] {
    let err = AXUIElementSetAttributeValue(el, kAXValueAttribute as CFString, text as CFTypeRef)
    var method = "AXValue"
    if err != .success {
        guard allowHidFallback else {
            return fail("ax_value_unavailable", "AXValue error \(err.rawValue) and HID keyboard fallback is disabled to avoid stealing focus.", extra: ["element": elementSummary(el)])
        }
        // Fallback: focus + CGEvent unicode typing ONLY when explicitly opted in.
        _ = AXUIElementSetAttributeValue(el, kAXFocusedAttribute as CFString, kCFBooleanTrue)
        _ = clickElement(el, allowHidFallback: true)
        let utf16 = Array(text.utf16)
        if let down = CGEvent(keyboardEventSource: nil, virtualKey: 0, keyDown: true),
           let up = CGEvent(keyboardEventSource: nil, virtualKey: 0, keyDown: false) {
            down.keyboardSetUnicodeString(stringLength: utf16.count, unicodeString: utf16)
            up.keyboardSetUnicodeString(stringLength: utf16.count, unicodeString: utf16)
            down.post(tap: .cghidEventTap)
            up.post(tap: .cghidEventTap)
            method = "CGEventUnicode"
        } else {
            return fail("set_text_failed", "AXValue error \(err.rawValue) and CGEvent fallback failed.")
        }
    }
    if pressReturn {
        let actions = axActions(el)
        if actions.contains(kAXConfirmAction as String),
           AXUIElementPerformAction(el, kAXConfirmAction as CFString) == .success {
            method += "+AXConfirm"
        } else if allowHidFallback,
                  let down = CGEvent(keyboardEventSource: nil, virtualKey: 36, keyDown: true),
                  let up = CGEvent(keyboardEventSource: nil, virtualKey: 36, keyDown: false) {
            down.post(tap: .cghidEventTap)
            up.post(tap: .cghidEventTap)
            method += "+CGEventReturn"
        }
    }
    return ["ok": true, "method": method, "element": elementSummary(el)]
}

func moveResizeWindow(_ app: AXUIElement, x: Double, y: Double, w: Double, h: Double) -> [String: Any] {
    guard let win = appWindows(app).first else {
        return fail("no_window", "No AXWindow found for application.")
    }
    var pt = CGPoint(x: x, y: y)
    var sz = CGSize(width: w, height: h)
    if let posVal = AXValueCreate(.cgPoint, &pt) {
        _ = AXUIElementSetAttributeValue(win, kAXPositionAttribute as CFString, posVal)
    }
    if let sizeVal = AXValueCreate(.cgSize, &sz) {
        _ = AXUIElementSetAttributeValue(win, kAXSizeAttribute as CFString, sizeVal)
    }
    return ["ok": true, "frame": frameDict(axFrame(win))]
}

func dumpTree(_ el: AXUIElement, depth: Int, maxDepth: Int) -> [String: Any] {
    var node = elementSummary(el)
    if depth < maxDepth {
        let kids = axChildren(el)
        if !kids.isEmpty {
            node["children"] = kids.map { dumpTree($0, depth: depth + 1, maxDepth: maxDepth) }
        }
    }
    return node
}

// MARK: - Command Dispatch (shared by CLI and NDJSON daemon)

func dispatch(_ req: [String: Any]) -> [String: Any] {
    let cmd = (req["cmd"] as? String ?? "").lowercased()
    if cmd == "check-trust" || cmd == "check_trust" {
        let trusted = AXIsProcessTrusted()
        let scale = NSScreen.main?.backingScaleFactor ?? 1.0
        return ["ok": true, "trusted": trusted, "backingScaleFactor": Double(scale)]
    }

    let pid = (req["pid"] as? Int).map(Int32.init)
    let bundleId = req["bundleId"] as? String ?? req["bundle_id"] as? String
    let appName = req["app"] as? String ?? req["name"] as? String

    guard let resolved = resolveApp(pid: pid, bundleId: bundleId, name: appName) else {
        return fail("app_not_found", "Could not locate running application.", extra: ["pid": pid as Any, "bundleId": bundleId as Any, "app": appName as Any])
    }
    let app = resolved.app

    switch cmd {
    case "windows":
        let wins = appWindows(app).map { w -> [String: Any] in
            let sheets = (axCopyAttr(w, "AXSheets") as? [AXUIElement]) ?? []
            return [
                "title": axString(w, kAXTitleAttribute) ?? "",
                "frame": frameDict(axFrame(w)),
                "sheetCount": sheets.count,
                "main": axBool(w, kAXMainAttribute) ?? false,
            ]
        }
        return ["ok": true, "pid": Int(resolved.pid), "windows": wins]

    case "move-resize", "move_resize":
        guard let x = req["x"] as? Double, let y = req["y"] as? Double,
              let w = req["w"] as? Double, let h = req["h"] as? Double else {
            return fail("bad_args", "move-resize requires numeric x, y, w, h.")
        }
        return moveResizeWindow(app, x: x, y: y, w: w, h: h)

    case "tree":
        let maxDepth = req["maxDepth"] as? Int ?? req["max_depth"] as? Int ?? 6
        let wins = appWindows(app).map { dumpTree($0, depth: 0, maxDepth: maxDepth) }
        return ["ok": true, "pid": Int(resolved.pid), "windows": wins]

    case "find", "click", "read", "set-text", "set_text", "wait":
        let q = Query(
            id: req["id"] as? String,
            role: req["role"] as? String,
            title: req["title"] as? String,
            description: req["description"] as? String,
            index: req["index"] as? Int ?? 0,
            maxDepth: req["maxDepth"] as? Int ?? req["max_depth"] as? Int ?? 24
        )
        if cmd == "wait" {
            let timeoutMs = req["timeoutMs"] as? Int ?? req["timeout_ms"] as? Int ?? 10_000
            let intervalMs = max(10, req["intervalMs"] as? Int ?? req["interval_ms"] as? Int ?? 50)
            let wantGone = req["gone"] as? Bool ?? false
            let expectValue = req["expectValue"] as? String ?? req["expect_value"] as? String
            let deadline = Date().addingTimeInterval(Double(timeoutMs) / 1000.0)
            while true {
                let matches = findElements(in: app, query: q, limit: q.index + 1)
                let el = matches.count > q.index ? matches[q.index] : nil
                if wantGone {
                    if el == nil { return ["ok": true, "gone": true] }
                } else if let el {
                    if let ev = expectValue {
                        let curVal = axString(el, kAXValueAttribute) ?? ""
                        let curTitle = axString(el, kAXTitleAttribute) ?? ""
                        if curVal.contains(ev) || curTitle.contains(ev) {
                            return ["ok": true, "element": elementSummary(el)]
                        }
                    } else {
                        return ["ok": true, "element": elementSummary(el)]
                    }
                }
                if Date() >= deadline {
                    return fail("timeout", "Timed out waiting for AX condition.", extra: ["id": q.id as Any, "gone": wantGone])
                }
                usleep(useconds_t(intervalMs * 1000))
            }
        }

        let matches = findElements(in: app, query: q, limit: max(q.index + 1, 16))
        if cmd == "find" {
            return ["ok": true, "count": matches.count, "elements": matches.map(elementSummary)]
        }
        guard matches.count > q.index else {
            return fail("not_found", "No matching AX element.", extra: ["id": q.id as Any, "role": q.role as Any, "title": q.title as Any])
        }
        let target = matches[q.index]
        let allowHid = req["allowHidFallback"] as? Bool ?? req["allow_hid_fallback"] as? Bool ?? false
        switch cmd {
        case "click":
            return clickElement(target, allowHidFallback: allowHid)
        case "read":
            var out = elementSummary(target)
            out["childrenText"] = collectText(target, maxDepth: 6)
            return ["ok": true, "element": out]
        case "set-text", "set_text":
            let text = req["text"] as? String ?? ""
            let pressReturn = req["pressReturn"] as? Bool ?? req["press_return"] as? Bool ?? false
            return setTextElement(target, text: text, pressReturn: pressReturn, allowHidFallback: allowHid)
        default:
            return fail("unknown_cmd", "Unsupported command.")
        }

    default:
        return fail("unknown_cmd", "Unknown command '\(cmd)'.")
    }
}

// MARK: - Entry Point

let args = Array(CommandLine.arguments.dropFirst())
if args.first == "daemon" {
    while let line = readLine(strippingNewline: true) {
        if line.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty { continue }
        guard let data = line.data(using: .utf8),
              let obj = try? JSONSerialization.jsonObject(with: data) as? [String: Any] else {
            emit(fail("bad_json", "Expected JSON object per line."))
            continue
        }
        emit(dispatch(obj))
    }
    exit(0)
}

guard let sub = args.first else {
    emit(fail("usage", "Usage: violet-ax-driver <check-trust|windows|tree|find|click|read|set-text|wait|move-resize|daemon> [--key val ...]"))
    exit(2)
}

var req: [String: Any] = ["cmd": sub]
var i = 1
while i < args.count {
    let k = args[i]
    if k.hasPrefix("--") {
        let key = String(k.dropFirst(2))
        if i + 1 < args.count && !args[i + 1].hasPrefix("--") {
            let raw = args[i + 1]
            if ["pid", "index", "max-depth", "timeout-ms", "interval-ms"].contains(key), let iv = Int(raw) {
                req[key.replacingOccurrences(of: "-", with: "_")] = iv
            } else if ["x", "y", "w", "h"].contains(key), let dv = Double(raw) {
                req[key] = dv
            } else {
                req[key.replacingOccurrences(of: "-", with: "_")] = raw
            }
            i += 2
        } else {
            req[key.replacingOccurrences(of: "-", with: "_")] = true
            i += 1
        }
    } else {
        i += 1
    }
}

let res = dispatch(req)
emit(res)
exit((res["ok"] as? Bool == true) ? 0 : 1)
