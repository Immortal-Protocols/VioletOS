import Foundation

@main enum AppBundleDeliveryHost {
    static func main() throws {
        let data: Data
        if let path = CommandLine.arguments.dropFirst().first {
            data = try Data(contentsOf: URL(fileURLWithPath: path))
        } else {
            var fixture = Data(repeating: 0, count: 131_072)
            fixture.replaceSubrange(0..<8, with: AppBundleDelivery.magic)
            func set(_ offset: Int, _ value: UInt32) {
                for byte in 0..<4 { fixture[offset + byte] = UInt8(truncatingIfNeeded: value >> (8 * byte)) }
            }
            set(8, 1); set(12, 0); set(16, 1); set(20, 80); set(24, 16); set(36, 64); set(40, 4); set(44, UInt32(fixture.count))
            fixture.replaceSubrange(64..<68, with: Data("main".utf8))
            data = fixture
        }
        let digest = AppBundleDelivery.hash(data)
        let proof = AppBundleDelivery.VerifiedDeviceBuild(package: "dead-west", artifactSHA256: digest, architecture: "aarch64", profile: "release")
        func refusal(_ work: () throws -> Void) {
            do { try work(); fatalError("unsafe bundle transfer accepted") } catch {}
        }
        refusal { _ = try AppBundleDelivery.plan(data, package: "dead-west", supportsStreaming: true, proof: nil, piece: 14_336) }
        refusal { _ = try AppBundleDelivery.plan(data, package: "dead-west", supportsStreaming: false, proof: proof, piece: 14_336) }
        refusal { _ = try AppBundleDelivery.plan(data, package: "original", supportsStreaming: true, proof: proof, piece: 14_336) }
        let emulator = AppBundleDelivery.VerifiedDeviceBuild(package: "dead-west", artifactSHA256: digest, architecture: "aarch64", profile: "emu-fast")
        refusal { _ = try AppBundleDelivery.plan(data, package: "dead-west", supportsStreaming: true, proof: emulator, piece: 14_336) }
        let stream = try AppBundleDelivery.plan(data, package: "dead-west", supportsStreaming: true, proof: proof, piece: 14_336)
        let request = UUID()
        var pending = AppBundleDelivery.Pending(name: "dead-west", request: request, phone: "phone-a", stream: stream)
        func packet(_ offset: Int, id: UUID = request) -> [String: Any] {
            ["name": "dead-west", "stream": true, "request": id.uuidString, "offset": offset]
        }
        var wrongName = packet(0); wrongName["name"] = "original"
        precondition(pending.progress(wrongName, phone: "phone-a") == nil)
        precondition(pending.progress(packet(0), phone: "phone-b") == nil)
        precondition(pending.progress(packet(0, id: UUID()), phone: "phone-a") == nil)
        precondition(pending.progress(packet(1), phone: "phone-a") == nil)
        var approval = packet(data.count)
        approval["approval_pending"] = true
        precondition(pending.progress(approval, phone: "phone-a") == nil)
        var received = Data(), acknowledgements = 0, finished = false
        var maxOutstanding = 0
        var action = pending.progress(packet(0), phone: "phone-a")!
        while !finished {
            switch action {
            case .chunks(let chunks):
                precondition(!chunks.isEmpty && chunks.count <= 4)
                maxOutstanding = max(maxOutstanding, chunks.count)
                precondition(chunks.count == pending.stream.outstandingEnds.count)
                let end = chunks.last!.offset + chunks.last!.bytes.count
                // A future chunk not in this burst, and a non-boundary offset,
                // cannot grant credit even though both are within the archive.
                precondition(pending.progress(packet(end + 14_336), phone: "phone-a") == nil)
                precondition(pending.progress(packet(chunks[0].offset + 1), phone: "phone-a") == nil)
                for chunk in chunks {
                    precondition(chunk.offset == received.count && chunk.bytes.count <= 14_336 && !chunk.bytes.isEmpty)
                    received.append(chunk.bytes); acknowledgements += 1
                }
                // Return-path ACKs may reorder. A known later boundary proves
                // its prefix persisted, but cannot trigger another burst yet.
                if chunks.count > 1 {
                    let later = chunks[chunks.count - 2]
                    let offset = later.offset + later.bytes.count
                    guard case .chunks(let refill)? = pending.progress(packet(offset), phone: "phone-a") else { fatalError("valid cumulative ack refused") }
                    precondition(refill.isEmpty, "refilled before burst tail drained")
                    precondition(pending.stream.nextOffset == end)
                    for older in chunks.dropLast() {
                        precondition(pending.progress(packet(older.offset + older.bytes.count), phone: "phone-a") == nil,
                                     "old/reordered ACK replayed a side effect")
                    }
                }
                guard let next = pending.progress(packet(end), phone: "phone-a") else { fatalError("burst end did not advance") }
                precondition(pending.progress(packet(end), phone: "phone-a") == nil, "duplicate end replayed bytes or finish")
                action = next
            case .finish:
                precondition(received.count == data.count)
                finished = true
            case .waitForApproval: fatalError("ordinary ACK started approval")
            }
        }
        precondition(received == data && AppBundleDelivery.hash(received) == digest)
        precondition(maxOutstanding == min(4, acknowledgements))
        precondition(pending.stream.finished && pending.progress(packet(data.count), phone: "phone-a") == nil)
        var stale = approval
        stale["request"] = UUID().uuidString
        precondition(pending.progress(stale, phone: "phone-a") == nil)
        precondition(pending.progress(approval, phone: "phone-b") == nil)
        var short = approval
        short["offset"] = 0
        precondition(pending.progress(short, phone: "phone-a") == nil)
        precondition(!pending.waitingForApproval)
        guard case .waitForApproval? = pending.progress(approval, phone: "phone-a") else { fatalError("approval ignored") }
        precondition(pending.waitingForApproval)
        precondition(pending.progress(approval, phone: "phone-a") == nil, "duplicate extended the deadline")
        var late = packet(data.count)
        late["retry"] = true
        precondition(pending.progress(late, phone: "phone-a") == nil, "retry repeated finish during review")
        // Drop the ready and every burst-tail ACK once, as during a path
        // handoff. Periodic receiver progress must continue the same bytes.
        var recovering = AppBundleDelivery.Pending(name: "dead-west", request: request, phone: "phone-a", stream: stream)
        var recovered = Data()
        var recoveredFinish = false
        while !recoveredFinish {
            var retry = packet(recovered.count); retry["retry"] = true
            guard let next = recovering.progress(retry, phone: "phone-a") else { fatalError("lost ACK could not recover") }
            switch next {
            case .chunks(let chunks):
                precondition(!chunks.isEmpty)
                for chunk in chunks {
                    precondition(chunk.offset == recovered.count)
                    recovered.append(chunk.bytes)
                }
            case .finish: recoveredFinish = true
            case .waitForApproval: fatalError("retry started approval")
            }
        }
        precondition(recovered == data)
        // A lost finish control can be repeated only on the receiver's
        // explicit durable final retry, with matching peer/name/request.
        precondition(recovering.progress(packet(data.count), phone: "phone-a") == nil)
        var finalRetry = packet(data.count); finalRetry["retry"] = true
        guard case .finish? = recovering.progress(finalRetry, phone: "phone-a") else { fatalError("lost finish not recovered") }
        precondition(recovering.progress(finalRetry, phone: "phone-b") == nil)
        var staleFinal = finalRetry; staleFinal["request"] = UUID().uuidString
        precondition(recovering.progress(staleFinal, phone: "phone-a") == nil)
        recovering.stream.cancel()
        precondition(recovering.progress(finalRetry, phone: "phone-a") == nil)
        var cancelled = stream
        guard case .chunks(let first)? = cancelled.acknowledge(0) else { fatalError("missing initial window") }
        cancelled.cancel()
        precondition(cancelled.acknowledge(first[0].bytes.count) == nil)
        precondition(cancelled.acknowledge(0) == nil)
        var bad = data; bad[44] ^= 1
        let badProof = AppBundleDelivery.VerifiedDeviceBuild(package: "dead-west", artifactSHA256: AppBundleDelivery.hash(bad), architecture: "aarch64", profile: "release")
        refusal { _ = try AppBundleDelivery.plan(bad, package: "dead-west", supportsStreaming: true, proof: badProof, piece: 14_336) }
        // Ordinary Rust/C game outputs and Python use the same immutable bundle
        // layout as Preview, retaining the executable and its VMF1 permissions.
        var elf = Data(repeating: 0, count: 128)
        elf.replaceSubrange(0..<6, with: [127, 69, 76, 70, 2, 1]); elf[18] = 183
        let manifest = Data("caps: audio-out\n".utf8)
        var enveloped = elf; enveloped.append(manifest)
        enveloped.append(UInt8(manifest.count)); enveloped.append(0); enveloped.append(Data("VMF1".utf8))
        for (name, program) in [("flowerpod", enveloped), ("game", elf), ("tally", Data("#!/bin/python3\nprint('hello')\n".utf8))] {
            let legacy = try AppBundleDelivery.programTransfer(program, package: name, architecture: "aarch64", supportsStreaming: false)
            precondition(legacy.bytes == program && legacy.proof == nil)
            let transfer = try AppBundleDelivery.programTransfer(program, package: name, architecture: "aarch64", supportsStreaming: true)
            let expected = try EmulatorVBDL1.packSingleApp(name: name, binaryData: program)
            precondition(transfer.bytes == expected)
            precondition(transfer.proof?.artifactSHA256 == AppBundleDelivery.hash(transfer.bytes))
            precondition(transfer.bytes.range(of: Data(("bin/" + name).utf8)) != nil)
            let (payload, permissions) = EmulatorVBDL1.stripVMF1Trailer(program)
            precondition(transfer.bytes.range(of: payload) != nil)
            if let permissions { precondition(transfer.bytes.range(of: Data(permissions.utf8)) != nil) }
            _ = try AppBundleDelivery.plan(transfer.bytes, package: name, supportsStreaming: true, proof: transfer.proof, piece: 14_336)
        }
        refusal { _ = try AppBundleDelivery.programTransfer(data, package: "archive", architecture: "aarch64", supportsStreaming: false) }
        refusal { _ = try AppBundleDelivery.programTransfer(data, package: "archive", architecture: "aarch64", supportsStreaming: true) }
        for streaming in [false, true] {
            refusal { _ = try AppBundleDelivery.programTransfer(elf, package: "oldphone", architecture: "aarch32", supportsStreaming: streaming) }
        }
        var elf32 = elf; elf32[4] = 1; elf32[18] = 40
        let legacy32 = try AppBundleDelivery.programTransfer(elf32, package: "oldphone", architecture: "aarch32", supportsStreaming: false)
        precondition(legacy32.bytes == elf32 && legacy32.proof == nil)
        let oldPhone = try AppBundleDelivery.programTransfer(elf32, package: "oldphone", architecture: "aarch32", supportsStreaming: true)
        _ = try AppBundleDelivery.plan(oldPhone.bytes, package: "oldphone", supportsStreaming: true, proof: oldPhone.proof, piece: 14_336)
        print("AppBundleDeliveryHost: \(data.count) exact bytes, SHA256 \(digest), \(acknowledgements) bounded chunks; stale/duplicate/target/identity/provenance/capability/cancel guards passed")
    }
}
