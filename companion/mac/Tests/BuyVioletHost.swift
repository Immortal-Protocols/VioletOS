import Foundation

@main
enum BuyVioletHost {
    static func main() {
        testVisibilityLifecycle()
        testCheckoutURLResolution()
        testNavigationAndPaymentCompatibility()
        print("BuyVioletHost: all checks passed")
    }

    private static func testVisibilityLifecycle() {
        let physicalKey = String(repeating: "a", count: 64)
        let physicalKey2 = String(repeating: "c", count: 64)
        let emulatorKey = String(repeating: "b", count: 64)

        // Fresh install: no phones paired -> Buy Violet shown.
        var saved = Saved(seed: physicalKey, phones: [])
        precondition(BuyVioletVisibility.shouldShow(phones: saved.phones), "fresh install should show Buy Violet")

        // Emulator paired alone: does not count as a paired physical phone -> Buy Violet stays shown.
        _ = saved.paired(PairedPhone(key: emulatorKey, name: "VioletOS emulator", relay: BuyVioletVisibility.emulatorRelay))
        precondition(saved.phones.count == 1)
        precondition(saved.phones[0].isEmulator, "emulator must be detected")
        precondition(BuyVioletVisibility.shouldShow(phones: saved.phones), "emulator alone must not hide Buy Violet")

        // Renamed emulator still on emulatorRelay -> still emulator -> Buy Violet stays shown.
        saved.phones[0].name = "Desk phone"
        precondition(saved.phones[0].isEmulator, "emulatorRelay must identify emulator even if renamed")
        precondition(BuyVioletVisibility.shouldShow(phones: saved.phones), "renamed emulator must not hide Buy Violet")

        // Pair a physical Violet phone -> Buy Violet hides.
        _ = saved.paired(PairedPhone(key: physicalKey, name: "Violet phone", relay: Store.productionRelay))
        precondition(BuyVioletVisibility.hasPairedPhysicalPhone(saved.phones))
        precondition(!BuyVioletVisibility.shouldShow(phones: saved.phones), "pairing physical Violet must hide Buy Violet")

        // Physical Violet temporarily offline: still persisted in saved.phones -> stays hidden.
        let offlineCopy = saved.phones
        precondition(!BuyVioletVisibility.shouldShow(phones: offlineCopy), "offline physical Violet must keep Buy Violet hidden")

        // Pair a second physical Violet, unpair the first -> still one physical paired -> stays hidden.
        _ = saved.paired(PairedPhone(key: physicalKey2, name: "Violet phone", relay: Store.productionRelay))
        saved.forget(physicalKey)
        precondition(!BuyVioletVisibility.shouldShow(phones: saved.phones), "second physical Violet keeps Buy Violet hidden")

        // Unpair the last physical Violet (emulator still paired) -> Buy Violet returns.
        saved.forget(physicalKey2)
        precondition(saved.phones.count == 1 && saved.phones[0].key == emulatorKey)
        precondition(BuyVioletVisibility.shouldShow(phones: saved.phones), "unpairing last physical Violet must restore Buy Violet")

        // Unpair emulator too -> Buy Violet stays shown.
        saved.forget(emulatorKey)
        precondition(saved.phones.isEmpty)
        precondition(BuyVioletVisibility.shouldShow(phones: saved.phones), "empty phone list shows Buy Violet")
    }

    private static func testCheckoutURLResolution() {
        precondition(BuyVioletCheckout.entryURL(environment: [:]) == BuyVioletCheckout.liveURL)
        precondition(BuyVioletCheckout.liveURL.absoluteString == "https://tellviolet.com/")

        let testExpress = "https://tellviolet.com/checkout-express/"
        precondition(
            BuyVioletCheckout.entryURL(environment: ["VIOLET_CHECKOUT_URL": testExpress]).absoluteString == testExpress
        )

        let testHosted = "https://tellviolet.com/checkout-test/"
        precondition(
            BuyVioletCheckout.entryURL(environment: ["VIOLET_CHECKOUT_URL": testHosted]).absoluteString == testHosted
        )

        let loopback = "http://127.0.0.1:8787/checkout-express/"
        precondition(
            BuyVioletCheckout.entryURL(environment: ["VIOLET_CHECKOUT_URL": loopback]).absoluteString == loopback
        )

        // Untrusted origin or non-checkout TellViolet path must fall back to liveURL.
        precondition(
            BuyVioletCheckout.entryURL(environment: ["VIOLET_CHECKOUT_URL": "https://evil.example/checkout"]) == BuyVioletCheckout.liveURL
        )
        precondition(
            BuyVioletCheckout.entryURL(environment: ["VIOLET_CHECKOUT_URL": "https://tellviolet.com/about"]) == BuyVioletCheckout.liveURL
        )
    }

    private static func testNavigationAndPaymentCompatibility() {
        let entry = BuyVioletCheckout.liveURL
        let cardFallback = BuyVioletCheckout.cardFallbackURL
        let stripeHosted = URL(string: "https://checkout.stripe.com/c/pay/cs_test_123")!
        let liveComplete = URL(string: "https://tellviolet.com/checkout-live/complete/")!
        let liveReturn = URL(string: "https://tellviolet.com/checkout-live/return/?session_id=cs_live_123456789012345")!
        let testComplete = URL(string: "https://tellviolet.com/checkout-test/?complete=1")!
        let tellVioletRoot = URL(string: "https://tellviolet.com/")!

        // Core TellViolet + Stripe in-app routes
        precondition(BuyVioletNavigation.decide(url: entry, targetFrameIsMain: true, isNewWindow: false, previousURL: nil) == .allowInApp)
        precondition(BuyVioletNavigation.decide(url: cardFallback, targetFrameIsMain: true, isNewWindow: false, previousURL: entry) == .allowInApp)
        precondition(BuyVioletNavigation.decide(url: stripeHosted, targetFrameIsMain: true, isNewWindow: false, previousURL: cardFallback) == .allowInApp)
        precondition(BuyVioletNavigation.decide(url: liveComplete, targetFrameIsMain: true, isNewWindow: false, previousURL: stripeHosted) == .allowInApp)
        precondition(BuyVioletNavigation.decide(url: liveReturn, targetFrameIsMain: true, isNewWindow: false, previousURL: stripeHosted) == .allowInApp)
        precondition(BuyVioletNavigation.decide(url: testComplete, targetFrameIsMain: true, isNewWindow: false, previousURL: stripeHosted) == .allowInApp)

        // Subframes (Stripe Elements, 3DS iframes) must stay in-app.
        let stripeIframe = URL(string: "https://js.stripe.com/v3/elements-inner-express-checkout.html")!
        precondition(BuyVioletNavigation.decide(url: stripeIframe, targetFrameIsMain: false, isNewWindow: false, previousURL: entry) == .allowInApp)

        // 3DS bank challenge redirect from Stripe stays in-app.
        let acsBank = URL(string: "https://acs.examplebank.com/3ds/challenge")!
        precondition(BuyVioletNavigation.decide(url: acsBank, targetFrameIsMain: true, isNewWindow: false, previousURL: stripeHosted) == .allowInApp)

        // Stripe cancel_url (https://tellviolet.com/) coming back from Stripe Checkout -> intercepted cleanly.
        precondition(
            BuyVioletNavigation.decide(url: tellVioletRoot, targetFrameIsMain: true, isNewWindow: false, previousURL: stripeHosted) == .returnToCheckoutCancelled
        )

        // Clicking TellViolet brand link directly from checkout opens in browser instead of replacing checkout.
        precondition(
            BuyVioletNavigation.decide(url: tellVioletRoot, targetFrameIsMain: true, isNewWindow: false, previousURL: entry, entryURL: cardFallback) == .openInBrowser(tellVioletRoot, reason: .externalLink)
        )

        // Wallet / OAuth hosts require the system browser.
        for walletStr in ["https://pay.google.com/gp/p/ui/pay", "https://accounts.google.com/o/oauth2/v2/auth",
                          "https://app.link.com/login", "https://appleid.apple.com/auth/authorize"] {
            let url = URL(string: walletStr)!
            precondition(
                BuyVioletNavigation.decide(url: url, targetFrameIsMain: true, isNewWindow: false, previousURL: entry) == .openInBrowser(url, reason: .walletOrPopup),
                "expected browser handoff for \(walletStr)"
            )
            precondition(
                BuyVioletNavigation.decide(url: url, targetFrameIsMain: false, isNewWindow: true, previousURL: entry) == .openInBrowser(url, reason: .walletOrPopup),
                "expected popup browser handoff for \(walletStr)"
            )
        }

        // Stripe legal links open externally.
        let stripePrivacy = URL(string: "https://stripe.com/privacy")!
        precondition(
            BuyVioletNavigation.decide(url: stripePrivacy, targetFrameIsMain: true, isNewWindow: false, previousURL: stripeHosted) == .openInBrowser(stripePrivacy, reason: .externalLink)
        )

        // Unsafe schemes are blocked on main frame.
        precondition(BuyVioletNavigation.decide(url: URL(string: "javascript:alert(1)")!, targetFrameIsMain: true, isNewWindow: false, previousURL: entry) == .block)
        precondition(BuyVioletNavigation.decide(url: URL(string: "file:///etc/passwd")!, targetFrameIsMain: true, isNewWindow: false, previousURL: entry) == .block)

        // Page state classification.
        precondition(BuyVioletNavigation.pageState(for: entry) == .checkout)
        precondition(BuyVioletNavigation.pageState(for: stripeHosted) == .stripeHosted)
        precondition(BuyVioletNavigation.pageState(for: liveComplete) == .orderConfirmed)
        precondition(BuyVioletNavigation.pageState(for: liveReturn) == .orderConfirmed)
        precondition(BuyVioletNavigation.pageState(for: testComplete) == .orderConfirmed)
    }
}
