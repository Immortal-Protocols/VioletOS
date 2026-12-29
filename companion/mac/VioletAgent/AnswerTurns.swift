// Which answer something is of. All that Violet does because of one thing that was said or written is one answer, and every
// answer has a number that only grows: over assistants, workers and chats. The phone hears the number with everything that is of
// an answer (docs/agent-protocol.md, "Stop"), so that nothing of a stopped one is seen, heard or done there, however late it comes.
//
// The assistants know no such number. They name their answers in their own way (a worker counts from 1 each time it starts), or
// not at all.
import Foundation

struct AnswerTurns {
    /// the newest answer, up to which one they are stopped, and up to which one nothing is said aloud any more; 0: none yet
    private(set) var newest: UInt64 = 0
    private(set) var stopped: UInt64 = 0
    private(set) var quiet: UInt64 = 0
    private var names: [String: UInt64] = [:]
    /// whose a piece of speech is
    private var pieces: [UInt32: UInt64] = [:]

    /// Something was said or written: what comes now answers that.
    @discardableResult
    mutating func begin(_ name: String? = nil) -> UInt64 {
        newest += 1
        if let name { names[name] = newest }
        return newest
    }

    /// Everything ends: what is said, written, thought about and done.
    @discardableResult
    mutating func stop() -> UInt64 {
        (stopped, quiet) = (newest, newest)
        return newest
    }
    /// Only what is said aloud ends.
    @discardableResult
    mutating func hush() -> UInt64 {
        quiet = newest
        return newest
    }

    /// The answer that goes on now, or nil when the newest one was stopped.
    var going: UInt64? { newest > stopped || newest == 0 ? newest : nil }

    /// The answer an assistant's event is of. Nil: it was stopped, and the phone hears nothing of it.
    ///
    /// One nobody asked for (a finished task tells of itself) is an answer of its own. `late`: the assistant had not heard of the
    /// stop when it told this, so whatever it began there is stopped as well.
    mutating func of(_ event: [String: Any]) -> UInt64? {
        var name = event["id"].map { "\($0)" }
        if name?.isEmpty == true { name = nil }
        let turn: UInt64
        if event["kind"] as? String == "user_turn" { turn = begin(name) }
        else if let name { turn = names[name] ?? begin(name) }
        else { turn = newest }
        if event["late"] as? Bool == true { (stopped, quiet) = (max(stopped, turn), max(quiet, turn)) }
        return turn > stopped || turn == 0 ? turn : nil
    }

    /// The words of a piece of speech are known before its sound. Nil: nobody is to hear it.
    mutating func says(_ piece: UInt32, _ event: [String: Any]) -> UInt64? {
        let turn = of(event) ?? stopped
        note(piece, turn)
        return turn > quiet ? turn : nil
    }
    /// Sound came for a piece of speech. Nil: nobody is to hear it. `new`: the phone has not been told whose it is.
    ///
    /// Only an assistant whose pieces have no words of their own sends one that is not known, and it falls silent by itself when
    /// it is stopped: what it sends after that is new.
    mutating func sound(_ piece: UInt32) -> (turn: UInt64, new: Bool)? {
        if let turn = pieces[piece] { return turn > quiet ? (turn, false) : nil }
        let turn = newest > quiet ? newest : begin()
        note(piece, turn)
        return (turn, true)
    }
    private mutating func note(_ piece: UInt32, _ turn: UInt64) {
        if pieces.count > 200 { pieces = pieces.filter { $0.value + 4 > newest } }
        pieces[piece] = turn
    }

    /// Another assistant, or the same one started again: its names and pieces begin anew.
    mutating func forget() { (names, pieces) = ([:], [:]) }
}
