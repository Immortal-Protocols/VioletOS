// Phone apps' requests to the model (VioletAgent/AppModel.swift), with a fake
// model: the queue, images arriving in pieces, the schema check and its one
// retry, cancels and a phone that goes away. make test-unit builds it with
// AppModel.swift alone.
import AppKit
import Foundation

final class FakeModel: AppAnswerer {
    var label: String { "fake" }
    var asked: [AppQuestion] = []
    var replies: [String] = []
    var pending: [(Result<String, AppModelError>) -> Void] = []
    var cancels = 0
    func answer(_ q: AppQuestion, done: @escaping (Result<String, AppModelError>) -> Void) -> () -> Void {
        asked.append(q)
        if !replies.isEmpty { done(.success(replies.removeFirst())) } else { pending.append(done) }
        return { self.cancels += 1 }
    }
    func stop() {}
}

func spin() { RunLoop.main.run(until: Date().addingTimeInterval(0.05)) }

func part(_ id: UInt32, _ index: UInt8, _ offset: UInt32, _ bytes: Data) -> Data {
    var d = Data()
    withUnsafeBytes(of: id.littleEndian) { d.append(contentsOf: $0) }
    d.append(index)
    withUnsafeBytes(of: offset.littleEndian) { d.append(contentsOf: $0) }
    return d + bytes
}

@main
enum AppModelHost {
    static func main() {
        // JSON in a reply, and the schema check.
        let macros: [String: Any] = ["type": "object", "required": ["kcal", "protein_g"], "additionalProperties": false,
                                     "properties": ["kcal": ["type": "number", "minimum": 0], "protein_g": ["type": "number"]]]
        precondition(AppModelText.json(in: "```json\n{\"kcal\": 210, \"protein_g\": 12}\n```") != nil)
        precondition(AppModelText.json(in: "Sure: {\"a\": \"}\"} done") as? [String: String] == ["a": "}"])
        precondition(AppModelText.json(in: "no json here") == nil)
        precondition(AppModelText.mismatch(["kcal": 210, "protein_g": 12.5], macros) == nil)
        precondition(AppModelText.mismatch(["kcal": 210], macros) == "$.protein_g is missing")
        precondition(AppModelText.mismatch(["kcal": -1, "protein_g": 1], macros) != nil)
        precondition(AppModelText.mismatch(["kcal": true, "protein_g": 1], macros) == "$.kcal should be number")
        precondition(AppModelText.mismatch(["kcal": 1, "protein_g": 1, "x": 1], macros) == "$.x is not allowed")
        precondition(AppModelText.mismatch([1, 2.5], ["type": "array", "items": ["type": "integer"]]) == "$[1] should be integer")
        precondition(AppModelText.strict(macros))
        precondition(!AppModelText.strict(["type": "object", "properties": ["a": ["type": "string"]]]))
        // The local model's request carries the schema rule and images as data URLs.
        let q = AppQuestion(app: "meals", system: "", prompt: "2 eggs", images: [("image/jpeg", Data([1, 2]))], schema: macros, maxTokens: nil)
        let body = ChatCompletionsAnswerer.body(q)
        let messages = body["messages"] as! [[String: Any]]
        precondition((messages[0]["content"] as! String).contains("JSON Schema"))
        precondition(((messages[1]["content"] as! [[String: Any]])[1]["image_url"] as! [String: String])["url"] == "data:image/jpeg;base64,AQI=")

        // The service.
        let service = AppModelService()
        let model = FakeModel()
        var sent: [[String: Any]] = []
        service.send = { sent.append($0) }
        service.make = { _ in model }
        service.receive(["t": "llm", "id": 1, "app": "meals", "prompt": "hi"], phone: "p")
        precondition(sent.last?["code"] as? String == "unavailable", "no backend yet")
        service.setBackend(.chat(port: 1))

        // A schema answer that is wrong once is asked again, then delivered as JSON.
        model.replies = ["about 200 calories", "{\"kcal\": 210, \"protein_g\": 12}"]
        service.receive(["t": "llm", "id": 2, "app": "meals", "prompt": "2 eggs", "schema": macros], phone: "p")
        spin()
        precondition(model.asked.count == 2 && model.asked[1].prompt.contains("rejected"), "\(model.asked.map(\.prompt))")
        let done = sent.last!
        precondition(done["t"] as? String == "llm_result" && done["ok"] as? Bool == true && (done["json"] as? [String: Any])?["kcal"] as? Int == 210, "\(done)")

        // Twice wrong: invalid.
        model.replies = ["nope", "still nope"]
        service.receive(["t": "llm", "id": 3, "app": "meals", "prompt": "x", "schema": macros], phone: "p")
        spin()
        precondition(sent.last?["code"] as? String == "invalid", "\(sent.last!)")

        // An image arrives in pieces; the question waits for all of it.
        let rgb = Data(repeating: 128, count: 4 * 2 * 3)
        model.asked.removeAll()
        model.replies = ["a grey square"]
        service.receive(["t": "llm", "id": 4, "app": "snap", "prompt": "what is this?",
                         "images": [["type": "rgb", "width": 4, "height": 2, "bytes": rgb.count]]], phone: "p")
        precondition(model.asked.isEmpty, "asked before the image arrived")
        service.part(part(4, 0, 0, rgb.prefix(10)))
        precondition(model.asked.isEmpty)
        service.part(part(4, 0, 10, rgb.dropFirst(10)))
        spin()
        precondition(model.asked.count == 1 && model.asked[0].images.first?.mime == "image/jpeg")
        precondition(NSBitmapImageRep(data: model.asked[0].images[0].data)?.pixelsWide == 4)
        precondition(sent.last?["text"] as? String == "a grey square")

        // One at a time: the second waits; a cancel of the running one moves on.
        model.asked.removeAll()
        service.receive(["t": "llm", "id": 5, "app": "a", "prompt": "one"], phone: "p")
        service.receive(["t": "llm", "id": 6, "app": "b", "prompt": "two"], phone: "p")
        precondition(model.asked.count == 1)
        service.cancel(id: 5, phone: "p")
        precondition(model.cancels == 1 && model.asked.count == 2 && model.asked[1].prompt == "two")
        model.pending.removeFirst()(.success("late answer to the cancelled one"))
        model.pending.removeFirst()(.success("two done"))
        spin()
        precondition(sent.last?["id"] as? Int == 6 && sent.last?["text"] as? String == "two done", "\(sent.last!)")

        // A phone that goes away takes its requests with it; a full queue is busy.
        for id in 10..<(10 + AppModelService.maxQueue) { service.receive(["t": "llm", "id": id, "app": "a", "prompt": "q"], phone: "p") }
        service.receive(["t": "llm", "id": 99, "app": "a", "prompt": "q"], phone: "p")
        precondition(sent.last?["code"] as? String == "busy")
        service.drop(phone: "p")
        let before = model.asked.count
        service.receive(["t": "llm", "id": 100, "app": "a", "prompt": "after"], phone: "q")
        precondition(model.asked.count == before + 1 && model.asked.last?.prompt == "after")

        // Off: refused.
        service.enabled = false
        service.receive(["t": "llm", "id": 101, "app": "a", "prompt": "q"], phone: "q")
        precondition(sent.last?["code"] as? String == "unavailable")
        print("app model host: ok")
    }
}
