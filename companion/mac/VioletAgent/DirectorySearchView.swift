import SwiftUI

/// Apps and Games keep the same page margins and scroll the selected row just far enough into view.
struct DirectoryScroll<Content: View>: View {
    @ViewBuilder let content: (ScrollViewProxy) -> Content

    var body: some View {
        ScrollViewReader { proxy in
            ScrollView {
                VStack(alignment: .leading, spacing: 0) { content(proxy) }
                    .padding(.top, Phi.s55)
                    .padding(.bottom, Phi.s89)
                    .padding(.horizontal, textInset)
                    .frame(maxWidth: Violet.column, alignment: .leading)
                    .padding(.horizontal, 32)
                    .frame(maxWidth: .infinity)
            }
            .scrollIndicators(.never)
            .background(Violet.ground)
        }
    }
}

struct DirectorySearchView<Browse: View>: View {
    @ObservedObject var directory: AppDirectoryStore
    let scope: DirectoryIndex.Scope
    var bundled: [DirectoryApp] = []
    let proxy: ScrollViewProxy
    let showingDetails: Bool
    let actionLabel: (DirectoryApp) -> String
    let busy: (DirectoryApp) -> Bool
    let open: (DirectoryApp) -> Void
    let act: (DirectoryApp) -> Void
    @ViewBuilder let browse: () -> Browse

    @StateObject private var search = DirectorySearch()
    @State private var limit = 40

    var body: some View {
        DirectoryField(scope: scope.rawValue, text: search.text, showingDetails: showingDetails,
                       edit: search.edit, move: search.move) {
            guard let app = search.selected else { return false }
            open(app)
            return true
        }
            .frame(height: 32)
            .padding(.top, Phi.s21)
            .id("directory.search")
            .task {
                for await apps in directory.$apps.values {
                    guard !Task.isCancelled else { return }
                    search.replace(scope: scope, shared: apps, builtIn: AppsPage.builtIn, bundled: bundled)
                }
            }
            .onDisappear { search.stop() }
            .onChange(of: search.selection) {
                if search.selection + 1 >= limit { limit = search.selection + 41 }
                if let selected = search.selected { proxy.scrollTo(selected.id) }
            }
            .onChange(of: search.text) {
                limit = 40
                proxy.scrollTo("directory.search")
            }
        if search.searching {
            results
        } else {
            browse()
        }
    }

    @ViewBuilder private var results: some View {
        HStack(spacing: Phi.s8) {
            Text(search.message(scope: scope, status: directory.status, hasCache: !directory.apps.isEmpty))
                .font(Violet.text(13)).foregroundStyle(Violet.ink)
                .fixedSize(horizontal: false, vertical: true)
                .accessibilityIdentifier("directory.search.status")
            if case .failed = directory.status, directory.offersManualRetry {
                Button("Try again") { Task { await directory.refresh(force: true) } }
                    .buttonStyle(Pill(height: 30))
            }
        }
        .frame(minHeight: 30).padding(.vertical, Phi.s8)
        if let matches = search.matches {
            LazyVStack(spacing: Phi.s8) {
                ForEach(matches.prefix(limit)) { app in
                    row(app)
                }
                if limit < matches.count {
                    Button("Show more results") { limit += 40 }
                        .buttonStyle(Pill(height: 32))
                }
            }
        }
    }

    private func row(_ app: DirectoryApp) -> some View {
        let active = app.id == search.selected?.id
        let action = actionLabel(app)
        return HStack(spacing: Phi.s13) {
            Button { open(app) } label: {
                HStack(spacing: Phi.s13) {
                    AppMark(package: app.package)
                    VStack(alignment: .leading, spacing: 3) {
                        Text(app.title).font(Violet.text(15).weight(.medium))
                            .foregroundStyle(Violet.ink).lineLimit(2)
                        Text(app.builtIn ? "Built in" : app.maker)
                            .font(Violet.text(12)).foregroundStyle(Violet.ink).lineLimit(1)
                        if !app.blurb.isEmpty {
                            Text(AppDirectory.line(for: app))
                                .font(Violet.text(13)).foregroundStyle(Violet.ink).lineLimit(2)
                        }
                    }
                }
                .frame(maxWidth: .infinity, alignment: .leading).contentShape(Rectangle())
            }
            .buttonStyle(.plain)
            .accessibilityLabel("Details for \(app.title) by \(app.maker)")
            .accessibilityValue(app.blurb)
            .accessibilityAddTraits(active ? .isSelected : [])
            .accessibilityIdentifier("directory.search.details.\(app.id)")
            Button(action) { act(app) }
                .buttonStyle(Pill(kind: .dark, height: 32)).fixedSize()
                .disabled(busy(app))
                .accessibilityLabel("\(action) \(app.title)")
                .accessibilityIdentifier("directory.search.action.\(app.id)")
        }
        .padding(Phi.s13)
        .background(Violet.raised, in: RoundedRectangle(cornerRadius: Phi.s13))
        .overlay(RoundedRectangle(cornerRadius: Phi.s13).strokeBorder(active ? Violet.ink : .clear, lineWidth: 1.5))
    }
}

/// Keep the field editor and IME in charge of typing, native Clear and normal text navigation.
/// Only vertical movement and Return are for the result list.
private struct DirectoryField: NSViewRepresentable {
    let scope: String
    let text: String
    let showingDetails: Bool
    let edit: (String) -> Void
    let move: (Int) -> Void
    let open: () -> Bool

    func makeCoordinator() -> Coordinator { Coordinator(self) }

    func makeNSView(context: Context) -> NSSearchField {
        let field = NSSearchField()
        field.controlSize = .large
        field.placeholderString = "Search \(scope) by title, creator or description"
        field.setAccessibilityLabel("Search \(scope)")
        field.setAccessibilityIdentifier("\(scope).search")
        field.toolTip = "Use ↑ and ↓ to select a result, Return for details and Escape to clear."
        field.delegate = context.coordinator
        field.target = context.coordinator
        field.action = #selector(Coordinator.changed(_:))
        field.sendsSearchStringImmediately = true
        return field
    }

    func updateNSView(_ field: NSSearchField, context: Context) {
        let closing = context.coordinator.owner.showingDetails && !showingDetails
        context.coordinator.owner = self
        if field.stringValue != text, (field.currentEditor() as? NSTextView)?.hasMarkedText() != true {
            field.stringValue = text
        }
        if closing && context.coordinator.returnToField {
            context.coordinator.returnToField = false
            field.window?.makeFirstResponder(field)
        }
    }

    final class Coordinator: NSObject, NSSearchFieldDelegate {
        var owner: DirectoryField
        var returnToField = false
        init(_ owner: DirectoryField) { self.owner = owner }

        @objc func changed(_ sender: NSSearchField) { owner.edit(sender.stringValue) }

        func control(_ control: NSControl, textView: NSTextView, doCommandBy command: Selector) -> Bool {
            guard !owner.showingDetails, !textView.hasMarkedText(), !control.stringValue.isEmpty else { return false }
            switch command {
            case #selector(NSResponder.moveDown(_:)): owner.move(1)
            case #selector(NSResponder.moveUp(_:)): owner.move(-1)
            case #selector(NSResponder.insertNewline(_:)):
                if owner.open() {
                    returnToField = true
                    control.window?.makeFirstResponder(nil)
                }
            case #selector(NSResponder.cancelOperation(_:)):
                control.stringValue = ""
                owner.edit("")
            default: return false
            }
            return true
        }
    }
}
