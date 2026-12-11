// Host tests for New Chat mission starters ("Build an app", "Improve the OS",
// "Strengthen the security"), Send routing/readiness, and unavailable-provider draft preservation.
import Foundation

@main
enum ChatSendRouterHost {
    static func main() throws {
        try testSendReadinessAndDraftPreservation()
        try testAllThreeMissionStartersMoreChoicesAndCustomIdea()
        try testSharedNanoServerTransient429Policy()
        try testMacChatProposalSuppressionPolicy()
        print("ChatSendRouterHost: all tests passed")
    }

    private static func testSendReadinessAndDraftPreservation() throws {
        // Empty draft is ignored.
        precondition(ChatSendRouter.decide(draft: "   \n ", canCompose: true, composeHint: "") == .ignoreEmpty)

        // Ready provider routes trimmed message + optional file attachments.
        precondition(
            ChatSendRouter.decide(draft: "  Build a tap counter  ", canCompose: true, composeHint: "")
                == .send(text: "Build a tap counter")
        )
        let withFile = ChatSendRouter.decide(
            draft: "Check this",
            filePaths: ["/tmp/spec.txt"],
            canCompose: true,
            composeHint: ""
        )
        precondition(withFile == .send(text: "Check this\n\nFiles on this Mac:\n- /tmp/spec.txt"))

        // Unavailable/unconfigured provider: visibly explains what is needed AND preserves user's exact draft.
        let originalDraft = "Build an offline timer with lap splits"
        let blocked = ChatSendRouter.decide(
            draft: originalDraft,
            canCompose: false,
            composeHint: "Sign in to ChatGPT to send messages here."
        )
        precondition(blocked == .blocked(reason: "Sign in to ChatGPT to send messages here.", preservedDraft: originalDraft))

        // Empty hint falls back to a clear actionable default reason while still preserving draft.
        let blockedDefault = ChatSendRouter.decide(
            draft: originalDraft,
            canCompose: false,
            composeHint: "   "
        )
        precondition(blockedDefault == .blocked(reason: ChatSendRouter.defaultBlockedReason, preservedDraft: originalDraft))

        // Signed-out / connecting / failed / unavailable ChatGPT MUST block sending and preserve draft (never append orphan bubble).
        for status in [ChatSendRouter.MacProviderStatus.signIn, .off, .starting, .unavailable, .failed("Auth expired")] {
            let r = ChatSendRouter.macReadiness(for: status)
            precondition(!r.canCompose && !r.hint.isEmpty, "Expected \(status) to block compose with hint")
            let d = ChatSendRouter.decide(draft: originalDraft, canCompose: r.canCompose, composeHint: r.hint)
            precondition(d == .blocked(reason: r.hint, preservedDraft: originalDraft))
        }
        let ready = ChatSendRouter.macReadiness(for: .ready)
        precondition(ready.canCompose && ChatSendRouter.decide(draft: originalDraft, canCompose: ready.canCompose, composeHint: ready.hint) == .send(text: originalDraft))
    }

    private static func testAllThreeMissionStartersMoreChoicesAndCustomIdea() throws {
        // Mirror the real open non-open-ended missions from Missions.swift across all 3 categories.
        let realMissions: [MissionStarterItem] = [
            // .apps (4)
            MissionStarterItem(id: "apps-camera", name: "A camera app", text: "Take, keep and show pictures.", brief: "Mission: A camera app", points: 450, kind: .apps),
            MissionStarterItem(id: "apps-messages", name: "A messages app", text: "Write and read messages.", brief: "Mission: A messages app", points: 400, kind: .apps),
            MissionStarterItem(id: "apps-maps", name: "Offline maps", text: "Maps kept on the phone.", brief: "Mission: Offline maps", points: 280, kind: .apps),
            MissionStarterItem(id: "apps-podcast", name: "A podcast app", text: "Follow shows and listen.", brief: "Mission: A podcast app", points: 250, kind: .apps),
            // .os (4)
            MissionStarterItem(id: "os-modem", name: "Phone Internet on Violet", text: "The modem.", brief: "Mission: Phone Internet on Violet", points: 800, kind: .os),
            MissionStarterItem(id: "os-smp", name: "All eight cores", text: "Use all eight cores.", brief: "Mission: All eight cores", points: 700, kind: .os),
            MissionStarterItem(id: "os-bt", name: "Bluetooth on Violet", text: "Headphones and keyboards.", brief: "Mission: Bluetooth on Violet", points: 650, kind: .os),
            MissionStarterItem(id: "os-phones", name: "Violet on more phones", text: "Bring it to more handsets.", brief: "Mission: Violet on more phones", points: 500, kind: .os),
            // .security (3)
            MissionStarterItem(id: "sec-vboot", name: "Verified boot on the handset", text: "Start only signed software.", brief: "Mission: Verified boot on the handset", points: 600, kind: .security),
            MissionStarterItem(id: "sec-crypt", name: "Encrypted storage", text: "Encrypted with your key.", brief: "Mission: Encrypted storage", points: 550, kind: .security),
            MissionStarterItem(id: "sec-policy", name: "Rules for what an app may do", text: "Checked by the system.", brief: "Mission: Rules for what an app may do", points: 450, kind: .security),
        ]

        // Every one of the 3 starters must return matching real Missions choices AND have "More choices".
        for kind in MissionStarterKind.allCases {
            let page1 = MissionStarterCatalog.page(for: kind, offset: 0, from: realMissions)
            precondition(!page1.choices.isEmpty, "Starter \(kind) must return matching missions")
            precondition(page1.choices.allSatisfy { $0.kind == kind }, "Starter \(kind) must only return matching kind")
            precondition(page1.hasMore, "Starter \(kind) must offer More choices")

            let page2 = MissionStarterCatalog.page(for: kind, offset: page1.nextOffset, from: realMissions)
            precondition(!page2.choices.isEmpty)
            precondition(page2.choices != page1.choices, "More choices must rotate to additional missions for \(kind)")

            // Selecting a choice populates the draft with its brief, ready to send.
            let first = page1.choices[0]
            let applied = MissionStarterCatalog.applySelection(first, currentDraft: "", lastSuggestedDraft: nil)
            precondition(applied.draft == first.brief && applied.lastSuggested == first.brief)
            precondition(ChatSendRouter.decide(draft: applied.draft, canCompose: true, composeHint: "") == .send(text: first.brief))

            // "My own idea" clears an auto-filled suggestion, but preserves user-typed custom text.
            let cleared = MissionStarterCatalog.applyCustomIdea(currentDraft: applied.draft, lastSuggestedDraft: applied.lastSuggested)
            precondition(cleared.isEmpty)
            let customKept = MissionStarterCatalog.applyCustomIdea(currentDraft: "My custom weather widget", lastSuggestedDraft: applied.lastSuggested)
            precondition(customKept == "My custom weather widget")
        }
    }

    private static func testSharedNanoServerTransient429Policy() throws {
        // 200 with valid payload -> ready
        precondition(NanoProbePolicy.classify(statusCode: 200, validPayload: true, errorDetail: nil, attempt: 0) == .ready)
        // 200 with invalid payload -> failed
        if case .failed = NanoProbePolicy.classify(statusCode: 200, validPayload: false, errorDetail: nil, attempt: 0) {
            // ok
        } else {
            fatalError("Expected invalid 200 payload to fail")
        }
        // HTTP 429 on early attempts -> retryBusy with bounded backoff (NEVER tears down server!)
        for attempt in 0..<NanoProbePolicy.maxBusyRetries {
            if case .retryBusy(let delay) = NanoProbePolicy.classify(statusCode: 429, validPayload: false, errorDetail: "busy", attempt: attempt) {
                precondition(delay >= 0.4 && delay <= 3.0)
            } else {
                fatalError("Expected retryBusy on 429 attempt \(attempt)")
            }
        }
        // HTTP 429 after retries exhausted -> busyButHealthy (NEVER fails or tears down shared NanoServer!)
        precondition(
            NanoProbePolicy.classify(statusCode: 429, validPayload: false, errorDetail: "Too Many Requests", attempt: NanoProbePolicy.maxBusyRetries)
                == .busyButHealthy
        )
        // HTTP 500 -> failed
        precondition(
            NanoProbePolicy.classify(statusCode: 500, validPayload: false, errorDetail: "boom", attempt: 0)
                == .failed("HTTP 500: boom")
        )
    }

    private static func testMacChatProposalSuppressionPolicy() throws {
        let replyWithBuild = """
        I built and installed Tally on your emulator and launched it.
        BUILD: Tally | A simple tap counter with reset.
        """

        // 1. No tools invoked: proposal is preserved and BUILD line is stripped from message text.
        let normal = MacChatProposalPolicy.split(replyWithBuild, invokedTools: [])
        precondition(normal.text == "I built and installed Tally on your emulator and launched it.")
        precondition(normal.proposal?.title == "Tally")
        precondition(normal.proposal?.brief == "A simple tap counter with reset.")

        // 2. Read-only / inspection tools only: proposal is still preserved.
        let readOnly = MacChatProposalPolicy.split(
            replyWithBuild,
            invokedTools: ["emulator_status", "emulator_screenshot", "emulator_apps_list", "emulator_ui_tree"]
        )
        precondition(readOnly.proposal?.title == "Tally")
        precondition(readOnly.text == "I built and installed Tally on your emulator and launched it.")

        // 3. Every build/install/hotswap/OS-patch tool suppresses ProposalCard while still stripping BUILD markup.
        for tool in [
            "emulator_apps_build",
            "emulator_apps_install",
            "emulator_os_build_app",
            "emulator_apps_hotswap",
            "emulator_hotswap",
            "emulator_os_initfs_patch",
            "emulator_os_patch_initfs",
            "emulator_os_apply",
            "  EMULATOR_APPS_INSTALL  ",
        ] {
            precondition(MacChatProposalPolicy.shouldSuppressProposal(forInvokedTools: [tool]), "Expected \(tool) to suppress proposal")
            let filtered = MacChatProposalPolicy.split(replyWithBuild, invokedTools: ["emulator_status", tool])
            precondition(filtered.proposal == nil, "Expected nil proposal when \(tool) ran in the turn")
            precondition(filtered.text == "I built and installed Tally on your emulator and launched it.")
        }

        // 4. Explicit suppressProposal flag also strips BUILD and PLAN lines and returns nil proposal.
        let withPlanAndBuild = "Done!\nPLAN: Build | Install | Verify\nbuild: Notes | Quick notes."
        let suppressed = MacChatProposalPolicy.split(withPlanAndBuild, suppressProposal: true)
        precondition(suppressed.text == "Done!")
        precondition(suppressed.proposal == nil)
    }
}
