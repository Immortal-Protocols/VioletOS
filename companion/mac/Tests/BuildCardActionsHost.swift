// The keys of a build card that stopped short (VioletAgent/BuildCardActions.swift), before and after the chat is
// saved and read back, and no button title in the app ends in an ellipsis. Pure Foundation. Run by `make test-unit`.
import Foundation

var failures = 0
func check(_ ok: @autoclosure () -> Bool, _ what: String, line: Int = #line) {
    if !ok() { failures += 1; print("FAIL (line \(line)): \(what)") }
}

@main
enum BuildCardActionsHost {
    static func main() {
        if CommandLine.arguments.contains("--edit-selection") {
            explicitEdits()
            if failures > 0 { exit(1) }
            print("BuildCardActionsHost: explicit edit selection passed")
            return
        }
        failedCard()
        staleCards()
        explicitEdits()
        noEllipsisTitles()
        if failures > 0 { print("\(failures) failed"); exit(1) }
        print("BuildCardActionsHost: ok")
    }

    static func explicitEdits() {
        var selection = BuildCardActions.EditSelection()
        check(selection.replacement(explicit: nil, in: "chat") == nil, "a fresh same-title proposal has no replacement")
        selection.select(buildID: "one", title: "Counter", chat: "chat")
        check(selection.selected(in: "chat")?.title == "Counter", "composer displays the explicit edit")
        let request = "Change only the heading; preserve the current restored behavior."
        let proposal = selection.localProposal(request: request, in: "chat")
        check(proposal?.title == "Counter", "local edit uses the selected title")
        check(proposal?.brief.hasSuffix(request) == true, "literal edit survives a conflicting model summary")
        check(proposal?.brief.contains("current project source") == true, "edit is anchored to current source")
        let card = ChatFile.Card(id: "edit", title: proposal!.title, stage: "queued", at: Date(), brief: proposal!.brief)
        let persisted = try! JSONDecoder().decode(ChatFile.Card.self, from: JSONEncoder().encode(card))
        check(persisted.brief == proposal?.brief, "restart/retry retains literal edit instead of regenerating stale summary")

        check(selection.localProposal(request: request, in: "other") == nil, "edit request does not cross account boundaries")
        check(selection.localProposal(request: "  ", in: "chat") == nil, "blank text cannot become an edit")

        check(selection.replacement(explicit: nil, in: "chat") == "one", "an edit keeps the exact selected identity")
        check(selection.replacement(explicit: nil, in: "other") == nil, "selection cannot cross conversation/account boundaries")
        selection.select(buildID: "two", title: "Counter", chat: "chat")
        check(selection.replacement(explicit: nil, in: "chat") == "two", "same title never conflates two explicit selections")
        check(selection.replacement(explicit: "retry", in: "chat") == "retry", "an explicit retry remains independent")
        selection.accepted(replacing: "retry", in: "chat")
        check(selection.replacement(explicit: nil, in: "chat") == "two", "another app's retry does not consume this draft edit")
        selection.accepted(replacing: "two", in: "chat")
        check(selection.replacement(explicit: nil, in: "chat") == nil, "accepted edit is consumed, so the next fresh app stays fresh")
        selection.select(buildID: "one", title: "Counter", chat: "chat")
        selection.cancel()
        check(selection.replacement(explicit: nil, in: "chat") == nil, "cancel clears edit identity")
    }

    static func failedCard() {
        typealias K = BuildCardActions.Key
        // as it fails: Try again first, then Say what to change (the chat's composer), never App Studio
        check(BuildCardActions.keys(retries: true) == [K.tryAgain, K.change], "a failed card: Try again, then change it here")
        check(BuildCardActions.keys(retries: false).isEmpty, "a card that cannot be asked again offers nothing")
        check(K.allCases.allSatisfy { !$0.rawValue.lowercased().contains("studio") && !$0.rawValue.contains("Rebuild") },
              "no key opens App Studio")

        // saved with the chat and read back after a restart: the same keys
        var file = ChatFile(id: UUID().uuidString, started: Date(), updated: Date())
        file.cards = [
            ChatFile.Card(id: "b1", title: "Tip calculator", name: "tip_calculator", stage: "failed", words: "cargo failed",
                          at: Date(), brief: "A tip calculator"),
            ChatFile.Card(id: "b2", title: "Timer", stage: "stopped", at: Date(), brief: "A timer"),
            ChatFile.Card(id: "b3", title: "Notes", stage: "installed", at: Date(), brief: "Notes"),
            ChatFile.Card(id: "b4", title: "Phone's own", stage: "failed", asked: "phone-key", at: Date()),
        ]
        let enc = JSONEncoder(), dec = JSONDecoder()
        guard let data = try? enc.encode(file), let back = try? dec.decode(ChatFile.self, from: data) else {
            check(false, "the chat saves and reads back"); return
        }
        let by = Dictionary(uniqueKeysWithValues: back.cards.map { ($0.id, $0) })
        check(BuildCardActions.retries(by["b1"]!), "a failed card offers Try again after a restart")
        check(BuildCardActions.keys(retries: BuildCardActions.retries(by["b1"]!)) == [K.tryAgain, K.change],
              "and Say what to change")
        check(BuildCardActions.retries(by["b2"]!), "a stopped card too")
        check(!BuildCardActions.retries(by["b3"]!), "an installed card has no Try again")
        check(!BuildCardActions.retries(by["b4"]!), "a card with nothing asked kept cannot be asked again here")
    }

    static func staleCards() {
        typealias E = BuildCardActions.Entry
        let t = Date()
        let stale = BuildCardActions.stale([
            E(id: "old", title: "Tip calculator", chat: "c", at: t),
            E(id: "new", title: "tip calculator", chat: "c", at: t.addingTimeInterval(60)),
            E(id: "other-chat", title: "Tip calculator", chat: "d", at: t),
            E(id: "other-app", title: "Timer", chat: "c", at: t),
        ])
        check(stale == ["old"], "only the earlier try of the same app in the same chat goes quiet (got \(stale.sorted()))")
    }

    /// Button titles in the app's sources never end in "…" or "...".
    static func noEllipsisTitles() {
        let here = URL(fileURLWithPath: #filePath).deletingLastPathComponent().deletingLastPathComponent()
        let dir = here.appendingPathComponent("VioletAgent")
        let files = FileManager.default.enumerator(at: dir, includingPropertiesForKeys: nil)?
            .compactMap { $0 as? URL }.filter { $0.pathExtension == "swift" } ?? []
        check(files.count > 10, "the app's sources are read")
        let title = try! NSRegularExpression(pattern: #"\bButton\((?:[^"()]*\?\s*)?"[^"]*(…|\.\.\.)""#)
        for f in files {
            guard let text = try? String(contentsOf: f, encoding: .utf8) else { continue }
            for (n, line) in text.components(separatedBy: "\n").enumerated() {
                let ns = line as NSString
                for m in title.matches(in: line, range: NSRange(location: 0, length: ns.length)) {
                    check(false, "\(f.lastPathComponent):\(n + 1) a button title ends in an ellipsis: \(ns.substring(with: m.range))")
                }
                // a title chosen between two
                if line.range(of: #"\bButton\("#, options: .regularExpression) != nil, line.range(of: #": "[^"]*(…|\.\.\.)""#, options: .regularExpression) != nil {
                    check(false, "\(f.lastPathComponent):\(n + 1) a button title ends in an ellipsis")
                }
            }
        }
    }
}
