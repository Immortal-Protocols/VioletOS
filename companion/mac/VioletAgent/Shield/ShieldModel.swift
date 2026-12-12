import CoreML
import Foundation
import Tokenizers

/// The student from tools/shield-trainer/train.py: frozen EmbeddingGemma 2
/// (text only, int8 weights, float32 compute; float16 breaks this model) and the
/// hybrid head. Everything runs on the phone; nothing leaves it.
// The engine serializes every inference call on modelQueue.
final class ShieldModel: @unchecked Sendable {
    let tokenizer: Tokenizer
    private let embedder: MLModel
    private let head: MLModel
    let computeUnits: String

    struct Scores {
        let verdict: [Float]
        let action: [Float]
        let tags: [Float]
        let embedding: [Float]
        let embedMs: Double
        let headMs: Double
        let tokens: Int
    }

    static func load(from bundle: Bundle = .main) async throws -> ShieldModel {
        guard let tokDir = bundle.url(forResource: "ShieldTokenizer", withExtension: nil),
              let embURL = bundle.url(forResource: "VioletShieldEmbedder", withExtension: "mlmodelc"),
              let headURL = bundle.url(forResource: "VioletShieldHead", withExtension: "mlmodelc") else {
            throw NSError(domain: "Shield", code: 1, userInfo: [NSLocalizedDescriptionKey: "model files missing from the app bundle (run tools/shield-trainer/train.py)"])
        }
        let tok = try await AutoTokenizer.from(modelFolder: tokDir)
        let cfg = MLModelConfiguration()
        #if targetEnvironment(simulator)
        // The Simulator has no Neural Engine. `-shieldComputeUnits gpu` tries the Mac's GPU.
        let gpu = AgentIsolation.defaults.string(forKey: "shieldComputeUnits") == "gpu"
        cfg.computeUnits = gpu ? .cpuAndGPU : .cpuOnly
        let units = gpu ? "CPU+GPU (Simulator)" : "CPU (Simulator)"
        #else
        // Float32 compute rules out the Neural Engine (float16 only); see docs/violet-shield-poc.md.
        cfg.computeUnits = .cpuAndGPU
        let units = "CPU+GPU"
        #endif
        let emb = try MLModel(contentsOf: embURL, configuration: cfg)
        let head = try MLModel(contentsOf: headURL, configuration: cfg)
        return ShieldModel(tokenizer: tok, embedder: emb, head: head, computeUnits: units)
    }

    private init(tokenizer: Tokenizer, embedder: MLModel, head: MLModel, computeUnits: String) {
        self.tokenizer = tokenizer
        self.embedder = embedder
        self.head = head
        self.computeUnits = computeUnits
    }

    func countTokens(_ text: String) -> Int {
        tokenizer.encode(text: text).count
    }

    func tokenIds(_ windowText: String) -> [Int] {
        Array(tokenizer.encode(text: ShieldSchema.taskPrefix + windowText).prefix(ShieldSchema.seqLen))
    }

    func embed(_ windowText: String) throws -> (embedding: [Float], tokens: Int, ms: Double) {
        let t0 = CFAbsoluteTimeGetCurrent()
        let ids = tokenIds(windowText)
        let n = ShieldSchema.seqLen
        let idArr = try MLMultiArray(shape: [1, NSNumber(value: n)], dataType: .int32)
        let maskArr = try MLMultiArray(shape: [1, NSNumber(value: n)], dataType: .int32)
        for i in 0..<n {
            idArr[i] = NSNumber(value: i < ids.count ? Int32(ids[i]) : 0)  // pad id 0, padded on the right
            maskArr[i] = NSNumber(value: i < ids.count ? 1 : 0)
        }
        let input = try MLDictionaryFeatureProvider(dictionary: ["input_ids": idArr, "attention_mask": maskArr])
        let out = try embedder.prediction(from: input)
        guard let e = out.featureValue(for: "embedding")?.multiArrayValue else { throw NSError(domain: "Shield", code: 2) }
        return (Self.floats(e), ids.count, (CFAbsoluteTimeGetCurrent() - t0) * 1000)
    }

    func score(embedding: [Float], side: [Float]) throws -> (verdict: [Float], action: [Float], tags: [Float]) {
        let e = try MLMultiArray(shape: [1, 768], dataType: .float32)
        for (i, v) in embedding.enumerated() { e[i] = NSNumber(value: v) }
        let s = try MLMultiArray(shape: [1, 9], dataType: .float32)
        for (i, v) in side.enumerated() { s[i] = NSNumber(value: v) }
        let out = try head.prediction(from: MLDictionaryFeatureProvider(dictionary: ["embedding": e, "side_features": s]))
        func get(_ name: String) -> [Float] { out.featureValue(for: name)?.multiArrayValue.map(Self.floats) ?? [] }
        return (get("verdict_probs"), get("action_probs"), get("tag_probs"))
    }

    static func floats(_ a: MLMultiArray) -> [Float] {
        (0..<a.count).map { Float(truncating: a[$0]) }
    }
}
