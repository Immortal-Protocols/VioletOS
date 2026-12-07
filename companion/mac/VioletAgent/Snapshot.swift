// `--snapshot DIR`: writes the window as PNGs into DIR, without Screen Recording access, by asking
// AppKit to draw the window's own views into a bitmap. `--snapshot-screens a,b,c` names the screens
// to visit (each is posted as `Snapshot.show` so the window can switch to it), then the app quits.
// It draws into a window of its own, off screen, so it works while another copy of the app holds the main window.
// Used for the design screenshots in companion/mac/screenshots and for checking a layout by hand.
import AppKit
import SwiftUI

enum Snapshot {
    static let show = Notification.Name("VioletSnapshotShow")

    static var directory: URL? {
        let args = CommandLine.arguments
        guard let i = args.firstIndex(of: "--snapshot"), i + 1 < args.count else { return nil }
        return URL(fileURLWithPath: args[i + 1], isDirectory: true)
    }

    static var screens: [String] {
        let args = CommandLine.arguments
        guard let i = args.firstIndex(of: "--snapshot-screens"), i + 1 < args.count else { return ["window"] }
        return args[i + 1].split(separator: ",").map(String.init)
    }

    static var size: CGSize {
        let args = CommandLine.arguments
        guard let i = args.firstIndex(of: "--snapshot-size"), i + 1 < args.count else { return CGSize(width: 1180, height: 800) }
        let parts = args[i + 1].split(separator: "x").compactMap { Double($0) }
        return parts.count == 2 ? CGSize(width: parts[0], height: parts[1]) : CGSize(width: 1180, height: 800)
    }

    private static var window: NSWindow?

    /// Visits each screen in turn, waits for it to settle, and writes `<screen>.png`.
    static func runIfAsked<Root: View>(_ root: @escaping () -> Root) {
        guard let directory else { return }
        try? FileManager.default.createDirectory(at: directory, withIntermediateDirectories: true)
        Task { @MainActor in
            let w = NSWindow(contentRect: NSRect(origin: NSPoint(x: -12000, y: -12000), size: size),
                             styleMask: [.borderless], backing: .buffered, defer: false)
            w.appearance = NSAppearance(named: UserDefaults.standard.string(forKey: "appearance") == "dark" ? .darkAqua : .aqua)
            w.contentView = NSHostingView(rootView: root())
            w.orderFrontRegardless()
            window = w
            try? await Task.sleep(for: .seconds(2.5))
            for screen in screens {
                NotificationCenter.default.post(name: show, object: screen)
                try? await Task.sleep(for: .seconds(1.6))
                write(w, to: directory.appendingPathComponent(screen + ".png"))
            }
            NSApp.terminate(nil)
        }
    }

    /// `--preview` without `--snapshot`: when no window has appeared (macOS gives a second copy of the app none
    /// while another is running), opens one of its own so the preview can be seen anyway.
    static func openPreviewIfNeeded<Root: View>(_ root: @escaping () -> Root) {
        guard directory == nil, PreviewScreen.requested != nil else { return }
        Task { @MainActor in
            try? await Task.sleep(for: .seconds(1.5))
            guard !NSApp.windows.contains(where: { $0.isVisible && $0.frame.width > 300 }) else { return }
            let w = NSWindow(contentRect: NSRect(origin: .zero, size: size),
                             styleMask: [.titled, .closable, .miniaturizable, .resizable, .fullSizeContentView],
                             backing: .buffered, defer: false)
            w.titlebarAppearsTransparent = true
            w.titleVisibility = .hidden
            w.title = "Violet Agent · preview"
            w.appearance = NSAppearance(named: UserDefaults.standard.string(forKey: "appearance") == "dark" ? .darkAqua : .aqua)
            w.contentView = NSHostingView(rootView: root())
            w.isReleasedWhenClosed = false
            w.center()
            w.makeKeyAndOrderFront(nil)
            NSApp.setActivationPolicy(.regular)
            NSApp.activate(ignoringOtherApps: true)
            window = w
        }
    }

    @MainActor private static func write(_ window: NSWindow, to url: URL) {
        guard let frameView = window.contentView else { return }
        // Sheets draw in their own windows: put them over the parent at their place.
        let bounds = frameView.bounds
        guard let rep = frameView.bitmapImageRepForCachingDisplay(in: bounds) else { return }
        frameView.cacheDisplay(in: bounds, to: rep)
        let image = NSImage(size: bounds.size)
        image.addRepresentation(rep)
        if let sheet = window.attachedSheet, let sheetView = sheet.contentView?.superview ?? sheet.contentView,
           let sheetRep = sheetView.bitmapImageRepForCachingDisplay(in: sheetView.bounds) {
            sheetView.cacheDisplay(in: sheetView.bounds, to: sheetRep)
            image.lockFocus()
            let origin = NSPoint(x: sheet.frame.minX - window.frame.minX, y: sheet.frame.minY - window.frame.minY)
            sheetRep.draw(in: NSRect(origin: origin, size: sheetView.bounds.size))
            image.unlockFocus()
        }
        guard let tiff = image.tiffRepresentation, let bitmap = NSBitmapImageRep(data: tiff),
              let png = bitmap.representation(using: .png, properties: [:]) else { return }
        do { try png.write(to: url) } catch { FileHandle.standardError.write(Data("snapshot: \(error)\n".utf8)) }
    }
}
