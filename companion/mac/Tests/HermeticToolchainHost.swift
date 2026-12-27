// Host tests for HermeticToolchain, EmulatorOSWorkspace, and UserAppWorkspaceHelper:
// 1. Toolchain discovery priority & manifest.json validation
// 2. Toolchain verification (including split Helpers/Resources symlinks)
// 3. Archive installation, SHA-256 verification, and rollback on mismatch/incomplete archive
// 4. Stripped-environment buildEnvironment construction (with and without host Xcode SDK)
// 5. Lazy APFS OS workspace seeding, file read/write/reset, traversal guards, and UserAppWorkspaceHelper
import CryptoKit
import Darwin
import Foundation

@main
enum HermeticToolchainHost {
    private static var checksPassed = 0

    static func main() throws {
        try testManifestValidation()
        try testDiscoveryPriorityAndVerification()
        try testCompilerDataRoot()
        try testArchiveInstallSHA256AndRollback()
        try testStrippedBuildEnvironment()
        try testOSWorkspaceAndUserAppStudio()
        try testOSWorkspaceStockResetAndCachePreservation()
        try testOSWorkspaceSyncAcrossBundleUpgrades()

        print("HermeticToolchainHost: \(checksPassed) checks passed")
    }

    // MARK: - Assertions & Temp Fixtures

    private static func testCompilerDataRoot() throws {
        let fm = FileManager.default
        let tmp = try makeTempDir(tag: "compiler-root").resolvingSymlinksInPath()
        defer { try? fm.removeItem(at: tmp) }
        let bundle = tmp.appendingPathComponent("Violet.app")
        let helpers = bundle.appendingPathComponent("Contents/Helpers/toolchain")
        let resources = bundle.appendingPathComponent("Contents/Resources/toolchain")
        try populateToolchain(at: helpers, includeAll: false)
        try fm.createDirectory(at: resources.appendingPathComponent("sysroot"), withIntermediateDirectories: true)
        try fm.createDirectory(at: resources.appendingPathComponent("bin"), withIntermediateDirectories: true)
        try fm.moveItem(at: helpers.appendingPathComponent("manifest.json"), to: resources.appendingPathComponent("manifest.json"))
        for name in ["manifest.json", "sysroot"] {
            try fm.createSymbolicLink(atPath: helpers.appendingPathComponent(name).path,
                withDestinationPath: "../../Resources/toolchain/" + name)
        }
        let clang = resources.appendingPathComponent("bin/clang")
        try fm.createSymbolicLink(atPath: clang.path, withDestinationPath: "../../../Helpers/toolchain/bin/clang")
        try check(try HermeticToolchain.compilerDataRoot(helpers, bundle: bundle).path == resources.path,
                  "dependency-checking compiler uses regular SDK data from the same bundle")
        try check(try HermeticToolchain.compilerDataRoot(resources, bundle: bundle).path == resources.path,
                  "regular SDK root is unchanged")
        let external = tmp.appendingPathComponent("external")
        try populateToolchain(at: external)
        try check(try HermeticToolchain.compilerDataRoot(external, bundle: bundle).path == external.path,
                  "an explicitly discovered standalone toolchain is unchanged")
        try fm.removeItem(at: clang)
        try fm.createSymbolicLink(at: clang, withDestinationURL: external.appendingPathComponent("bin/clang"))
        try checkThrows("substituted Resources compiler is refused") {
            _ = try HermeticToolchain.compilerDataRoot(helpers, bundle: bundle)
        }
        try fm.removeItem(at: clang)
        try fm.createSymbolicLink(atPath: clang.path, withDestinationPath: "../../../Helpers/toolchain/bin/clang")
        let sysroot = resources.appendingPathComponent("sysroot")
        try fm.removeItem(at: sysroot)
        try fm.createSymbolicLink(at: sysroot, withDestinationURL: external.appendingPathComponent("sysroot"))
        try checkThrows("SDK data link outside the bundle is refused") {
            _ = try HermeticToolchain.compilerDataRoot(helpers, bundle: bundle)
        }
        try fm.removeItem(at: sysroot)
        try fm.createDirectory(at: sysroot, withIntermediateDirectories: true)
        try fm.removeItem(at: helpers.appendingPathComponent("manifest.json"))
        try fm.createSymbolicLink(at: helpers.appendingPathComponent("manifest.json"), withDestinationURL: external.appendingPathComponent("manifest.json"))
        try checkThrows("a different toolchain's manifest cannot authorize SDK remapping") {
            _ = try HermeticToolchain.compilerDataRoot(helpers, bundle: bundle)
        }
        try fm.removeItem(at: helpers.appendingPathComponent("manifest.json"))
        try fm.createSymbolicLink(atPath: helpers.appendingPathComponent("manifest.json").path,
            withDestinationPath: "../../Resources/toolchain/manifest.json")
        let manifest = resources.appendingPathComponent("manifest.json")
        let manifestData = try Data(contentsOf: manifest)
        try fm.removeItem(at: manifest)
        try checkThrows("missing SDK manifest is refused") {
            _ = try HermeticToolchain.compilerDataRoot(helpers, bundle: bundle)
        }
        try manifestData.write(to: manifest)
        try fm.removeItem(at: helpers.appendingPathComponent("bin/clang"))
        try fm.createSymbolicLink(at: helpers.appendingPathComponent("bin/clang"), withDestinationURL: external.appendingPathComponent("bin/clang"))
        try checkThrows("matching links cannot substitute an external compiler") {
            _ = try HermeticToolchain.compilerDataRoot(helpers, bundle: bundle)
        }
    }

    private struct AssertionFailure: Error, CustomStringConvertible {
        let message: String
        var description: String { message }
    }

    private static func check(
        _ condition: @autoclosure () throws -> Bool,
        _ message: @autoclosure () -> String,
        file: StaticString = #file,
        line: UInt = #line
    ) throws {
        if try condition() {
            checksPassed += 1
        } else {
            throw AssertionFailure(message: "\(file):\(line): assertion failed: \(message())")
        }
    }

    private static func checkThrows(
        _ message: String,
        file: StaticString = #file,
        line: UInt = #line,
        _ body: () throws -> Void
    ) throws {
        do {
            try body()
        } catch {
            checksPassed += 1
            return
        }
        throw AssertionFailure(message: "\(file):\(line): expected error: \(message)")
    }

    private static func makeTempDir(tag: String) throws -> URL {
        let dir = FileManager.default.temporaryDirectory
            .appendingPathComponent("violet-tc-host-\(tag)-\(UUID().uuidString)", isDirectory: true)
        try FileManager.default.createDirectory(at: dir, withIntermediateDirectories: true)
        return dir
    }

    private static func manifestJSON(
        schemaVersion: Any = 1,
        arch: String = "arm64",
        rustVersion: String = "1.91.1",
        llvmVersion: String = "19.0.1",
        pythonVersion: String = "3.12",
        muslVersion: String = "1.2.5",
        tools: [String: String]? = nil,
        paths: [String: String]? = nil
    ) throws -> Data {
        let defaultTools = Dictionary(
            uniqueKeysWithValues: HermeticToolchain.requiredExecutables.map { ($0, "bin/\($0)") }
        )
        var obj: [String: Any] = [
            "schema_version": schemaVersion,
            "arch": arch,
            "rust_version": rustVersion,
            "llvm_version": llvmVersion,
            "python_version": pythonVersion,
            "musl_version": muslVersion,
            "tools": tools ?? defaultTools,
        ]
        if let paths {
            obj["paths"] = paths
        }
        return try JSONSerialization.data(withJSONObject: obj, options: [.sortedKeys])
    }

    private static func populateToolchain(at root: URL, rustVersion: String = "1.91.1", includeAll: Bool = true) throws {
        let fm = FileManager.default
        let bin = root.appendingPathComponent("bin", isDirectory: true)
        try fm.createDirectory(at: bin, withIntermediateDirectories: true)
        for name in HermeticToolchain.requiredExecutables {
            let exe = bin.appendingPathComponent(name)
            try Data("#!/bin/sh\nexit 0\n".utf8).write(to: exe)
            try fm.setAttributes([.posixPermissions: 0o755], ofItemAtPath: exe.path)
        }
        if includeAll {
            let libc = root.appendingPathComponent(HermeticToolchain.muslLibc)
            try fm.createDirectory(at: libc.deletingLastPathComponent(), withIntermediateDirectories: true)
            try Data("!<arch>\n".utf8).write(to: libc)

            let tbd = root.appendingPathComponent(HermeticToolchain.tbdSystem)
            try fm.createDirectory(at: tbd.deletingLastPathComponent(), withIntermediateDirectories: true)
            try Data("--- !tapi-tbd\n".utf8).write(to: tbd)

            let cargoHome = root.appendingPathComponent(HermeticToolchain.cargoHome, isDirectory: true)
            try fm.createDirectory(at: cargoHome, withIntermediateDirectories: true)
            try Data("[net]\noffline = true\n".utf8).write(to: cargoHome.appendingPathComponent("config.toml"))
        }
        let manifest = try manifestJSON(rustVersion: rustVersion)
        try manifest.write(to: root.appendingPathComponent("manifest.json"))
    }

    // MARK: - 1. Manifest Validation

    private static func testManifestValidation() throws {
        let valid = try HermeticToolchainManifest.parse(try manifestJSON())
        try check(valid.schemaVersion == 1, "schemaVersion == 1")
        try check(valid.arch == "arm64", "arch == arm64")
        try check(valid.rustVersion == "1.91.1", "rustVersion parsed")
        try check(valid.summary == "Rust 1.91.1 + Clang 19 + musl 1.2.5", "summary matches expected format")

        // Also supports camelCase keys.
        let camelData = try JSONSerialization.data(withJSONObject: [
            "schemaVersion": 1,
            "arch": "arm64",
            "rustVersion": "1.91.1",
            "llvmVersion": "19.0.1",
            "pythonVersion": "3.12.8",
            "muslVersion": "1.2.5",
            "tools": ["clang": "bin/clang"],
        ])
        let camel = try HermeticToolchainManifest.parse(camelData)
        try check(camel.pythonVersion == "3.12.8", "camelCase manifest keys accepted")

        try checkThrows("bad JSON") {
            _ = try HermeticToolchainManifest.parse(Data("{not json".utf8))
        }
        try checkThrows("wrong schemaVersion") {
            _ = try HermeticToolchainManifest.parse(try manifestJSON(schemaVersion: 2))
        }
        try checkThrows("boolean schemaVersion") {
            _ = try HermeticToolchainManifest.parse(try manifestJSON(schemaVersion: true))
        }
        try checkThrows("wrong arch") {
            _ = try HermeticToolchainManifest.parse(try manifestJSON(arch: "x86_64"))
        }
        try checkThrows("traversal in tools path") {
            _ = try HermeticToolchainManifest.parse(try manifestJSON(tools: ["clang": "../clang"]))
        }
        try checkThrows("absolute path in tools") {
            _ = try HermeticToolchainManifest.parse(try manifestJSON(tools: ["clang": "/usr/bin/clang"]))
        }
    }

    // MARK: - 2. Discovery Priority & Verification

    private static func testDiscoveryPriorityAndVerification() throws {
        let tmp = try makeTempDir(tag: "discover")
        defer { try? FileManager.default.removeItem(at: tmp) }
        let fm = FileManager.default

        let envRoot = tmp.appendingPathComponent("env-tc", isDirectory: true)
        let bundleURL = tmp.appendingPathComponent("Violet Agent.app", isDirectory: true)
        let bundleTC = bundleURL.appendingPathComponent("Contents/Helpers/toolchain", isDirectory: true)
        let bundleResourcesTC = bundleURL.appendingPathComponent("Contents/Resources/toolchain", isDirectory: true)
        let supportDir = tmp.appendingPathComponent("support", isDirectory: true)
        let supportTC = supportDir.appendingPathComponent("toolchain/active", isDirectory: true)
        let repoDir = tmp.appendingPathComponent("repo", isDirectory: true)
        let repoTC = repoDir.appendingPathComponent("build/toolchain/staged", isDirectory: true)

        try populateToolchain(at: envRoot, rustVersion: "1.91.1-env")
        // Split bundle layout: executables in Helpers, data symlinked into Contents/Resources/toolchain.
        try populateToolchain(at: bundleTC, rustVersion: "1.91.1-bundle", includeAll: false)
        try fm.createDirectory(at: bundleResourcesTC.appendingPathComponent("sysroot/aarch64-unknown-linux-musl/lib"), withIntermediateDirectories: true)
        try Data("!<arch>\n".utf8).write(to: bundleResourcesTC.appendingPathComponent("sysroot/aarch64-unknown-linux-musl/lib/libc.a"))
        try fm.createDirectory(at: bundleResourcesTC.appendingPathComponent("sdk/macosx-tbd/usr/lib"), withIntermediateDirectories: true)
        try Data("--- !tapi-tbd\n".utf8).write(to: bundleResourcesTC.appendingPathComponent("sdk/macosx-tbd/usr/lib/libSystem.B.tbd"))
        try fm.createDirectory(at: bundleResourcesTC.appendingPathComponent("cargo-home"), withIntermediateDirectories: true)
        try fm.createSymbolicLink(atPath: bundleTC.appendingPathComponent("sysroot").path, withDestinationPath: "../../Resources/toolchain/sysroot")
        try fm.createSymbolicLink(atPath: bundleTC.appendingPathComponent("sdk").path, withDestinationPath: "../../Resources/toolchain/sdk")
        try fm.createSymbolicLink(atPath: bundleTC.appendingPathComponent("cargo-home").path, withDestinationPath: "../../Resources/toolchain/cargo-home")

        try populateToolchain(at: supportTC, rustVersion: "1.91.1-support")
        try populateToolchain(at: repoTC, rustVersion: "1.91.1-repo")

        // 1) VIOLET_TOOLCHAIN_DIR wins.
        let tc1 = HermeticToolchain(fixed: HermeticToolchainContext(
            environment: ["VIOLET_TOOLCHAIN_DIR": envRoot.path],
            bundleURL: bundleURL, support: supportDir, repo: repoDir, hasLocalCheckout: true
        ))
        let d1 = tc1.discover()
        try check(d1?.source == .environment && d1?.manifest.rustVersion == "1.91.1-env", "env var takes highest priority")
        try check(tc1.verify().ok, "env toolchain verifies cleanly")

        // 2) App bundle Helpers/toolchain wins next (including split symlinked data).
        let tc2 = HermeticToolchain(fixed: HermeticToolchainContext(
            environment: [:], bundleURL: bundleURL, support: supportDir, repo: repoDir, hasLocalCheckout: true
        ))
        let d2 = tc2.discover()
        try check(d2?.source == .appBundle && d2?.manifest.rustVersion == "1.91.1-bundle", "app bundle takes 2nd priority")
        try check(d2?.url.path == bundleTC.standardizedFileURL.path, "bundle root stays under Contents/Helpers/toolchain")
        try check(tc2.verify().ok, "split Helpers/Resources toolchain verifies cleanly")

        // 3) <support>/toolchain/active wins when bundle has no toolchain.
        let tc3 = HermeticToolchain(fixed: HermeticToolchainContext(
            environment: [:], bundleURL: tmp.appendingPathComponent("Empty.app"),
            support: supportDir, repo: repoDir, hasLocalCheckout: true
        ))
        let d3 = tc3.discover()
        try check(d3?.source == .support && d3?.manifest.rustVersion == "1.91.1-support", "support/toolchain/active takes 3rd priority")

        // 4) <repo>/build/toolchain/staged wins only when hasLocalCheckout is true.
        let emptySupport = tmp.appendingPathComponent("empty-support", isDirectory: true)
        let tc4 = HermeticToolchain(fixed: HermeticToolchainContext(
            environment: [:], bundleURL: nil, support: emptySupport, repo: repoDir, hasLocalCheckout: true
        ))
        try check(tc4.discover()?.source == .repoStaged, "repo staged takes 4th priority when hasLocalCheckout")

        let tcNoCheckout = HermeticToolchain(fixed: HermeticToolchainContext(
            environment: [:], bundleURL: nil, support: emptySupport, repo: repoDir, hasLocalCheckout: false
        ))
        try check(tcNoCheckout.discover() == nil, "repo staged ignored when hasLocalCheckout == false")

        // VIOLET_HERMETIC_TOOLCHAIN=0 disables discovery.
        let tcDisabled = HermeticToolchain(fixed: HermeticToolchainContext(
            environment: ["VIOLET_HERMETIC_TOOLCHAIN": "0", "VIOLET_TOOLCHAIN_DIR": envRoot.path],
            bundleURL: bundleURL, support: supportDir, repo: repoDir, hasLocalCheckout: true
        ))
        try check(tcDisabled.discover() == nil, "VIOLET_HERMETIC_TOOLCHAIN=0 disables discovery")

        // Verify reports missing executables and sysroot artifacts accurately.
        try fm.removeItem(at: envRoot.appendingPathComponent("bin/host-cc"))
        try fm.removeItem(at: envRoot.appendingPathComponent(HermeticToolchain.muslLibc))
        let broken = tc1.verify()
        try check(!broken.ok, "verify fails when host-cc and libc.a are missing")
        try check(broken.missing.contains("bin/host-cc"), "missing reports bin/host-cc")
        try check(broken.missing.contains(HermeticToolchain.muslLibc), "missing reports libc.a")
    }

    // MARK: - 3. Archive Install, SHA-256 & Rollback

    private static func testArchiveInstallSHA256AndRollback() throws {
        let tmp = try makeTempDir(tag: "install")
        defer { try? FileManager.default.removeItem(at: tmp) }
        let fm = FileManager.default

        let support = tmp.appendingPathComponent("support", isDirectory: true)
        let tc = HermeticToolchain(fixed: HermeticToolchainContext(
            environment: [:], bundleURL: nil, support: support, repo: nil, hasLocalCheckout: false
        ))

        // Build v1 archive with top-level folder wrapper.
        let srcV1 = tmp.appendingPathComponent("src-v1/toolchain-arm64", isDirectory: true)
        try populateToolchain(at: srcV1, rustVersion: "1.91.1-v1")
        let archiveV1 = tmp.appendingPathComponent("tc-v1.tar.gz")
        let tar1 = HermeticProcess.run("/usr/bin/tar", ["-czf", archiveV1.path, "-C", srcV1.deletingLastPathComponent().path, "toolchain-arm64"])
        try check(tar1.status == 0, "created v1 test tarball")
        let shaV1 = try HermeticToolchain.sha256Hex(of: archiveV1)

        let installedV1 = try tc.installToolchain(fromArchiveURL: archiveV1, expectedSHA256: shaV1)
        try check(installedV1.manifest.rustVersion == "1.91.1-v1", "installed v1 toolchain")
        try check(tc.verify().ok, "installed v1 verifies cleanly")

        // Build v2 archive and reject on wrong SHA-256 while preserving v1.
        let srcV2 = tmp.appendingPathComponent("src-v2", isDirectory: true)
        try populateToolchain(at: srcV2, rustVersion: "1.92.0-v2")
        let archiveV2 = tmp.appendingPathComponent("tc-v2.tar.gz")
        let tar2 = HermeticProcess.run("/usr/bin/tar", ["-czf", archiveV2.path, "-C", srcV2.path, "."])
        try check(tar2.status == 0, "created v2 test tarball")
        let shaV2 = try HermeticToolchain.sha256Hex(of: archiveV2)

        try checkThrows("mismatch sha256 fails install") {
            _ = try tc.installToolchain(fromArchiveURL: archiveV2, expectedSHA256: String(repeating: "0", count: 64))
        }
        try check(tc.discover()?.manifest.rustVersion == "1.91.1-v1", "v1 preserved after checksum mismatch")

        // Build incomplete archive (valid SHA-256, missing libc.a) and verify rollback preserves v1.
        let srcBroken = tmp.appendingPathComponent("src-broken", isDirectory: true)
        try populateToolchain(at: srcBroken, rustVersion: "1.93.0-broken", includeAll: false)
        let archiveBroken = tmp.appendingPathComponent("tc-broken.tar.gz")
        let tarBroken = HermeticProcess.run("/usr/bin/tar", ["-czf", archiveBroken.path, "-C", srcBroken.path, "."])
        try check(tarBroken.status == 0, "created broken test tarball")
        let shaBroken = try HermeticToolchain.sha256Hex(of: archiveBroken)

        try checkThrows("incomplete toolchain fails verification before swap") {
            _ = try tc.installToolchain(fromArchiveURL: archiveBroken, expectedSHA256: shaBroken)
        }
        try check(tc.discover()?.manifest.rustVersion == "1.91.1-v1", "v1 preserved after incomplete archive")

        // Install valid v2 archive atomically.
        let installedV2 = try tc.installToolchain(fromArchiveURL: archiveV2, expectedSHA256: shaV2)
        try check(installedV2.manifest.rustVersion == "1.92.0-v2", "atomic swap upgraded active toolchain to v2")
        try check(tc.discover()?.manifest.rustVersion == "1.92.0-v2", "discover returns v2 after swap")

        // Confirm no leftover staging directories remain.
        let tcDirEntries = try fm.contentsOfDirectory(atPath: support.appendingPathComponent("toolchain").path)
        try check(!tcDirEntries.contains { $0.hasPrefix(".staging-") || $0.hasPrefix(".previous-") }, "no leftover staging directories")

        // Non-https URL rejected.
        try checkThrows("http:// archive URL rejected") {
            _ = try tc.installToolchain(fromArchiveURL: URL(string: "http://example.com/toolchain.tar.xz")!, expectedSHA256: nil)
        }
    }

    // MARK: - 4. Stripped-Env buildEnvironment

    private static func testStrippedBuildEnvironment() throws {
        let tmp = try makeTempDir(tag: "env")
        defer { try? FileManager.default.removeItem(at: tmp) }
        let fm = FileManager.default

        let tcRoot = tmp.appendingPathComponent("tc", isDirectory: true)
        try populateToolchain(at: tcRoot)
        let support = tmp.appendingPathComponent("support", isDirectory: true)
        let workspace = tmp.appendingPathComponent("ws", isDirectory: true)

        // Case A: no host Xcode/CLT SDK -> injects SDKROOT=<tc>/sdk/macosx-tbd.
        let noHostSDK = HermeticToolchain(fixed: HermeticToolchainContext(
            environment: ["VIOLET_TOOLCHAIN_DIR": tcRoot.path],
            bundleURL: nil, support: support, repo: nil, hasLocalCheckout: false,
            hostSDKPaths: [tmp.appendingPathComponent("MissingSDK.sdk").path]
        ))
        let envNoSDK = noHostSDK.buildEnvironment(base: ["PATH": "/usr/bin:/bin"], workspace: workspace)
        let tcPath = tcRoot.standardizedFileURL.path
        try check(envNoSDK["VIOLET_TOOLCHAIN_DIR"] == tcPath, "VIOLET_TOOLCHAIN_DIR set")
        try check(envNoSDK["VIOLET_HOST_RUSTC"] == "\(tcPath)/bin/rustc", "VIOLET_HOST_RUSTC set")
        try check(envNoSDK["RUSTC"] == "\(tcPath)/bin/rustc", "RUSTC set")
        try check(envNoSDK["CARGO"] == "\(tcPath)/bin/cargo", "CARGO set")
        try check(envNoSDK["VIOLET_HOST_PYTHON"] == "\(tcPath)/bin/python3", "VIOLET_HOST_PYTHON set")
        try check(envNoSDK["PYTHONDONTWRITEBYTECODE"] == "1", "PYTHONDONTWRITEBYTECODE=1 set")
        try check(envNoSDK["CC_aarch64_unknown_linux_musl"] == "\(tcPath)/bin/clang", "CC_aarch64_unknown_linux_musl set")
        try check(envNoSDK["AR_aarch64_unknown_linux_musl"] == "\(tcPath)/bin/llvm-ar", "AR_aarch64_unknown_linux_musl set")
        try check(envNoSDK["CARGO_TARGET_AARCH64_UNKNOWN_LINUX_MUSL_LINKER"] == "\(tcPath)/bin/ld.lld", "musl linker set")
        try check(envNoSDK["CARGO_TARGET_AARCH64_APPLE_DARWIN_LINKER"] == "\(tcPath)/bin/host-cc", "darwin linker set")
        try check(envNoSDK["VIOLET_TOOLCHAIN_SDK"] == "\(tcPath)/sdk/macosx-tbd", "VIOLET_TOOLCHAIN_SDK set")
        try check(envNoSDK["SDKROOT"] == "\(tcPath)/sdk/macosx-tbd", "SDKROOT set when host SDK missing")
        try check(envNoSDK["VIOLET_AGENT_WORKSPACE"] == workspace.path, "VIOLET_AGENT_WORKSPACE set")
        try check(envNoSDK["PATH"] == "\(tcPath)/bin:/usr/bin:/bin", "tc/bin prepended to existing PATH")
        try check(envNoSDK["VIOLET_CAS_DIR"] == support.appendingPathComponent("build-cas").path, "VIOLET_CAS_DIR set under support")

        // Case B: host SDK exists -> SDKROOT stays untouched while VIOLET_TOOLCHAIN_SDK still points to .tbd stubs.
        let fakeHostSDK = tmp.appendingPathComponent("MacOSX.sdk", isDirectory: true)
        try fm.createDirectory(at: fakeHostSDK, withIntermediateDirectories: true)
        let withHostSDK = HermeticToolchain(fixed: HermeticToolchainContext(
            environment: ["VIOLET_TOOLCHAIN_DIR": tcRoot.path],
            bundleURL: nil, support: support, repo: nil, hasLocalCheckout: true,
            hostSDKPaths: [fakeHostSDK.path]
        ))
        let envHostSDK = withHostSDK.buildEnvironment(base: ["PATH": "/usr/bin:/bin"])
        try check(envHostSDK["SDKROOT"] == nil, "SDKROOT not overridden when host SDK exists")
        try check(envHostSDK["VIOLET_TOOLCHAIN_SDK"] == "\(tcPath)/sdk/macosx-tbd", "VIOLET_TOOLCHAIN_SDK still exposed")
        try check(envHostSDK["VIOLET_CAS_DIR"] == nil, "VIOLET_CAS_DIR not injected for local checkout")

        // Case C: no toolchain installed -> returns base untouched.
        let missingTC = HermeticToolchain(fixed: HermeticToolchainContext(
            environment: [:], bundleURL: nil, support: tmp.appendingPathComponent("nope"), repo: nil, hasLocalCheckout: false
        ))
        let base = ["PATH": "/usr/bin:/bin"]
        try check(missingTC.buildEnvironment(base: base) == base, "missing toolchain leaves base env untouched")
    }

    // MARK: - 5. OS Workspace Seeding, Read/Write/Reset & UserAppWorkspaceHelper

    private static func testOSWorkspaceAndUserAppStudio() throws {
        let tmp = try makeTempDir(tag: "workspace")
        defer { try? FileManager.default.removeItem(at: tmp) }
        let fm = FileManager.default

        let tcRoot = tmp.appendingPathComponent("tc", isDirectory: true)
        try populateToolchain(at: tcRoot)

        let stockRuntime = tmp.appendingPathComponent("Resources/violet-runtime", isDirectory: true)
        let homeApp = stockRuntime.appendingPathComponent("apps/open/home", isDirectory: true)
        let settingsApp = stockRuntime.appendingPathComponent("apps/open/settings", isDirectory: true)
        try fm.createDirectory(at: homeApp.appendingPathComponent("src"), withIntermediateDirectories: true)
        try fm.createDirectory(at: settingsApp.appendingPathComponent("src"), withIntermediateDirectories: true)
        try fm.createDirectory(at: stockRuntime.appendingPathComponent("tools/agent-example/stopwatch/src"), withIntermediateDirectories: true)
        try Data("// stock home\n".utf8).write(to: homeApp.appendingPathComponent("src/main.rs"))
        try Data("// stock helper\n".utf8).write(to: homeApp.appendingPathComponent("src/widgets.rs"))
        try Data("// stock settings\n".utf8).write(to: settingsApp.appendingPathComponent("src/main.rs"))
        try Data("#!/usr/bin/env python3\n".utf8).write(to: stockRuntime.appendingPathComponent("tools/violet_emu.py"))
        try Data("[package]\nname = \"stopwatch\"\nversion = \"0.1.0\"\n".utf8)
            .write(to: stockRuntime.appendingPathComponent("tools/agent-example/stopwatch/Cargo.toml"))
        try Data("Stopwatch\n".utf8)
            .write(to: stockRuntime.appendingPathComponent("tools/agent-example/stopwatch/app.txt"))
        try Data(#"violet::header(c, &fonts, "Stopwatch");"#.utf8)
            .write(to: stockRuntime.appendingPathComponent("tools/agent-example/stopwatch/src/main.rs"))

        let support = tmp.appendingPathComponent("support", isDirectory: true)
        let tc = HermeticToolchain(fixed: HermeticToolchainContext(
            environment: ["VIOLET_TOOLCHAIN_DIR": tcRoot.path],
            bundleURL: nil,
            support: support,
            repo: stockRuntime,
            hasLocalCheckout: false,
            stockRuntime: stockRuntime,
            workspaceTemplate: nil
        ))
        let os = tc.osWorkspace

        try check(os.canModify, "osWorkspace.canModify is true with stockRuntime")
        try check(!os.isSeeded, "os-workspace is lazily unseeded initially")
        try check(os.components() == ["home", "settings"], "lists editable apps/open components before seeding")
        try check(os.sourceFiles(component: "home") == ["src/main.rs", "src/widgets.rs"], "lists .rs files with src/main.rs first")
        try check(try os.read(component: "home", file: "src/main.rs") == "// stock home\n", "reads stock content lazily")
        try check(!os.isSeeded, "reading alone does not copy os-workspace")

        // Write triggers lazy APFS clone + cargo-home clone without mutating stockRuntime.
        try os.write(component: "home", file: "src/main.rs", contents: "// edited home\n")
        try check(os.isSeeded, "write lazily seeds os-workspace")
        try check(fm.fileExists(atPath: os.root.appendingPathComponent("build/cargo-home/config.toml").path), "cargo-home cloned into os-workspace/build/cargo-home")
        try check(try os.read(component: "home", file: "src/main.rs") == "// edited home\n", "reads edited source from os-workspace")
        try check(try String(contentsOf: homeApp.appendingPathComponent("src/main.rs"), encoding: .utf8) == "// stock home\n",
                  "bundled stock source stays unmodified")

        // Traversal and non-.rs writes blocked.
        try checkThrows("blocks .. traversal in file path") {
            try os.write(component: "home", file: "../evil.rs", contents: "bad")
        }
        try checkThrows("blocks non-.rs files") {
            try os.write(component: "home", file: "Cargo.toml", contents: "bad")
        }
        try checkThrows("blocks invalid component name") {
            try os.write(component: "../home", file: "src/main.rs", contents: "bad")
        }

        // Reset restores stock content cleanly.
        try os.reset(component: "home")
        try check(try os.read(component: "home", file: "src/main.rs") == "// stock home\n", "reset restores stock source")

        // UserAppWorkspaceHelper createApp/read/write.
        let ws = tmp.appendingPathComponent("studio-ws", isDirectory: true)
        try fm.createDirectory(at: ws, withIntermediateDirectories: true)
        try Data("[workspace]\nmembers = [\"apps/*\"]\n".utf8).write(to: ws.appendingPathComponent("Cargo.toml"))
        let studio = tc.userAppStudio
        let created = try studio.createApp(name: "counter", title: "Counter", in: ws)
        try check(created.name == "counter" && created.title == "Counter", "created counter app from template")
        try check(UserAppWorkspaceHelper.apps(in: ws).map(\.name) == ["counter"], "lists created studio app")
        let toml = try String(contentsOf: created.folder.appendingPathComponent("Cargo.toml"), encoding: .utf8)
        try check(toml.contains("name = \"counter\""), "Cargo.toml package name rewritten")
        try check(try studio.readMain(created).contains(#"violet::header(c, &fonts, "Counter");"#), "template header uses the new app title")
        try studio.writeMain(created, contents: "fn main() { /* counter */ }\n")
        try check(try studio.readMain(created) == "fn main() { /* counter */ }\n", "studio readMain/writeMain round-trip")
        try checkThrows("rejects duplicate app name") {
            _ = try studio.createApp(name: "counter", title: "Dup", in: ws)
        }
        try checkThrows("rejects invalid app name") {
            _ = try studio.createApp(name: "Bad Name!", title: "Bad", in: ws)
        }
    }

    // MARK: - 6. OS Workspace Stock Reset, Component Reset & Cache Preservation

    private static func testOSWorkspaceStockResetAndCachePreservation() throws {
        let tmp = try makeTempDir(tag: "ws-reset")
        defer { try? FileManager.default.removeItem(at: tmp) }
        let fm = FileManager.default

        let tcRoot = tmp.appendingPathComponent("tc", isDirectory: true)
        try populateToolchain(at: tcRoot)

        let stockRuntime = tmp.appendingPathComponent("Resources/violet-runtime", isDirectory: true)
        let homeApp = stockRuntime.appendingPathComponent("apps/open/home", isDirectory: true)
        let settingsApp = stockRuntime.appendingPathComponent("apps/open/settings", isDirectory: true)
        let libViolet = stockRuntime.appendingPathComponent("apps/lib/violet/src", isDirectory: true)
        try fm.createDirectory(at: homeApp.appendingPathComponent("src"), withIntermediateDirectories: true)
        try fm.createDirectory(at: settingsApp.appendingPathComponent("src"), withIntermediateDirectories: true)
        try fm.createDirectory(at: libViolet, withIntermediateDirectories: true)
        try fm.createDirectory(at: stockRuntime.appendingPathComponent("tools"), withIntermediateDirectories: true)
        try fm.createDirectory(at: stockRuntime.appendingPathComponent("build"), withIntermediateDirectories: true)

        try Data("[workspace]\nmembers = [\"open/home\"]\n".utf8).write(to: stockRuntime.appendingPathComponent("apps/Cargo.toml"))
        try Data("# stock lock\n".utf8).write(to: stockRuntime.appendingPathComponent("apps/Cargo.lock"))
        try Data("// stock home\n".utf8).write(to: homeApp.appendingPathComponent("src/main.rs"))
        try Data("// stock widgets\n".utf8).write(to: homeApp.appendingPathComponent("src/widgets.rs"))
        try Data("// stock settings\n".utf8).write(to: settingsApp.appendingPathComponent("src/main.rs"))
        try Data("// stock lib\n".utf8).write(to: libViolet.appendingPathComponent("lib.rs"))
        try Data("#!/usr/bin/env python3\n".utf8).write(to: stockRuntime.appendingPathComponent("tools/violet_emu.py"))
        try Data("STOCK_FONT_ATLAS".utf8).write(to: stockRuntime.appendingPathComponent("build/violet-font.bin"))

        let support = tmp.appendingPathComponent("support", isDirectory: true)
        let tc = HermeticToolchain(fixed: HermeticToolchainContext(
            environment: ["VIOLET_TOOLCHAIN_DIR": tcRoot.path],
            bundleURL: nil,
            support: support,
            repo: stockRuntime,
            hasLocalCheckout: false,
            stockRuntime: stockRuntime,
            workspaceTemplate: nil
        ))
        let os = tc.osWorkspace

        // 1. Unseeded workspace: resetToStock and resetComponentToStockIfManaged are strict no-ops.
        try check(!os.hasDirtyManagedSources(), "unseeded workspace is not dirty")
        try check(!os.hasDirtyComponentInManagedWorkspace("home"), "unseeded component is not dirty")
        try os.resetToStock()
        try check(!os.isSeeded, "resetToStock must NOT seed an unseeded workspace")
        try check(!(try os.resetComponentToStockIfManaged("home")), "unseeded component reset returns false")
        try check(!os.isSeeded, "component reset must NOT seed an unseeded workspace")

        // 2. Seed and dirty multiple files + add untracked files + populate build caches.
        try os.write(component: "home", file: "src/main.rs", contents: "// blue missions card\n")
        try os.write(component: "home", file: "src/blue_missions.rs", contents: "// untracked\n")
        try os.write(component: "settings", file: "src/main.rs", contents: "// dirty settings\n")
        try fm.removeItem(at: os.root.appendingPathComponent("apps/open/home/src/widgets.rs"))
        try Data("// hacked lib\n".utf8).write(to: os.root.appendingPathComponent("apps/lib/violet/src/lib.rs"))
        try Data("[workspace]\n# dirty\n".utf8).write(to: os.root.appendingPathComponent("apps/Cargo.toml"))
        try Data("BAD_FONT".utf8).write(to: os.root.appendingPathComponent("build/violet-font.bin"))
        let rogueApp = os.root.appendingPathComponent("apps/open/rogue/src", isDirectory: true)
        try fm.createDirectory(at: rogueApp, withIntermediateDirectories: true)
        try Data("fn main() {}\n".utf8).write(to: rogueApp.appendingPathComponent("main.rs"))
        try Data("// stray top file\n".utf8).write(to: os.root.appendingPathComponent("stray.rs"))

        let openCargoCache = os.root.appendingPathComponent("build/open-cargo/aarch64/emu-fast/home.rlib")
        let cargoHomeCache = os.root.appendingPathComponent("build/cargo-home/registry/cache/pkg.crate")
        let toolchainCache = os.root.appendingPathComponent("build/open-toolchain/relro-seal.o")
        let sel4Cache = os.root.appendingPathComponent("build/sel4/qemu-aarch64/initfs-build/cached.bin")
        let componentTargetCache = os.root.appendingPathComponent("apps/open/home/target/debug/deps/lib.rlib")
        let rootTargetCache = os.root.appendingPathComponent("target/cached-root.bin")
        for cacheFile in [openCargoCache, cargoHomeCache, toolchainCache, sel4Cache, componentTargetCache, rootTargetCache] {
            try fm.createDirectory(at: cacheFile.deletingLastPathComponent(), withIntermediateDirectories: true)
            try Data("CACHE:\(cacheFile.lastPathComponent)".utf8).write(to: cacheFile)
        }

        try check(os.hasDirtyManagedSources(), "dirty os-workspace must report hasDirtyManagedSources=true")
        try check(os.hasDirtyComponentInManagedWorkspace("home"), "dirty home must report dirty")
        try check(os.hasDirtyComponentInManagedWorkspace("settings"), "dirty settings must report dirty")

        // 3. Full resetToStock restores all tracked sources & deletes extra files while keeping ALL build caches.
        try os.resetToStock()
        try check(!os.hasDirtyManagedSources(), "resetToStock must clear hasDirtyManagedSources")
        try check(!os.hasDirtyComponentInManagedWorkspace("home"), "home clean after resetToStock")
        try check(!os.hasDirtyComponentInManagedWorkspace("settings"), "settings clean after resetToStock")
        try check(try os.read(component: "home", file: "src/main.rs") == "// stock home\n", "home main.rs restored")
        try check(try os.read(component: "home", file: "src/widgets.rs") == "// stock widgets\n", "deleted widgets.rs restored")
        try check(try os.read(component: "settings", file: "src/main.rs") == "// stock settings\n", "settings main.rs restored")
        try check(try String(contentsOf: os.root.appendingPathComponent("apps/lib/violet/src/lib.rs"), encoding: .utf8) == "// stock lib\n", "lib/violet restored")
        try check(try String(contentsOf: os.root.appendingPathComponent("apps/Cargo.toml"), encoding: .utf8) == "[workspace]\nmembers = [\"open/home\"]\n", "apps/Cargo.toml restored")
        try check(try String(contentsOf: os.root.appendingPathComponent("build/violet-font.bin"), encoding: .utf8) == "STOCK_FONT_ATLAS", "build/violet-font.bin restored")
        try check(!fm.fileExists(atPath: os.root.appendingPathComponent("apps/open/home/src/blue_missions.rs").path), "untracked source file removed")
        try check(!fm.fileExists(atPath: os.root.appendingPathComponent("apps/open/rogue").path), "untracked rogue app removed")
        try check(!fm.fileExists(atPath: os.root.appendingPathComponent("stray.rs").path), "stray top-level file removed")
        for cacheFile in [openCargoCache, cargoHomeCache, toolchainCache, sel4Cache, componentTargetCache, rootTargetCache] {
            try check(try String(contentsOf: cacheFile, encoding: .utf8) == "CACHE:\(cacheFile.lastPathComponent)",
                      "build cache preserved: \(cacheFile.lastPathComponent)")
        }

        // 4. Single-component resetComponentToStockIfManaged only resets the targeted component.
        try os.write(component: "home", file: "src/main.rs", contents: "// dirty home 2\n")
        try os.write(component: "home", file: "src/extra.rs", contents: "// extra\n")
        try os.write(component: "settings", file: "src/main.rs", contents: "// dirty settings 2\n")
        try check(try os.resetComponentToStockIfManaged("home"), "single-component reset returns true")
        try check(!os.hasDirtyComponentInManagedWorkspace("home"), "home clean after single-component reset")
        try check(os.hasDirtyComponentInManagedWorkspace("settings"), "settings edits preserved during single-component home reset")
        try check(!fm.fileExists(atPath: os.root.appendingPathComponent("apps/open/home/src/extra.rs").path), "extra.rs removed in reverted component")
        try check(fm.fileExists(atPath: componentTargetCache.path), "component target/ cache preserved")
        try check(fm.fileExists(atPath: openCargoCache.path), "open-cargo cache preserved")
        try check(!(try os.resetComponentToStockIfManaged("unknown_app")), "non-stock component reset returns false cleanly")

        // 5. Developer checkout (isCheckout == true): Stock OS / hot-swap rollback MUST NOT clobber uncommitted edits.
        let checkoutRepo = tmp.appendingPathComponent("dev-checkout", isDirectory: true)
        try fm.createDirectory(at: checkoutRepo.appendingPathComponent("apps/open/home/src"), withIntermediateDirectories: true)
        try fm.createDirectory(at: checkoutRepo.appendingPathComponent("tools"), withIntermediateDirectories: true)
        try Data("// committed home\n".utf8).write(to: checkoutRepo.appendingPathComponent("apps/open/home/src/main.rs"))
        try Data("#!/usr/bin/env python3\n".utf8).write(to: checkoutRepo.appendingPathComponent("tools/violet_emu.py"))
        _ = HermeticProcess.run("/usr/bin/git", ["-C", checkoutRepo.path, "init"])
        _ = HermeticProcess.run("/usr/bin/git", ["-C", checkoutRepo.path, "config", "user.email", "test@violet.local"])
        _ = HermeticProcess.run("/usr/bin/git", ["-C", checkoutRepo.path, "config", "user.name", "Tester"])
        _ = HermeticProcess.run("/usr/bin/git", ["-C", checkoutRepo.path, "add", "."])
        _ = HermeticProcess.run("/usr/bin/git", ["-C", checkoutRepo.path, "commit", "-m", "init"])
        try Data("// developer uncommitted WIP\n".utf8).write(to: checkoutRepo.appendingPathComponent("apps/open/home/src/main.rs"))
        try Data("// developer untracked file\n".utf8).write(to: checkoutRepo.appendingPathComponent("apps/open/home/src/wip.rs"))

        let checkoutTC = HermeticToolchain(fixed: HermeticToolchainContext(
            environment: ["VIOLET_TOOLCHAIN_DIR": tcRoot.path],
            bundleURL: nil,
            support: tmp.appendingPathComponent("checkout-support"),
            repo: checkoutRepo,
            hasLocalCheckout: true,
            stockRuntime: stockRuntime,
            workspaceTemplate: nil
        ))
        let osCheckout = checkoutTC.osWorkspace
        try check(osCheckout.isCheckout, "checkout context must have isCheckout=true")
        try check(!osCheckout.hasDirtyManagedSources(), "checkout never reports dirty managed sources")
        try check(!osCheckout.hasDirtyComponentInManagedWorkspace("home"), "checkout never reports dirty managed component")
        try osCheckout.resetToStock()
        try check(!(try osCheckout.resetComponentToStockIfManaged("home")), "checkout single-component managed reset returns false")
        try check(try String(contentsOf: checkoutRepo.appendingPathComponent("apps/open/home/src/main.rs"), encoding: .utf8) == "// developer uncommitted WIP\n",
                  "resetToStock must NEVER destroy uncommitted developer edits in checkout")
        try check(fm.fileExists(atPath: checkoutRepo.appendingPathComponent("apps/open/home/src/wip.rs").path),
                  "resetToStock must NEVER delete untracked developer files in checkout")

        // 6. Seeded workspace with stockRoot == nil.
        let noStockTC = HermeticToolchain(fixed: HermeticToolchainContext(
            environment: [:],
            bundleURL: nil,
            support: support,
            repo: nil,
            hasLocalCheckout: false,
            stockRuntime: nil,
            workspaceTemplate: nil
        ))
        let osNoStock = noStockTC.osWorkspace
        try check(!osNoStock.hasDirtyManagedSources(), "nil stockRoot safely reports false")
        try check(!(try osNoStock.resetComponentToStockIfManaged("home")), "nil stockRoot component reset returns false")
        try checkThrows("resetToStock throws unavailable when seeded workspace has nil stockRoot") {
            try osNoStock.resetToStock()
        }
    }

    // MARK: - 7. OS Workspace Sync Across App Upgrades

    private static func writeRuntimeFixture(at root: URL, files: [String: String], writeManifest: Bool) throws {
        let fm = FileManager.default
        if fm.fileExists(atPath: root.path) {
            try fm.removeItem(at: root)
        }
        try fm.createDirectory(at: root, withIntermediateDirectories: true)
        var hashes: [String: String] = [:]
        for (rel, body) in files {
            let dst = root.appendingPathComponent(rel)
            try fm.createDirectory(at: dst.deletingLastPathComponent(), withIntermediateDirectories: true)
            let data = Data(body.utf8)
            try data.write(to: dst)
            hashes[rel] = SHA256.hash(data: data).map { String(format: "%02x", $0) }.joined()
        }
        if writeManifest {
            var aggregate = SHA256()
            for rel in hashes.keys.sorted(by: { $0.utf8.lexicographicallyPrecedes($1.utf8) }) {
                aggregate.update(data: Data("F:\(rel):\(hashes[rel]!)\n".utf8))
            }
            let manifest: [String: Any] = [
                "schema_version": 1,
                "runtime_sha256": aggregate.finalize().map { String(format: "%02x", $0) }.joined(),
                "files": hashes,
            ]
            let json = try JSONSerialization.data(withJSONObject: manifest, options: [.prettyPrinted, .sortedKeys])
            try json.write(to: root.appendingPathComponent(".violet-runtime-manifest.json"))
        }
    }

    private static func readRelative(_ root: URL, _ rel: String) throws -> String {
        let data = try Data(contentsOf: root.appendingPathComponent(rel))
        return String(decoding: data, as: UTF8.self)
    }

    private static func makeWorkspaceToolchain(
        support: URL,
        stockRuntime: URL?,
        repo: URL?,
        hasLocalCheckout: Bool = false
    ) -> HermeticToolchain {
        HermeticToolchain(context: {
            HermeticToolchainContext(
                environment: [:],
                bundleURL: nil,
                support: support,
                repo: repo,
                hasLocalCheckout: hasLocalCheckout,
                stockRuntime: stockRuntime,
                workspaceTemplate: nil
            )
        })
    }

    private static func testOSWorkspaceSyncAcrossBundleUpgrades() throws {
        let fm = FileManager.default
        let tmp = try makeTempDir(tag: "os-sync")
        defer { try? fm.removeItem(at: tmp) }

        // A. Clean baselined v1 -> v2 upgrade via syncIfSeeded(): updates glide.rs, prunes stale home/src dirs, refreshes cargo-home, clears open-cargo.
        let supportA = tmp.appendingPathComponent("support-a", isDirectory: true)
        let tcDirA = supportA.appendingPathComponent("toolchain/active", isDirectory: true)
        try populateToolchain(at: tcDirA)
        try Data("[net]\noffline = true\n# v1\n".utf8).write(to: tcDirA.appendingPathComponent("cargo-home/config.toml"))

        let stockA = tmp.appendingPathComponent("stock-a/violet-runtime", isDirectory: true)
        try writeRuntimeFixture(at: stockA, files: [
            "tools/violet_emu.py": "# v1\n",
            "apps/Cargo.toml": "[workspace]\n# v1\n",
            "apps/lib/violet/src/lib.rs": "// lib v1\n",
            "apps/open/home/src/main.rs": "// home v1\n",
            "apps/open/home/src/glide.rs": "// v1 without top_chrome_rects\n",
            "apps/open/home/src/obsolete.rs": "// stale v1\n",
            "apps/open/home/src/legacy/nested.rs": "// stale nested\n",
            "apps/open/settings/src/main.rs": "// settings v1\n",
        ], writeManifest: true)

        let tcA = makeWorkspaceToolchain(support: supportA, stockRuntime: stockA, repo: stockA)
        let osA = tcA.osWorkspace
        try check(!(try osA.syncIfSeeded()), "syncIfSeeded is a no-op when unseeded")
        try check(!osA.isSeeded, "syncIfSeeded does not create os-workspace when unseeded")

        _ = try osA.ensureSeeded()
        try check(osA.isSeeded, "ensureSeeded seeds clean workspace")
        try check(fm.fileExists(atPath: osA.root.appendingPathComponent(".os-workspace-state.json").path), "writes baseline state file")
        try check((try readRelative(osA.root, "build/cargo-home/config.toml")).contains("# v1"), "seeds v1 cargo-home")

        let staleCargoArtifact = osA.cargoTargetDir.appendingPathComponent("aarch64-unknown-linux-musl/release/home")
        try fm.createDirectory(at: staleCargoArtifact.deletingLastPathComponent(), withIntermediateDirectories: true)
        try Data("stale-elf".utf8).write(to: staleCargoArtifact)

        // Upgrade bundled runtime + toolchain to v2
        try writeRuntimeFixture(at: stockA, files: [
            "tools/violet_emu.py": "# v2\n",
            "apps/Cargo.toml": "[workspace]\n# v2\n",
            "apps/lib/violet/src/lib.rs": "// lib v2\n",
            "apps/open/home/src/main.rs": "// home v2\n",
            "apps/open/home/src/glide.rs": "pub fn top_chrome_rects() {}\n",
            "apps/open/home/src/new_mod.rs": "// v2 module\n",
            "apps/open/settings/src/main.rs": "// settings v2\n",
        ], writeManifest: true)
        try Data("[net]\noffline = true\n# v2\n".utf8).write(to: tcDirA.appendingPathComponent("cargo-home/config.toml"))

        try check(try osA.syncIfSeeded(), "syncIfSeeded syncs stale baselined workspace")
        try check(try osA.read(component: "home", file: "src/glide.rs") == "pub fn top_chrome_rects() {}\n", "updates glide.rs cleanly")
        try check(try osA.read(component: "home", file: "src/new_mod.rs") == "// v2 module\n", "adds new home/src file")
        try check(!fm.fileExists(atPath: osA.root.appendingPathComponent("apps/open/home/src/obsolete.rs").path), "removes obsolete home/src file")
        try check(!fm.fileExists(atPath: osA.root.appendingPathComponent("apps/open/home/src/legacy").path), "prunes empty obsolete directories")
        try check(!fm.fileExists(atPath: osA.cargoTargetDir.path), "clears stale build/open-cargo target cache on sync")
        try check((try readRelative(osA.root, "build/cargo-home/config.toml")).contains("# v2"), "refreshes build/cargo-home from upgraded toolchain")
        try check(!(try osA.syncIfSeeded()), "second syncIfSeeded returns false when already up to date")

        // B. 3-way sync with user edits (and without .violet-runtime-manifest.json via CryptoKit fallback) + reset(component:).
        let supportB = tmp.appendingPathComponent("support-b", isDirectory: true)
        let tcDirB = supportB.appendingPathComponent("toolchain/active", isDirectory: true)
        try populateToolchain(at: tcDirB)
        let stockB = tmp.appendingPathComponent("stock-b/violet-runtime", isDirectory: true)
        try writeRuntimeFixture(at: stockB, files: [
            "tools/violet_emu.py": "# v1\n",
            "apps/Cargo.toml": "[workspace]\n# v1\n",
            "apps/lib/violet/src/lib.rs": "// lib v1\n",
            "apps/open/home/src/main.rs": "// home v1\n",
            "apps/open/home/src/glide.rs": "// glide v1\n",
            "apps/open/home/src/stale_unmodified.rs": "// remove me\n",
            "apps/open/home/src/stale_edited.rs": "// obsolete baseline\n",
            "apps/open/settings/src/main.rs": "// settings v1\n",
        ], writeManifest: false)

        let osB = makeWorkspaceToolchain(support: supportB, stockRuntime: stockB, repo: stockB).osWorkspace
        try osB.write(component: "home", file: "src/main.rs", contents: "// user custom home main\n")
        try osB.write(component: "home", file: "src/user_added.rs", contents: "// user added module\n")
        try osB.write(component: "home", file: "src/stale_edited.rs", contents: "// user kept obsolete file\n")
        try osB.write(component: "settings", file: "src/main.rs", contents: "// user custom settings\n")
        try fm.createDirectory(at: osB.cargoTargetDir, withIntermediateDirectories: true)
        try Data("old-obj".utf8).write(to: osB.cargoTargetDir.appendingPathComponent("home.o"))

        try writeRuntimeFixture(at: stockB, files: [
            "tools/violet_emu.py": "# v2\n",
            "apps/Cargo.toml": "[workspace]\n# v2\n",
            "apps/lib/violet/src/lib.rs": "// lib v2\n",
            "apps/open/home/src/main.rs": "// home v2\n",
            "apps/open/home/src/glide.rs": "pub fn top_chrome_rects() {}\n",
            "apps/open/home/src/v2_added.rs": "// added in v2\n",
            "apps/open/settings/src/main.rs": "// settings v2\n",
        ], writeManifest: false)

        _ = try osB.ensureSeeded()
        try check(try osB.read(component: "home", file: "src/main.rs") == "// user custom home main\n", "3-way sync preserves user edit to home/src/main.rs")
        try check(try osB.read(component: "home", file: "src/user_added.rs") == "// user added module\n", "3-way sync preserves user-added file")
        try check(try osB.read(component: "home", file: "src/stale_edited.rs") == "// user kept obsolete file\n", "3-way sync preserves edited upstream-removed file")
        try check(!fm.fileExists(atPath: osB.root.appendingPathComponent("apps/open/home/src/stale_unmodified.rs").path), "3-way sync removes unmodified upstream-deleted file")
        try check(try osB.read(component: "home", file: "src/glide.rs") == "pub fn top_chrome_rects() {}\n", "3-way sync updates unmodified glide.rs via CryptoKit fallback")
        try check(try osB.read(component: "home", file: "src/v2_added.rs") == "// added in v2\n", "3-way sync adds new v2 stock file")
        try check(try readRelative(osB.root, "apps/lib/violet/src/lib.rs") == "// lib v2\n", "3-way sync updates shared violet crate")
        try check(try readRelative(osB.root, "apps/Cargo.toml") == "[workspace]\n# v2\n", "3-way sync updates apps/Cargo.toml")
        try check(!fm.fileExists(atPath: osB.cargoTargetDir.path), "3-way sync clears build/open-cargo")

        // reset(component:) also refreshes stale shared files and clears build/open-cargo while keeping sibling component edits.
        try Data("// locally dirty shared lib\n".utf8).write(to: osB.root.appendingPathComponent("apps/lib/violet/src/lib.rs"))
        try Data("// stale extra shared\n".utf8).write(to: osB.root.appendingPathComponent("tools/stale_helper.py"))
        try fm.createDirectory(at: osB.cargoTargetDir, withIntermediateDirectories: true)
        try Data("cached".utf8).write(to: osB.cargoTargetDir.appendingPathComponent("stale"))
        try osB.reset(component: "home")
        try check(try osB.read(component: "home", file: "src/main.rs") == "// home v2\n", "reset restores stock home/src/main.rs")
        try check(!fm.fileExists(atPath: osB.root.appendingPathComponent("apps/open/home/src/user_added.rs").path), "reset removes user-added file inside reset component")
        try check(try readRelative(osB.root, "apps/lib/violet/src/lib.rs") == "// lib v2\n", "reset refreshes shared apps/lib/violet")
        try check(!fm.fileExists(atPath: osB.root.appendingPathComponent("tools/stale_helper.py").path), "reset cleans stale shared files")
        try check(try osB.read(component: "settings", file: "src/main.rs") == "// user custom settings\n", "reset preserves sibling component edits")
        try check(!fm.fileExists(atPath: osB.cargoTargetDir.path), "reset clears build/open-cargo")

        // C. Legacy un-baselined os-workspace (without .os-workspace-state.json)
        // C1: differing legacy files are archived to os-workspace-legacy-<stamp> and re-seeded cleanly.
        let supportC1 = tmp.appendingPathComponent("support-c1", isDirectory: true)
        let tcDirC1 = supportC1.appendingPathComponent("toolchain/active", isDirectory: true)
        try populateToolchain(at: tcDirC1)
        let legacyWS = supportC1.appendingPathComponent("os-workspace", isDirectory: true)
        try writeRuntimeFixture(at: legacyWS, files: [
            "tools/violet_emu.py": "# old\n",
            "apps/open/home/src/main.rs": "// old main\n",
            "apps/open/home/src/glide.rs": "// stale missing top_chrome_rects\n",
            "apps/open/home/src/deleted_upstream.rs": "// stale\n",
        ], writeManifest: false)
        let osC1 = makeWorkspaceToolchain(support: supportC1, stockRuntime: stockA, repo: stockA).osWorkspace
        try check(osC1.isSeeded, "legacy pre-manifest workspace starts seeded")
        _ = try osC1.ensureSeeded()
        let archives = ((try? fm.contentsOfDirectory(atPath: supportC1.path)) ?? []).filter { $0.hasPrefix("os-workspace-legacy-") }
        try check(archives.count == 1, "archives differing legacy workspace before re-seeding")
        if let archiveName = archives.first {
            let archiveURL = supportC1.appendingPathComponent(archiveName, isDirectory: true)
            try check(try readRelative(archiveURL, "apps/open/home/src/deleted_upstream.rs") == "// stale\n", "legacy archive retains old files")
        }
        try check(try osC1.read(component: "home", file: "src/glide.rs") == "pub fn top_chrome_rects() {}\n", "re-seeded workspace has latest glide.rs")
        try check(!fm.fileExists(atPath: osC1.root.appendingPathComponent("apps/open/home/src/deleted_upstream.rs").path), "re-seeded workspace has no stale legacy files")

        // C2: legacy un-baselined workspace matching stock records baseline in-place without archiving.
        let supportC2 = tmp.appendingPathComponent("support-c2", isDirectory: true)
        try fm.createDirectory(at: supportC2, withIntermediateDirectories: true)
        let matchingLegacy = supportC2.appendingPathComponent("os-workspace", isDirectory: true)
        try HermeticProcess.cloneTree(stockA, to: matchingLegacy)
        try? fm.removeItem(at: matchingLegacy.appendingPathComponent(".violet-runtime-manifest.json"))
        let osC2 = makeWorkspaceToolchain(support: supportC2, stockRuntime: stockA, repo: stockA).osWorkspace
        try check(try osC2.syncIfSeeded(), "records baseline for matching legacy workspace")
        let archivesC2 = ((try? fm.contentsOfDirectory(atPath: supportC2.path)) ?? []).filter { $0.hasPrefix("os-workspace-legacy-") }
        try check(archivesC2.isEmpty, "does not archive when legacy workspace already matches stock")
        try check(fm.fileExists(atPath: matchingLegacy.appendingPathComponent(".os-workspace-state.json").path), "writes baseline state file for matching legacy workspace")

        // D. stockRoot == nil leaves seeded workspace untouched.
        let supportD = tmp.appendingPathComponent("support-d", isDirectory: true)
        let wsD = supportD.appendingPathComponent("os-workspace", isDirectory: true)
        try writeRuntimeFixture(at: wsD, files: [
            "tools/violet_emu.py": "# standalone\n",
            "apps/open/home/src/main.rs": "// keep me\n",
        ], writeManifest: false)
        let osD = makeWorkspaceToolchain(support: supportD, stockRuntime: nil, repo: nil).osWorkspace
        try check(!(try osD.syncIfSeeded()), "syncIfSeeded is a no-op when stockRoot == nil")
        _ = try osD.ensureSeeded()
        try check(try osD.read(component: "home", file: "src/main.rs") == "// keep me\n", "ensureSeeded leaves seeded workspace untouched when stockRoot == nil")

    }
}
