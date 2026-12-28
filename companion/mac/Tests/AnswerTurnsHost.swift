// Which answer something is of (AnswerTurns.swift), as the events of a worker, of Bro and of this Mac's own voice come in.
import Foundation

@main
struct AnswerTurnsHost {
    static func check(_ ok: Bool, _ what: String) {
        guard ok else { print("FAILED: \(what)"); exit(1) }
    }
    static func event(_ kind: String, _ id: Any? = nil, late: Bool = false) -> [String: Any] {
        var m: [String: Any] = ["kind": kind]
        if let id { m["id"] = id }
        if late { m["late"] = true }
        return m
    }

    static func main() {
        // what an answer is made of has its number
        var a = AnswerTurns()
        check(a.of(event("status")) == 0, "before anything was said")
        check(a.of(event("user_turn", 7)) == 1 && a.of(event("status")) == 1 && a.of(event("assistant_partial", 7)) == 1, "one answer")
        check(a.says(40, event("assistant_say", 7)) == 1, "its speech")
        check(a.sound(40)! == (1, false), "and the sound of it")
        check(a.going == 1, "it goes on")

        // stopped: nothing of it, however late, and by whatever name
        check(a.stop() == 1 && a.going == nil, "stopped")
        for kind in ["assistant_partial", "assistant_audio_start", "assistant_turn"] { check(a.of(event(kind, 7)) == nil, kind) }
        check(a.of(event("status")) == nil, "it still thinks")
        check(a.sound(40) == nil && a.says(41, event("assistant_say", 7)) == nil && a.sound(41) == nil, "its speech, also what is only said now")

        // the worker had begun another one before it heard of the stop
        check(a.of(event("user_turn", 8, late: true)) == nil && a.of(event("status")) == nil, "that one is stopped, too")
        check(a.says(42, event("assistant_say", 8)) == nil && a.sound(42) == nil, "and says nothing")
        check(a.of(event("assistant_turn", 9, late: true)) == nil && a.going == nil, "nor one that told of itself")

        // what is said next is new
        let next = a.of(event("user_turn", 10))
        check(next != nil && next! > a.stopped && a.going == next, "the next answer")
        check(a.says(43, event("assistant_say", 10)) == next && a.sound(43)! == (next!, false), "is heard")
        check(a.of(event("assistant_turn", 8)) == nil, "while the end of the old one still comes in")

        // quiet: the voice alone ends
        check(a.hush() == next && a.sound(43) == nil && a.says(44, event("assistant_say", 10)) == nil, "nothing is said aloud")
        check(a.of(event("assistant_partial", 10)) == next && a.going == next, "and its words go on")
        let reading = a.begin()
        check(a.sound(0x7000_0001)! == (reading, true) && a.sound(0x7000_0001)! == (reading, false), "what is read out next is heard, and told once")

        // a worker that starts again counts from 1: its names mean something else now
        a.stop()
        a.forget()
        check(a.of(event("assistant_turn", 7)) == reading + 1, "a finished task that tells of itself")
        // Bro's speech has no words of its own, and Bro is silent by itself after a stop: a new piece is a new answer
        a.stop()
        check(a.sound(12)!.turn > a.stopped, "new sound")
        // the memory of pieces stays small, and the last ones are in it
        for n in 0 ..< 5_000 { _ = a.says(UInt32(1000 + n), event("assistant_say", 100 + n / 3)) }
        check(a.sound(5_999)!.new == false && a.sound(5_998)!.new == false, "the last pieces are known")
        print("answer turns: ok")
    }
}
