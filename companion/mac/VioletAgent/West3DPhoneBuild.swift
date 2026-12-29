import Foundation
import CryptoKit

/// Trusted packaging after the normal sandboxed agent_build.py has compiled the
/// registered West3D source. Never used for imported ELF/VBDL or Preview installs.
enum West3DPhoneBuild {
    static let recipe = "west3d-phone-v1"
    static let programBytes = 246_176
    static let programSHA256 = "3123f7607005e6ce9665d8abef6a2a698b90637394d398205978aaea84641b1e"

    static func verifyRecipe(in repo: URL) throws {
        for (path, expected) in [
            ("tools/agent_build.py", "da9c91633f4304d56fe5339e09241740194c98eb06c34270ce5b307414608589"),
            ("tools/violet_symbols.py", "dec68eaed3110f3477bf8567a97921f6b6a60d8b9f718d07ac74ae574ce4c7b2"),
            ("tools/west3d_build.py", "60cc343faf02fe1e9ecbd18cc60a182f0273928e9bfeb2a1f7d9f456cb1f82ca")
        ] {
            let file = repo.appendingPathComponent(path)
            guard file.resolvingSymlinksInPath().path == file.path,
                  AppBundleDelivery.hash(try Data(contentsOf: file)) == expected else { throw BuildCardHistory.Failure.changedSource }
        }
        // Match the recipe's production layout: this is a signed game resource,
        // not an editable/generated OS workspace input. The checkout fallback is
        // only the same digest-pinned resource used by local developer builds.
        let candidates = [Bundle.main.resourceURL?.appendingPathComponent("MacGames/west3d-kit.tar.gz"),
                          repo.appendingPathComponent("companion/mac/MacGames/west3d-kit.tar.gz")].compactMap { $0 }
        guard let kit = candidates.first(where: { FileManager.default.fileExists(atPath: $0.path) }),
              kit.resolvingSymlinksInPath().path == kit.path,
              AppBundleDelivery.hash(try Data(contentsOf: kit)) == "747120b600a487d11424b198518fef3e73af78568b022ebe01941bfb40000167" else {
            throw BuildCardHistory.Failure.changedSource
        }
    }

    static func verifiedProof(support: URL, package: String, bytes: Data) throws -> AppBundleDelivery.VerifiedDeviceBuild? {
        let history = BuildCardHistory(support: support, workspace: AgentIsolation.macBuildsDirectory(support: support),
                                       gitExecutable: BuildCardHistory.bundledGit())
        guard let receipt = try history.verifiedDeviceReceipt(package: package, bytes: bytes) else { return nil }
        return try proof(receipt)
    }

    static func package(compiled: Data, package: String) throws -> Data {
        let (elf, manifest) = EmulatorVBDL1.stripVMF1Trailer(compiled)
        guard package.range(of: "^[a-z0-9_-]{1,12}$", options: .regularExpression) != nil,
              elf.count >= 64, elf.starts(with: Data([127, 69, 76, 70, 2, 1])),
              elf[18] == 183, elf[19] == 0,
              manifest?.trimmingCharacters(in: .whitespacesAndNewlines) == "caps: audio-out",
              elf.range(of: Data(("/data/" + package + ".web").utf8)) != nil,
              elf.range(of: Data(("/data/" + package + ".new").utf8)) != nil else { throw BuildCardHistory.Failure.changedSource }
        for original in ["west3d", "dead-west"] where original != package {
            guard elf.range(of: Data(("/data/" + original + ".web").utf8)) == nil,
                  elf.range(of: Data(("/data/" + original + ".new").utf8)) == nil else { throw BuildCardHistory.Failure.changedSource }
        }
        var range = elf.startIndex..<elf.endIndex, matched = 0
        while let found = elf.range(of: Data("VKM".utf8), in: range) {
            if found.lowerBound + programBytes <= elf.count {
                let candidate = Data(elf[found.lowerBound..<(found.lowerBound + programBytes)])
                if AppBundleDelivery.hash(candidate) == programSHA256 { matched += 1 }
            }
            range = found.upperBound..<elf.endIndex
        }
        guard matched == 1 else { throw BuildCardHistory.Failure.changedSource }
        // Never take notice text or paths from an editable project.
        guard let root = Bundle.main.resourceURL?.appendingPathComponent("MacGames/Notices/West3D") else {
            throw BuildCardHistory.Failure.changedSource
        }
        func notice(_ name: String, _ expected: String) throws -> Data {
            let file = root.appendingPathComponent(name)
            guard file.resolvingSymlinksInPath().path == file.path,
                  let data = try? Data(contentsOf: file),
                  AppBundleDelivery.hash(data) == expected else { throw BuildCardHistory.Failure.changedSource }
            return data
        }
        return try EmulatorVBDL1.packSingleApp(name: package, binaryData: compiled, notices: (
            musl: notice("LICENSE-musl.txt", "f9bc4423732350eb0b3f7ed7e91d530298476f8fec0c6c427a1c04ade22655af"),
            rust: notice("LICENSE-rust.txt", "8d07f0c9c9966be0aaec4196d7863b56ade114e9714dbc31ebba576c0446d2fc"),
            dependencies: notice("NOTICES.txt", "dcbd520bd82931d95ab181bbcc0305a8b56450d1d1698ac2f7108a083a509843")
        ))
    }

    static func proof(_ receipt: BuildCardHistory.Receipt) throws -> AppBundleDelivery.VerifiedDeviceBuild {
        guard receipt.deviceBuild?.recipe == recipe else { throw AppBundleDelivery.Failure.missingProvenance }
        return .init(package: receipt.package, artifactSHA256: receipt.artifactSHA256, architecture: "aarch64", profile: "release")
    }
}
