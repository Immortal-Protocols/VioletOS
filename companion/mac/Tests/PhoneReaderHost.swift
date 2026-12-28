// An answer read out by this Mac's own voice, as the phone gets it: pieces of 24 kHz sound a little ahead of what is heard,
// its end told once, and nothing more after a stop. Nothing is heard on the Mac.
import AVFoundation

@main enum PhoneReaderHost {
    static func check(_ ok: Bool, _ why: String) { if !ok { print("PhoneReaderHost: \(why)"); exit(1) } }

    /// The loudest sample of a piece.
    static func loud(_ d: Data) -> Int {
        d.withUnsafeBytes { raw in raw.bindMemory(to: Int16.self).map { abs(Int($0)) }.max() ?? 0 }
    }

    static func wait(_ seconds: Double, until done: () -> Bool) {
        let end = Date().addingTimeInterval(seconds)
        while !done(), Date() < end { RunLoop.main.run(until: Date().addingTimeInterval(0.02)) }
    }

    static func main() {
        check(PhoneReader.said(" It is **ready**: `tides`. ") == "It is ready: tides.", "marks of a page are not said")
        let reader = PhoneReader()
        var ends: [Bool] = []
        reader.read("  ** ** ", send: { _, _ in }, done: { ends.append($0) })
        check(ends == [false] && !reader.reading, "there is nothing to read")

        ends = []
        var pieces: [(UInt32, Data, Date)] = []
        let began = Date()
        reader.read("Maps was open for two hours.", send: { pieces.append(($0, $1, Date())) }, done: { ends.append($0) })
        wait(20) { !ends.isEmpty }
        if ends == [false], pieces.isEmpty {
            // (a Mac without any voice: a build machine)
            print("PhoneReaderHost: ok (this Mac has no voice)")
            return
        }
        check(ends == [true], "its end is told once: \(ends)")
        let bytes = pieces.reduce(0) { $0 + $1.1.count }
        let long = Double(bytes) / 2 / PhoneReader.rate
        check((0.8 ... 8).contains(long), "six words take \(long) s")
        check(Set(pieces.map(\.0)).count == 1 && pieces.allSatisfy { $0.1.count.isMultiple(of: 2) }, "one voice, whole samples")
        check(pieces.map { loud($0.1) }.max()! > 1000, "it can be heard")
        // (never more than a good second ahead: a stop is a stop)
        var sent = 0.0
        for (_, d, at) in pieces {
            sent += Double(d.count) / 2 / PhoneReader.rate
            check(sent < at.timeIntervalSince(pieces[0].2) + 1.7, "\(sent) s sent after \(at.timeIntervalSince(pieces[0].2)) s")
        }
        check(Date().timeIntervalSince(began) >= long, "its end is when it was heard, not when it was sent")

        (ends, pieces) = ([], [])
        reader.read("One. Two. Three. Four. Five. Six. Seven. Eight. Nine. Ten.", send: { pieces.append(($0, $1, Date())) }, done: { ends.append($0) })
        wait(10) { !pieces.isEmpty }
        reader.stop()
        let then = pieces.count
        wait(0.6) { false }
        check(pieces.count == then && ends.isEmpty && !reader.reading, "nothing comes after a stop")
        print("PhoneReaderHost: ok")
    }
}
