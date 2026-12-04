// Drive the production pairing and session handlers, substituting only the relay.
import CryptoKit
import Foundation

private final class Relay: PhoneRelay {
    var outgoing = [Data]()
    var stopped = false
    let receive: (RelayLink.Event) -> Void
    init(_ receive: @escaping (RelayLink.Event) -> Void) { self.receive = receive }
    func send(_ data: Data) { outgoing.append(data) }
    func stop() { stopped = true }
}

@main
enum MultiPhoneRoutingHost {
    static func main() throws {
        let mac = Curve25519.Signing.PrivateKey()
        var rooms = [Data: Relay]()
        let open: PhoneLink.OpenRelay = { _, room, receive in
            let relay = Relay(receive)
            rooms[room] = relay
            return relay
        }
        var received = [String: [String]]()
        func session(_ phone: Curve25519.Signing.PrivateKey) -> (PhoneLink, Session, Relay) {
            let bytes = phone.publicKey.rawRepresentation
            let key = bytes.hex
            let link = PhoneLink(identity: mac, openRelay: open) {
                if case .json(let o) = $0 { received[key, default: []].append(o["t"] as! String) }
            }
            link.connect(PairedPhone(key: key, name: "Moto", relay: "https://example.test"))
            let room = sessionRoom(phone: bytes, mac: mac.publicKey.rawRepresentation)
            let relay = rooms[room]!
            let offer = Offer(identity: phone, role: Wire.phone, mode: Wire.session, room: room, answering: Data(count: 32))
            relay.receive(.message(offer.message))
            let answer = Hello(relay.outgoing.removeFirst(), room: room)!
            let session = Session(ours: offer, theirs: answer, role: Wire.phone, room: room,
                                  phone: bytes, mac: mac.publicKey.rawRepresentation)!
            precondition(link.online)
            return (link, session, relay)
        }
        let a = Curve25519.Signing.PrivateKey(), b = Curve25519.Signing.PrivateKey()
        let (first, aSession, aRelay) = session(a)
        var paired: PairedPhone?
        let pairing = PhoneLink(identity: mac, openRelay: open) {
            if case .paired(let p) = $0 { paired = p }
        }
        pairing.localRelayPort = 12345
        let invite = Invitation(pairing.invite(relay: PhoneLink.emulatorRelay, name: "Mac"))!
        let room = pairingRoom(invite.secret)
        rooms[room]!.receive(.message(Offer(identity: b, role: Wire.phone, mode: Wire.pairing, room: room,
                                            secret: invite.secret, answering: Data(count: 32)).message))
        precondition(paired?.key == b.publicKey.rawRepresentation.hex && first.online && !aRelay.stopped)
        let (second, bSession, bRelay) = session(b)
        pairing.stop()
        let apps = Data([0x10]) + Data(#"{"t":"apps","id":1}"#.utf8)
        let installed = Data([0x10]) + Data(#"{"t":"installed","id":1}"#.utf8)
        aRelay.receive(.message(aSession.seal(apps)))
        bRelay.receive(.message(bSession.seal(installed)))
        precondition(received[a.publicKey.rawRepresentation.hex] == ["apps"])
        precondition(received[b.publicKey.rawRepresentation.hex] == ["installed"])
        first.send(["t": "install", "id": 1])
        second.send(["t": "apps", "id": 1])
        let outgoing = aRelay.outgoing.removeFirst()
        precondition(bSession.open(outgoing) == nil)
        precondition(aSession.open(outgoing) != nil)
        precondition(bSession.open(bRelay.outgoing.removeFirst()) != nil)
        first.stop()
        precondition(aRelay.stopped && second.online && !bRelay.stopped)
        bRelay.receive(.message(bSession.seal(apps)))
        precondition(received[b.publicKey.rawRepresentation.hex] == ["installed", "apps"])
        second.stop()
        print("Independent pairing and simultaneous encrypted phone sessions passed")
    }
}
