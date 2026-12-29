"""Exercise the shipped queue methods with a small, offline Swift host."""
from pathlib import Path
import subprocess
import tempfile
import unittest


class ChatQueueTests(unittest.TestCase):
    def test_rejected_messages_stay_queued_after_provider_switch(self):
        source = (Path(__file__).resolve().parents[1] / 'VioletAgent/MacChat.swift').read_text()

        def method(signature):
            start = source.index(signature)
            opening = source.index('{', start)
            depth = 1
            pos = opening + 1
            while depth:
                depth += (source[pos] == '{') - (source[pos] == '}')
                pos += 1
            return source[start:pos].replace('private func', 'func')

        fixture = r'''
import Foundation
func verify(_ condition: Bool, _ message: String = "queue check failed") { if !condition { fputs(message + "\\n", stderr); exit(1) } }
struct Message: Equatable { var id = UUID(); var text: String; var images: [String] = [] }
struct Decision { var canSend = true }
struct Turn { var held = false; var steer = true; mutating func release() { held = false }; func canSteer(_ route: String) -> Bool { steer } }
final class Host {
    var queued: [Message] = []
    var answersLocally = false, localTurn = false, inTurn = false
    var decision = Decision(), turn = Turn()
    var listener: String? = nil
    enum Provider { case claude, other }
    var cloudProvider: Provider = .other
    var route = "claude", attempts = 0
    func send(_ message: Message) -> Bool { attempts += 1; return message.images.isEmpty || route == "chatgpt" }
    func sendLocal(_ message: Message) -> Bool { true }
'''
        fixture += method('    func sendNow(_ id: UUID)') + '\n' + method('    private func sendNext()') + '\n}\n'
        fixture += r'''
@main enum Check {
    static func main() {
        let picture = Message(text: "photo question", images: ["photo.png"])
        let text = Message(text: "ordinary text")
        let busy = Host()
        busy.cloudProvider = .claude
        busy.inTurn = true
        busy.queued = [picture, text]
        busy.sendNow(text.id)
        verify(busy.queued == [text, picture] && busy.attempts == 0, "Claude cannot steer a running prompt")
        busy.inTurn = false
        busy.sendNext()
        verify(busy.queued == [picture] && busy.attempts == 1, "Claude follow-up must dispatch once")
        for provider in ["claude", "antigravity"] {
            let h = Host(); h.route = provider; h.queued = [picture, text]
            h.sendNext()
            verify(h.queued == [picture, text] && h.attempts == 1, "automatic queue lost refused picture")
            h.sendNow(picture.id)
            verify(h.queued == [picture, text], "explicit queue send lost refused picture")
            h.route = "chatgpt"; h.sendNext()
            verify(h.queued == [text], "switching back must send photo once")
            h.sendNext(); verify(h.queued.isEmpty && h.attempts == 4)
            h.route = provider; h.queued = [text, picture]
            h.sendNow(picture.id)
            verify(h.queued == [text, picture], "rejection must preserve selected queue position")
            h.sendNow(text.id)
            verify(h.queued == [picture], "supported text should still send")
            h.turn.held = true; let attempts = h.attempts; h.sendNext()
            verify(h.attempts == attempts && h.queued == [picture], "held queue should not dispatch")
            h.queued = [text, picture]; h.inTurn = true; h.listener = "busy"
            h.sendNow(picture.id)
            verify(h.queued == [picture, text] && h.attempts == attempts, "busy explicit send should move message first")
        }
        print("Queue transitions passed for Claude, Antigravity and ChatGPT retry")
    }
}
'''
        with tempfile.TemporaryDirectory(prefix='violet-chat-queue-') as directory:
            source_path = Path(directory) / 'queue.swift'
            source_path.write_text(fixture)
            binary = Path(directory) / 'queue-host'
            subprocess.run(['swiftc', '-parse-as-library', str(source_path), '-o', str(binary)], check=True, capture_output=True, text=True, timeout=60)
            result = subprocess.run([str(binary)], check=True, capture_output=True, text=True, timeout=5)
            self.assertIn('Queue transitions passed', result.stdout)


if __name__ == '__main__':
    unittest.main()
