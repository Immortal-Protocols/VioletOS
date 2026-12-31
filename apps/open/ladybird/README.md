# Ladybird

A web browser for VioletOS, pre-installed as an open app (`/apps/ladybird`, listed on Home as **Ladybird**). Pages are parsed by [Ladybird](https://ladybird.org/)'s own HTML tokenizer and tree builder: the Rust crate in Ladybird's `Libraries/LibWeb/HTML/Parser/Rust`, compiled for ARMv7 and linked into this Rust program. The rest of the browser is small and written here in Rust.

```
  network (net.rs)                 HTTPS with rustls (violet::http) or HTTP, redirects
        │
  Ladybird's tokenizer + tree builder   (build/ladybird, pinned commit)
        │  ladybird_html_parser_* callbacks
  dom.rs        a Rust DOM that answers them; ak_runtime.rs answers AK's string calls
        │
  style.rs      HTML defaults, <style> and linked sheets, style="" attributes
  layout.rs     blocks, line breaking, lists, tables sized by content
  main.rs       painting, scrolling, links, history, address bar and keyboard
```

## What it does

- Loads `http://` and `https://` pages (certificates verified against the Mozilla roots), follows redirects and fetches up to six linked style sheets.
- An address typed without a scheme opens over HTTPS. If that fails, an error page says so, and only its **Open Without Encryption** key loads the page over HTTP. A redirect from HTTPS to HTTP is refused, and so is a redirect from a public page to a private or local address, on HTTP and HTTPS alike. A development server opens over HTTP when its address is typed: `localhost:3000`, `192.168.1.20:8000`, `mymac.local:3000`, or any `http://` address.
- Applies CSS with type, class, id and attribute selectors, descendant and child combinators, `@media` width queries for its 360 CSS px viewport, and the common text, color, spacing and `display` properties.
- Lays out headings, paragraphs, lists, block quotes, preformatted text and tables, and draws images as placeholder boxes of their declared size.
- Taps follow links (relative links resolve against the page), dragging scrolls, **‹** goes back, and the address bar opens an on-screen keyboard. Text without a dot or scheme is searched on DuckDuckGo Lite.

Scripts are not run: the tree builder pauses at each `<script>` and the browser resumes it, as a browser with scripting turned off would. Images are not decoded, and forms are not submitted.

## Video

A 64-bit image built with `build/ffmpeg-aarch64` plays MP4 (H.264 and AAC) and decodes the H.264 frames of VioletGlass pages. FFmpeg does not run in the browser: [`decoder.rs`](src/decoder.rs) starts a second copy of the program (`ladybird --video-decoder`) for each video, which gives up everything but its memory before it reads the first byte (`confine`, [confine.rs](../../../runtime/open/confine.rs)): no network, files, devices or other processes, whatever Ladybird's manifest allows.

- The browser fetches the stream and hands it over 64 KiB at a time in memory the two share; the decoder writes each finished picture, and each piece of sound, into the same memory. Requests and answers are 32-byte messages over a socket pair.
- The browser believes none of it: a size is checked against the memory there is, and a picture is copied out before it is used.
- A decoder that crashes, sends nonsense or gives no answer for 15 seconds is ended. The page stays as it was, the player shows the error and pauses, and play or a seek starts a new decoder at the same place.
- The decoder ends with the player. For VioletGlass pages it starts with the first H.264 frame and ends after ten seconds without one; after three crashes in a row those pages use JPEG.

The log says what a playback cost: `ladybird: video played 144 pictures in 6010 ms, decoding 900 ms, longest 40 ms` (without the time spent waiting for the network).

## How the Ladybird parser is hosted

In Ladybird, the parser calls into LibWeb's C++ DOM and AK's C++ string runtime. Two files stand in for that C++ here:

- [`dom.rs`](src/dom.rs) defines every `ladybird_html_parser_*` function the tree builder imports and keeps the document in an arena.
- [`ak_runtime.rs`](src/ak_runtime.rs) defines the `ladybird_utf16_*` functions over the same memory layout AK uses (a 24-byte header followed by Latin-1 or UTF-16 storage, with short ASCII strings inline in the word). Fly strings are interned once and never freed, so that the tree builder's identity comparisons hold.

[`build.rs`](build.rs) reads LibWeb's `TagNames.h`, `AttributeNames.h` and the SVG and MathML tag lists, as Ladybird's build does, and defines the `ladybird_*_name_*` statics that the tree builder compares against. They are filled when the browser starts.

## Building

[`tools/fetch_ladybird.py`](../../../tools/fetch_ladybird.py) checks out only the needed paths of one pinned Ladybird commit into `build/ladybird` (about 11 MB). The crate is its own Cargo workspace because Ladybird needs Rust 1.98 (from its `rust-toolchain.toml`) while the other apps use 1.91.1:

```sh
rustup toolchain install 1.98.0 --target armv7-unknown-linux-musleabihf
make qemu-image
```

[`tools/build_initfs.py`](../../../tools/build_initfs.py) fetches Ladybird and builds the browser into `/apps`. Without the toolchain it skips the browser, as it does for other optional toolchains.

On the Mac, `cargo +1.98.0 test --manifest-path apps/open/ladybird/Cargo.toml` runs the unit tests, and a Mac build can render an HTML file the way the phone would: `ladybird --render page.html out.ppm [scroll] [sheet.css…]`.

## Testing

`make test-ladybird` boots QEMU, opens Ladybird from Home and drives it by touch against a local web server standing in for two sites: a link from the start page, a linked style sheet, a relative link, Back, a drag to scroll, and a URL typed on the keyboard, each checked in the Open Runtime's log and the guest's screen pixels. With the Mac online it also loads example.com over HTTPS and reports how a large Wikipedia article loads.
