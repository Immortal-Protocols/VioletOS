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
        let open: PhoneLink.OpenRelay = { _, places, receive in
            let relay = Relay(receive)
            rooms[places.legacy] = relay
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
        precondition(paired?.key == b.publicKey.rawRepresentation.hex && paired?.name == "VioletOS emulator" && first.online && !aRelay.stopped)
        // Pairing a physical phone via Mac invite defaults to "Violet phone"; legacy QR n=Moto normalizes too.
        var physicalPaired: PairedPhone?
        let physPairing = PhoneLink(identity: mac, openRelay: open) {
            if case .paired(let p) = $0 { physicalPaired = p }
        }
        let physInvite = Invitation(physPairing.invite(relay: "https://relay.chariots.sh", name: "Mac"))!
        let physRoom = pairingRoom(physInvite.secret)
        rooms[physRoom]!.receive(.message(Offer(identity: b, role: Wire.phone, mode: Wire.pairing, room: physRoom,
                                                secret: physInvite.secret, answering: Data(count: 32)).message))
        precondition(physicalPaired?.name == "Violet phone")
        physPairing.stop()
        var qrPaired: PairedPhone?
        let qrPairing = PhoneLink(identity: mac, openRelay: open) {
            if case .paired(let p) = $0 { qrPaired = p }
        }
        let qrSecret = Data(repeating: 0x42, count: 32)
        let legacyQR = "violet-agent:1?r=https://relay.chariots.sh&k=\(b.publicKey.rawRepresentation.base64EncodedString().replacingOccurrences(of: "+", with: "-").replacingOccurrences(of: "/", with: "_").replacingOccurrences(of: "=", with: ""))&s=\(qrSecret.base64EncodedString().replacingOccurrences(of: "+", with: "-").replacingOccurrences(of: "/", with: "_").replacingOccurrences(of: "=", with: ""))&n=Moto"
        qrPairing.pair(Invitation(legacyQR)!)
        let qrRoom = pairingRoom(qrSecret)
        rooms[qrRoom]!.receive(.message(Offer(identity: b, role: Wire.phone, mode: Wire.pairing, room: qrRoom,
                                              secret: qrSecret, answering: Data(count: 32)).message))
        precondition(qrPaired?.name == "Violet phone")
        qrPairing.stop()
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
