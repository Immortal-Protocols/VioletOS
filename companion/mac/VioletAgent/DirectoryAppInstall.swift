import Foundation
import CryptoKit

extension HostModel {
    @MainActor func installDirectoryApp(_ app: DirectoryApp, onInstalling: @escaping () -> Void,
                                        done: @escaping (Bool, String) -> Void) {
        if let why = app.unavailable { done(false, why); return }
        // Only use the bundled copy for an exact match, or where no release exists.
        let bundledWest = app.package == "dead-west" && app.release?.assetID == 913755121 && app.release?.size == 11955206
            && app.release?.modified == "2026-12-21T03:14:57Z"
        let local = (app.release == nil || bundledWest) ? app.bundledGame : nil
        let signedRelease = app.release.map {
            $0.store != nil && AppDirectory.isCompatibleRelease($0, repo: app.repo, package: app.package)
        } ?? false
        guard local != nil || signedRelease else {
            done(false, "No compatible published release is available. Refresh Apps and try again.")
            return
        }
        guard let preview = emulatorTenant else {
            done(false, "Preview is starting. Try Get again when it’s ready.")
            return
        }
        let requestedPhone = alsoHandset ? physicalPhone?.key : nil
        Task { @MainActor in
            var downloaded: URL?
            do {
                if let release = app.release {
                    guard AppDirectoryStore.shared.permits(app), let query = release.storageQuery(app.package) else {
                        throw ReleasedAppDownload.Failure("Refresh the catalog before installing.")
                    }
                    let ring = Emulator.shared.ramInspector.shmRing
                    let (target, fit) = await Task.detached(priority: .userInitiated) {
                        let facts = ring.shellQuery("store-target")
                        return (facts.ok ? StoreTarget(facts.text) : nil, ring.shellQuery(query))
                    }.value
                    guard let target, target.features.contains("preview") else {
                        throw ReleasedAppDownload.Failure("Open or update Preview to check compatibility.")
                    }
                    if let why = release.refusal(on: target, installed: false) {
                        throw ReleasedAppDownload.Failure(why)
                    }
                    guard fit.ok, fit.text.trimmingCharacters(in: .whitespacesAndNewlines) == "ok" else {
                        throw ReleasedAppDownload.Failure(fit.ok && !fit.text.isEmpty ? fit.text : "Preview is unavailable. Reopen it and try again.")
                    }
                }
                let file: URL
                if let local {
                    file = local
                } else if let release = app.release {
                    file = try await ReleasedAppDownload.download(url: release.url, expectedSize: release.size,
                        into: preview.workspace.appendingPathComponent(".release-downloads", isDirectory: true), python: release.architecture == "python")
                    downloaded = file
                } else { throw ReleasedAppDownload.Failure("Missing release.") }
                let bytes = try Data(contentsOf: file)
                if local != nil { try ReleasedAppDownload.validate(bytes, expectedSize: bytes.count) }
                _ = try AppBuildDeployPipeline.validateProgram(bytes, name: app.package, sourceDir: nil,
                                                               expectedArch: "aarch64", isEmulator: false)
                if let expected = app.release?.store {
                    let actual = SHA256.hash(data: bytes).map { String(format: "%02x", $0) }.joined()
                    guard actual == expected.digest, AppDirectoryStore.shared.permits(app) else {
                        throw ReleasedAppDownload.Failure("Release or review changed. Refresh the listing and try again.")
                    }
                }
                onInstalling()
                preview.installBuiltFile(name: app.package, title: app.title, fileURL: file) { [weak self] ok, message in
                    // installBuiltFile copies the program into the workspace and stages it normally.
                    if local == nil { try? FileManager.default.removeItem(at: file) }
                    guard ok, let self else { done(ok, message); return }
                    guard let requestedPhone, self.alsoHandset, self.physicalPhone?.key == requestedPhone else {
                        done(true, "Installed \(app.title) in Preview."); return
                    }
                    guard let handset = self.tenants[requestedPhone], handset.online, handset.phoneHelloDone,
                          let target = handset.storeTarget, target.features.contains("phone") else {
                        done(true, "Installed in Preview. Connect or update your phone to check compatibility.")
                        return
                    }
                    if let release = app.release {
                        if release.updatePolicy == "fresh-install-only" && !handset.phoneAppsSyncedLive {
                            done(true, "Installed in Preview. Refresh the phone’s apps before sending.")
                            return
                        }
                        if let why = release.refusal(on: target, installed: handset.phoneApps.contains { $0.name == app.package }) {
                            done(true, "Installed in Preview. Phone: " + why)
                            return
                        }
                        guard AppDirectoryStore.shared.permits(app) else {
                            done(true, "Installed in Preview. Refresh the listing before sending to your phone.")
                            return
                        }
                    }
                    guard let staged = self.promotionService.latestPromotion(kind: .app, targetName: app.package),
                          staged.state == .staged, let path = staged.artifactPath,
                          (try? Data(contentsOf: URL(fileURLWithPath: path))) == bytes else {
                        done(true, "Installed in Preview. Review the current build before sending it to your phone.")
                        return
                    }
                    self.promoteDraftToPhysicalPhone(id: staged.id) { offered, detail in
                        done(true, "Installed in Preview. " + detail)
                    }
                }
            } catch {
                if let downloaded { try? FileManager.default.removeItem(at: downloaded) }
                done(false, error.localizedDescription)
            }
        }
    }
}
