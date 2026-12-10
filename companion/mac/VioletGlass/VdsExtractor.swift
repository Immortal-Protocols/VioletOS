import AppKit
import Foundation
import ImageIO
import UniformTypeIdentifiers
import WebKit

// MARK: - Wire Models (v2: WebKit Retina Tiles + Canvas H.264 + Hit-Map/Reader)

struct VdsInput: Codable {
    let id: String
    let x: Double
    let y: Double
    let w: Double
    let h: Double
    let kind: String
    let val: String
    let ph: String
}

struct VdsLink: Codable {
    let x: Double
    let y: Double
    let w: Double
    let h: Double
    let href: String
}

struct VdsPage: Codable {
    let v: Int
    let session: String
    let url: String
    let title: String
    let bg: String
    let w: Int
    let h: Int
    let vw: Int
    let vh: Int
    let scroll_y: Double
    let seq: Int
    let mode: String          // "tiles" | "canvas"
    let tile_h: Int
    let tile_count: Int
    let settling: Bool
    let sticky_canvas: Bool
    let snapshot_url: String? // set when mode == "canvas"
    let links: [VdsLink]
    let inputs: [VdsInput]
    let reader: [String]
    let focused_input: VdsInput?
}

struct TileResult {
    let jpeg: Data
    let idx: Int
    let tileY: Int
    let tileH: Int
    let docH: Int
    let seq: Int
    let hasPendingMedia: Bool
}

struct ScrollFrameResult {
    let payload: Data
    let contentType: String
    let scrollY: Double
    let seq: Int
    let totalHeight: Int
    let mode: String
    let width: Int
    let height: Int
    let stickyCanvas: Bool
    let isKeyframe: Bool
    let codec: String
}

private final class WeakScriptMessageHandler: NSObject, WKScriptMessageHandler {
    weak var target: GlassSession?
    func userContentController(_ userContentController: WKUserContentController, didReceive message: WKScriptMessage) {
        target?.handleScriptMessage(message.body)
    }
}

struct PrewarmedWebView {
    let window: NSWindow
    let webView: WKWebView
    let dataStore: WKWebsiteDataStore
    fileprivate let messageProxy: WeakScriptMessageHandler
}

// Raw JS hit-map payload
private struct RawHitMap: Decodable {
    let url: String
    let title: String
    let bg: String
    let w: Int
    let h: Int
    let vw: Int
    let vh: Int
    let scroll_y: Double
    let has_prominent_canvas: Bool
    let sticky_canvas: Bool
    let links: [VdsLink]
    let inputs: [VdsInput]
    let reader: [String]
}

private struct RawTapResult: Decodable {
    let focused_input: VdsInput?
    let clicked: Bool
    let before_url: String
    let likely_nav: Bool?
}

// MARK: - Minimal Hit-Map, Reader, Tile & Interaction JS Scripts

enum VdsScripts {
    /// Clean ~50-line Hit-Map + Reader extractor (zero DOM-to-rect painting!).
    static let hitMapJS: String = #"""
    (function() {
      const MAX_H = 19080, MAX_LINKS = 500, MAX_INPUTS = 100, MAX_READER = 80;
      const vw = Math.max(1, Math.round(window.innerWidth || document.documentElement.clientWidth || 360));
      const vh = Math.max(1, Math.round(window.innerHeight || document.documentElement.clientHeight || 636));
      const sx = window.scrollX || window.pageXOffset || 0;
      const sy = window.scrollY || window.pageYOffset || 0;
      const docEl = document.documentElement, body = document.body;
      const rawH = Math.max(docEl ? docEl.scrollHeight : 0, body ? body.scrollHeight : 0, vh);
      const totalH = Math.max(vh, Math.min(MAX_H, Math.round(rawH)));
      const r1 = (n) => Math.round(n * 10) / 10;

      function rgbToHex(str) {
        const m = str && str.match(/rgba?\(\s*([\d.]+)\s*,\s*([\d.]+)\s*,\s*([\d.]+)(?:\s*,\s*([\d.]+))?\s*\)/i);
        if (!m || (m[4] !== undefined && parseFloat(m[4]) < 0.05)) return null;
        const h = (v) => ('0' + Math.max(0, Math.min(255, Math.round(parseFloat(v)))).toString(16)).slice(-2);
        return '#' + h(m[1]) + h(m[2]) + h(m[3]);
      }
      const bg = rgbToHex(body && getComputedStyle(body).backgroundColor)
              || rgbToHex(docEl && getComputedStyle(docEl).backgroundColor)
              || (window.matchMedia && window.matchMedia('(prefers-color-scheme: dark)').matches ? '#0e0e11' : '#ffffff');

      let hasProminentCanvas = false, stickyCanvas = false;
      const canvases = document.getElementsByTagName('canvas');
      for (let i = 0; i < canvases.length; i++) {
        const c = canvases[i], rc = c.getBoundingClientRect(), cs = getComputedStyle(c);
        if (cs.display === 'none' || cs.visibility === 'hidden' || parseFloat(cs.opacity) < 0.05) continue;
        if (rc.width >= 180 && rc.height >= 180) {
          hasProminentCanvas = true;
          let anc = c;
          while (anc && anc !== docEl) {
            const pos = getComputedStyle(anc).position;
            if (pos === 'fixed' || pos === 'sticky') { stickyCanvas = true; break; }
            anc = anc.parentElement;
          }
          if (stickyCanvas) break;
        }
      }

      const links = [], inputs = [], reader = [], pendingIds = [];
      const seenReader = new Set();
      function isActuallyVisible(el) {
        let cur = el, depth = 0;
        while (cur && cur !== docEl && depth < 14) {
          const cs = getComputedStyle(cur);
          if (cs.display === 'none' || cs.visibility === 'hidden' || parseFloat(cs.opacity) < 0.05) return false;
          if (cs.pointerEvents === 'none') return false;
          if (cur !== el && (cs.overflow === 'hidden' || cs.overflow === 'clip' || cs.overflowY === 'hidden' || cs.overflowY === 'clip')) {
            const pr = cur.getBoundingClientRect();
            if (pr.width < 2 || pr.height < 2) return false;
          }
          const parent = cur.parentElement;
          if (parent) {
            cur = parent;
          } else {
            const root = cur.getRootNode && cur.getRootNode();
            cur = (root && root.host) ? root.host : null;
          }
          depth++;
        }
        return true;
      }

      if (body) {
        const collectInteractive = (root, hostBudget) => {
          if (!root || !root.querySelectorAll) return;
          if (links.length < MAX_LINKS) {
            const anchors = root.querySelectorAll('a[href]');
            for (let i = 0; i < anchors.length && links.length < MAX_LINKS; i++) {
              const a = anchors[i], rc = a.getBoundingClientRect();
              if (rc.width < 4 || rc.height < 4 || rc.right <= 0 || rc.left >= vw) continue;
              const dy = rc.top + sy;
              if (dy + rc.height <= 0 || dy >= totalH) continue;
              if (!isActuallyVisible(a)) continue;
              const x0 = Math.max(0, rc.left + sx);
              const x1 = Math.min(vw, rc.right + sx);
              const y0 = Math.max(0, dy);
              const y1 = Math.min(totalH, dy + rc.height);
              const lw = x1 - x0, lh = y1 - y0;
              if (lw < 4 || lh < 4) continue;
              try {
                const u = new URL(a.getAttribute('href') || a.href, document.baseURI);
                if (u.protocol === 'http:' || u.protocol === 'https:') {
                  links.push({ x: r1(x0), y: r1(y0), w: r1(lw), h: r1(lh), href: u.href.slice(0, 1024) });
                }
              } catch (e) {}
            }
          }

          if (inputs.length < MAX_INPUTS) {
            const fields = root.querySelectorAll('input, textarea');
            for (let i = 0; i < fields.length && inputs.length < MAX_INPUTS; i++) {
              const el = fields[i];
              const rawType = el.tagName === 'TEXTAREA' ? 'textarea' : (el.type || 'text').toLowerCase();
              if (rawType === 'hidden' || rawType === 'submit' || rawType === 'button' || rawType === 'reset' || rawType === 'checkbox' || rawType === 'radio') continue;
              const rc = el.getBoundingClientRect();
              if (rc.width < 16 || rc.height < 12 || rc.right <= 0 || rc.left >= vw) continue;
              const dy = rc.top + sy;
              if (dy + rc.height <= 0 || dy >= totalH) continue;
              if (!isActuallyVisible(el)) continue;
              const iid = 'in' + inputs.length;
              pendingIds.push([el, iid]);
              const kind = (rawType === 'search' || rawType === 'password' || rawType === 'email' || rawType === 'url' || rawType === 'tel' || rawType === 'number' || rawType === 'textarea') ? rawType : 'text';
              inputs.push({
                id: iid, x: r1(Math.max(0, rc.left + sx)), y: r1(Math.max(0, dy)), w: r1(rc.width), h: r1(rc.height),
                kind: kind, val: rawType === 'password' ? '' : (el.value || '').slice(0, 256), ph: (el.placeholder || '').slice(0, 120)
              });
            }
          }

          if (hostBudget.left > 0 && (links.length < MAX_LINKS || inputs.length < MAX_INPUTS)) {
            const all = root.querySelectorAll('*');
            for (let i = 0; i < all.length && hostBudget.left > 0; i++) {
              hostBudget.left--;
              if (all[i].shadowRoot) collectInteractive(all[i].shadowRoot, hostBudget);
            }
          }
        };
        collectInteractive(body, { left: 1500 });

        const blocks = body.querySelectorAll('h1, h2, h3, p, blockquote, li');
        for (let i = 0; i < blocks.length && reader.length < MAX_READER; i++) {
          const b = blocks[i], rc = b.getBoundingClientRect();
          if (rc.width < 40 || rc.height < 10) continue;
          const t = (b.innerText || '').replace(/\s+/g, ' ').trim();
          if (t.length < 24 || t.length > 1000 || seenReader.has(t)) continue;
          seenReader.add(t);
          reader.push(t);
        }
        for (let i = 0; i < pendingIds.length; i++) {
          if (pendingIds[i][0].getAttribute('data-vglass-id') !== pendingIds[i][1]) {
            pendingIds[i][0].setAttribute('data-vglass-id', pendingIds[i][1]);
          }
        }
      }

      return JSON.stringify({
        url: window.location.href || '', title: (document.title || '').slice(0, 200),
        bg: bg, w: vw, h: totalH, vw: vw, vh: vh, scroll_y: r1(sy),
        has_prominent_canvas: hasProminentCanvas, sticky_canvas: stickyCanvas,
        links: links, inputs: inputs, reader: reader
      });
    })();
    """#

    static let domReadyUserScript: String = """
    document.addEventListener('DOMContentLoaded', function() {
      try { window.webkit.messageHandlers.vglass.postMessage('dcl'); } catch (e) {}
    });
    """

    static let readinessProbeJS: String = #"""
    (function() {
      const htmlEl = document.documentElement;
      const body = document.body;
      let rootHidden = false;
      if (htmlEl) {
        const hcs = getComputedStyle(htmlEl);
        if (hcs.visibility === 'hidden' || parseFloat(hcs.opacity) < 0.05) rootHidden = true;
      }
      if (!rootHidden && body) {
        const bcs = getComputedStyle(body);
        if (bcs.visibility === 'hidden' || parseFloat(bcs.opacity) < 0.05) rootHidden = true;
      }
      if (rootHidden) {
        return JSON.stringify({ vis_chars: 0, main_chars: 0, main_links: 0, has_prominent_canvas: false, sticky_canvas: false, root_hidden: true, hero_hidden: false });
      }
      const vh = window.innerHeight || 636;
      function ancestorMinOpacity(el) {
        let minOp = 1.0, cur = el, depth = 0;
        while (cur && cur !== htmlEl && depth < 14) {
          const cs = getComputedStyle(cur);
          if (cs.display === 'none' || cs.visibility === 'hidden') return -1;
          const op = parseFloat(cs.opacity);
          if (op < minOp) minOp = op;
          cur = cur.parentElement;
          depth++;
        }
        return minOp;
      }
      let heroHidden = false;
      if (body) {
        const h1s = body.getElementsByTagName('h1');
        for (let i = 0; i < Math.min(h1s.length, 6); i++) {
          const h = h1s[i], hr = h.getBoundingClientRect();
          if (hr.width >= 40 && hr.height >= 16 && hr.top >= 60 && hr.top < vh && (h.textContent || '').trim().length >= 4) {
            const op = ancestorMinOpacity(h);
            if (op >= 0 && op < 0.05) { heroHidden = true; break; }
          }
        }
      }
      const visChars = (body && body.innerText) ? body.innerText.trim().length : 0;
      let mainChars = 0, mainLinks = 0;
      if (body) {
        const walker = document.createTreeWalker(body, NodeFilter.SHOW_TEXT, null);
        let n, checked = 0;
        while ((n = walker.nextNode()) && checked < 600 && mainChars < 400) {
          const t = n.nodeValue ? n.nodeValue.trim() : '';
          if (t.length < 3) continue;
          const p = n.parentElement;
          if (!p) continue;
          const tag = p.tagName;
          if (tag === 'SCRIPT' || tag === 'STYLE' || tag === 'NOSCRIPT' || tag === 'TEMPLATE') continue;
          checked++;
          const r = p.getBoundingClientRect();
          if (r.width >= 2 && r.height >= 2 && r.top >= 96 && r.top < 1400) {
            if (ancestorMinOpacity(p) >= 0.05) {
              mainChars += t.length;
            }
          }
        }
        const links = body.getElementsByTagName('a');
        for (let i = 0; i < Math.min(links.length, 200) && mainLinks < 20; i++) {
          const r = links[i].getBoundingClientRect();
          if (r.width >= 10 && r.height >= 10 && r.top >= 96 && r.top < 1400 && ancestorMinOpacity(links[i]) >= 0.05) mainLinks++;
        }
      }
      let hasProminentCanvas = false, stickyCanvas = false;
      const canvases = document.getElementsByTagName('canvas');
      for (let i = 0; i < canvases.length; i++) {
        const c = canvases[i], r = c.getBoundingClientRect();
        if (r.width >= 180 && r.height >= 180) {
          hasProminentCanvas = true;
          let anc = c;
          while (anc && anc !== document.documentElement) {
            const pos = getComputedStyle(anc).position;
            if (pos === 'fixed' || pos === 'sticky') { stickyCanvas = true; break; }
            anc = anc.parentElement;
          }
        }
      }
      return JSON.stringify({ vis_chars: visChars, main_chars: mainChars, main_links: mainLinks, has_prominent_canvas: hasProminentCanvas, sticky_canvas: stickyCanvas, root_hidden: false, hero_hidden: heroHidden });
    })();
    """#

    /// Scroll to tileY (with scroll-snap & scroll-anchoring temporarily disabled), trigger IntersectionObserver & lazy images,
    /// wait for root anti-flicker opacity curtains if active, finish finite 1-shot CSS reveal/drawer transitions via W3C
    /// document.getAnimations(), wait up to 650ms ONLY when in-viewport images are still decoding, hide non-root fixed/sticky
    /// overlays & open <dialog> on passive idx > 0, re-pin scrollY if layout expanded, and return exact actualScrollY & docH.
    static func prepareTileJS(tileY: Int, hideSticky: Bool) -> String {
        return """
        // Temporarily disable CSS scroll-snap, smooth-scroll, and scroll-anchoring across all elements so
        // window.scrollTo lands at exact tileY and never snaps/drifts during lazy layout expansion!
        let ns = document.getElementById('__vg_nosnap');
        if (!ns) {
          ns = document.createElement('style');
          ns.id = '__vg_nosnap';
          ns.textContent = 'html, body, * { scroll-snap-type: none !important; scroll-behavior: auto !important; overflow-anchor: none !important; }';
          (document.head || document.documentElement).appendChild(ns);
          void document.documentElement.offsetHeight;
        }

        // If an A/B anti-flicker curtain currently hides <html> or <body> (opacity < 0.05), wait briefly for it to lift!
        function isRootOpacityHidden() {
          const hcs = document.documentElement ? getComputedStyle(document.documentElement) : null;
          if (hcs && (hcs.visibility === 'hidden' || parseFloat(hcs.opacity) < 0.05)) return true;
          const bcs = document.body ? getComputedStyle(document.body) : null;
          if (bcs && (bcs.visibility === 'hidden' || parseFloat(bcs.opacity) < 0.05)) return true;
          return false;
        }
        if (isRootOpacityHidden()) {
          const deadline = Date.now() + 900;
          while (isRootOpacityHidden() && Date.now() < deadline) {
            await new Promise(r => setTimeout(r, 50));
          }
        }

        const vw = window.innerWidth || 360;
        const vh = window.innerHeight || 636;
        let activeScroller = null;

        function currentDocH() {
          if (activeScroller) return Math.max(activeScroller.scrollHeight || 0, vh);
          return Math.max(
            document.documentElement ? document.documentElement.scrollHeight : 0,
            document.body ? document.body.scrollHeight : 0,
            vh
          );
        }

        function currentScrollY() {
          return activeScroller ? (activeScroller.scrollTop || 0) : (window.scrollY || window.pageYOffset || 0);
        }

        window.scrollTo({ top: \(tileY), left: 0, behavior: 'instant' });
        window.dispatchEvent(new Event('scroll'));

        // General W3C scroll-lock & inner-scroller fallback: ONLY triggers when tileY > 0 and window.scrollTo
        // actually failed to move (e.g., modal locking html/body with position:fixed/overflow:hidden/max-height,
        // or SPA rendering inside a full-viewport overflow-y:auto container). Zero overhead on normal pages!
        if (\(tileY) > 0) {
          const wantInit = Math.max(0, Math.min(\(tileY), Math.max(0, currentDocH() - vh)));
          if (wantInit > 2 && Math.abs((window.scrollY || window.pageYOffset || 0) - wantInit) > 2) {
            const hEl = document.documentElement, bEl = document.body;
            const isLocked = (el) => {
              if (!el) return false;
              const cs = getComputedStyle(el);
              const mh = parseFloat(cs.maxHeight);
              return cs.overflowY === 'hidden' || cs.overflowY === 'clip' || cs.position === 'fixed' ||
                (isFinite(mh) && mh > 0 && mh <= vh + 2);
            };
            if (isLocked(hEl) || isLocked(bEl)) {
              let ul = document.getElementById('__vg_unscrolllock');
              if (!ul) {
                ul = document.createElement('style');
                ul.id = '__vg_unscrolllock';
                ul.textContent = 'html, body { overflow-y: visible !important; height: auto !important; max-height: none !important; position: static !important; top: auto !important; }';
                (document.head || document.documentElement).appendChild(ul);
                void document.documentElement.offsetHeight;
              }
              window.scrollTo({ top: \(tileY), left: 0, behavior: 'instant' });
              window.dispatchEvent(new Event('scroll'));
            }
            const wantAfter = Math.max(0, Math.min(\(tileY), Math.max(0, currentDocH() - vh)));
            if (wantAfter > 2 && Math.abs((window.scrollY || window.pageYOffset || 0) - wantAfter) > 2) {
              // Fallback: locate primary full-viewport inner overflow-y:auto/scroll container
              let best = null, bestScrollH = 0;
              const nodes = document.body ? document.body.querySelectorAll('*') : [];
              for (let i = 0; i < Math.min(nodes.length, 2000); i++) {
                const el = nodes[i];
                if (el.scrollHeight <= el.clientHeight + 50) continue;
                const cs = getComputedStyle(el);
                if (cs.overflowY !== 'auto' && cs.overflowY !== 'scroll') continue;
                const r = el.getBoundingClientRect();
                if (r.width >= vw * 0.75 && r.height >= vh * 0.65 && el.scrollHeight > bestScrollH) {
                  best = el;
                  bestScrollH = el.scrollHeight;
                }
              }
              if (best) {
                activeScroller = best;
                best.scrollTop = \(tileY);
                best.dispatchEvent(new Event('scroll'));
              }
            }
          }
        }

        function finishFiniteTransitions() {
          if (typeof document.getAnimations !== 'function') return;
          const anims = document.getAnimations();
          for (let i = 0; i < anims.length; i++) {
            try {
              const a = anims[i];
              const t = a.effect && a.effect.getTiming ? a.effect.getTiming() : null;
              const dur = t ? Number(t.duration) : NaN;
              if (a.playState === 'running' && t && t.iterations === 1 && isFinite(dur) && dur > 0 && dur <= 1500) {
                a.finish();
              }
            } catch (e) {}
          }
        }

        // Wait 2 rAFs for IntersectionObserver scroll-reveals & lazy image injection to fire
        await Promise.race([
          new Promise(r => requestAnimationFrame(() => requestAnimationFrame(() => r(true)))),
          new Promise(r => setTimeout(() => r(false), 60))
        ]);
        finishFiniteTransitions();

        // Collect pending in-viewport <img>, <video>, and CSS background-image URLs (Light DOM + open Shadow DOM)
        // and wait ONLY when something is actually pending (0ms penalty on already-decoded tiles!).
        function isVisibleInViewport(el, minSide) {
          const r = el.getBoundingClientRect();
          const visW = Math.min(r.right, vw) - Math.max(r.left, 0);
          const visH = Math.min(r.bottom, vh) - Math.max(r.top, 0);
          if (visW < minSide || visH < minSide) return false;
          const cs = getComputedStyle(el);
          return cs.display !== 'none' && cs.visibility !== 'hidden' && parseFloat(cs.opacity) >= 0.05;
        }

        function videoSrc(v) {
          if (v.currentSrc) return v.currentSrc;
          if (v.src) return v.src;
          const s = v.querySelector('source[src]');
          return s ? (s.src || '') : '';
        }

        function collectPendingMedia(root, imgsOut, vidsOut, bgUrlsOut, seenBg) {
          if (!root) return;
          if (imgsOut.length < 24 && root.querySelectorAll) {
            const imgs = root.querySelectorAll('img');
            for (let i = 0; i < imgs.length && imgsOut.length < 24; i++) {
              const im = imgs[i];
              if (im.complete && im.naturalWidth > 0) continue;
              const src = im.currentSrc || im.src || '';
              if (!src) continue;
              if (isVisibleInViewport(im, 16)) imgsOut.push(im);
            }
          }
          if (vidsOut.length < 4 && root.querySelectorAll) {
            const vids = root.querySelectorAll('video');
            for (let i = 0; i < vids.length && vidsOut.length < 4; i++) {
              const v = vids[i];
              if (v.readyState >= 2 && v.videoWidth > 0) continue;
              if (isVisibleInViewport(v, 48)) vidsOut.push(v);
            }
          }
          const hosts = root.querySelectorAll ? root.querySelectorAll('*') : [];
          for (let i = 0; i < Math.min(hosts.length, 1500); i++) {
            const el = hosts[i];
            if (el.shadowRoot) collectPendingMedia(el.shadowRoot, imgsOut, vidsOut, bgUrlsOut, seenBg);
            if (bgUrlsOut.length < 8 && el.tagName !== 'IMG' && el.tagName !== 'VIDEO') {
              const r = el.getBoundingClientRect();
              if (r.width >= 64 && r.height >= 64 && r.bottom > 0 && r.top < vh && r.right > 0 && r.left < vw) {
                const bg = getComputedStyle(el).backgroundImage;
                if (bg && bg !== 'none' && bg.indexOf('url(') !== -1) {
                  const m = bg.match(/url\\(["']?(https?:\\/\\/[^"')]+)["']?\\)/);
                  if (m && m[1] && !seenBg.has(m[1])) {
                    seenBg.add(m[1]);
                    bgUrlsOut.push(m[1]);
                  }
                }
              }
            }
          }
        }

        const pendingImgs = [];
        const pendingVids = [];
        const pendingBgUrls = [];
        collectPendingMedia(document, pendingImgs, pendingVids, pendingBgUrls, new Set());

        // If an in-viewport <video> has no src/poster yet (lazy JS player assigning src via IntersectionObserver),
        // wait briefly (<= 250ms, 0ms otherwise) for page JS to populate src before starting media readiness wait.
        const emptyVids = pendingVids.filter(v => !videoSrc(v) && !v.poster);
        if (emptyVids.length > 0) {
          const srcDeadline = Date.now() + 250;
          while (Date.now() < srcDeadline && emptyVids.every(v => !videoSrc(v) && !v.poster)) {
            await new Promise(r => setTimeout(r, 40));
          }
        }

        function decodeUrlImage(url) {
          return new Promise(res => {
            const im = new Image();
            const done = () => {
              if (typeof im.decode === 'function') im.decode().then(res, res);
              else res();
            };
            im.onload = done;
            im.onerror = res;
            im.src = url;
            if (im.complete && im.naturalWidth > 0) done();
          });
        }

        const mediaPromises = [];
        for (let i = 0; i < pendingImgs.length; i++) {
          const im = pendingImgs[i];
          mediaPromises.push(new Promise(res => {
            const done = () => {
              if (typeof im.decode === 'function') im.decode().then(res, res);
              else res();
            };
            if (im.complete && im.naturalWidth > 0) return done();
            im.addEventListener('load', done, { once: true });
            im.addEventListener('error', res, { once: true });
          }));
        }
        for (let i = 0; i < pendingBgUrls.length; i++) {
          mediaPromises.push(decodeUrlImage(pendingBgUrls[i]));
        }

        let hasActiveVideoWait = false;
        for (let i = 0; i < pendingVids.length; i++) {
          const v = pendingVids[i];
          if (v.poster) {
            mediaPromises.push(decodeUrlImage(v.poster));
          }
          const src = videoSrc(v);
          if (!src) continue;
          hasActiveVideoWait = true;
          mediaPromises.push(new Promise(res => {
            let settled = false;
            const finish = () => {
              if (settled) return;
              settled = true;
              clearInterval(pollId);
              res();
            };
            const checkReady = () => {
              if (v.readyState >= 2 && v.videoWidth > 0) finish();
            };
            const pollId = setInterval(checkReady, 40);
            try {
              if (!v.preload || v.preload === 'none' || v.preload === 'metadata') {
                v.preload = 'auto';
              }
              if (v.networkState !== 2 && v.__vgLoadSrc !== src && (v.networkState === 3 || !v.currentSrc)) {
                v.__vgLoadSrc = src;
                HTMLMediaElement.prototype.load.call(v);
              }
              if (v.muted || v.hasAttribute('muted')) {
                HTMLMediaElement.prototype.play.call(v).catch(() => {});
              }
              if (v.readyState >= 2 && v.videoWidth > 0) {
                finish();
                return;
              }
              v.addEventListener('loadeddata', checkReady);
              v.addEventListener('canplay', checkReady);
              v.addEventListener('playing', checkReady);
              v.addEventListener('resize', checkReady);
              v.addEventListener('error', finish, { once: true });
              setTimeout(finish, 1200);
            } catch (e) {
              finish();
            }
          }));
        }

        if (mediaPromises.length > 0) {
          const capMs = hasActiveVideoWait ? 1200 : 650;
          await Promise.race([
            Promise.all(mediaPromises),
            new Promise(r => setTimeout(r, capMs))
          ]);
        }

        // Re-pin scrollY if lazy layout expansion, scroll-snap, or a page scroll handler drifted scrollY!
        let docHNow = currentDocH();
        const wantY = Math.max(0, Math.min(\(tileY), Math.max(0, docHNow - vh)));
        if (Math.abs(currentScrollY() - wantY) > 2) {
          if (activeScroller) activeScroller.scrollTop = wantY;
          else window.scrollTo({ top: wantY, left: 0, behavior: 'instant' });
          await Promise.race([
            new Promise(r => requestAnimationFrame(() => r(true))),
            new Promise(r => setTimeout(() => r(false), 50))
          ]);
        }

        // On passive scrolled tiles (idx > 0), hide ALL non-root position:fixed overlays (cookie banners, FABs,
        // Feedback tabs, corner hamburgers, open <dialog> modals) + small position:sticky bars!
        window.__vgHiddenSticky = [];
        if (\(hideSticky ? "true" : "false")) {
          const mainEl = document.querySelector('main');
          let inspected = 0;
          function scanSticky(root) {
            if (!root || inspected >= 3000) return;
            const children = root.children;
            if (!children) return;
            for (let i = 0; i < children.length && inspected < 3000; i++) {
              const el = children[i];
              inspected++;
              const cs = getComputedStyle(el);
              if (cs.display === 'none') continue;
              const isOpenDialog = (el.tagName === 'DIALOG' && el.hasAttribute('open'));
              if ((cs.position === 'fixed' || isOpenDialog) && cs.visibility !== 'hidden') {
                const r = el.getBoundingClientRect();
                const isRootScrollWrapper = !isOpenDialog && (r.width >= vw * 0.9 && r.height >= vh * 0.9) &&
                  ((mainEl && el.contains(mainEl)) || (!mainEl && el.scrollHeight > vh * 1.15));
                if (!isRootScrollWrapper) {
                  window.__vgHiddenSticky.push([
                    el,
                    el.style.getPropertyValue('visibility'), el.style.getPropertyPriority('visibility'),
                    el.style.getPropertyValue('opacity'), el.style.getPropertyPriority('opacity')
                  ]);
                  el.style.setProperty('visibility', 'hidden', 'important');
                  el.style.setProperty('opacity', '0', 'important');
                  continue;
                }
              } else if (cs.position === 'sticky' && cs.visibility !== 'hidden') {
                const r = el.getBoundingClientRect();
                if (r.height > 0 && r.height < vh * 0.45 && r.bottom > 0 && r.top < vh) {
                  window.__vgHiddenSticky.push([
                    el,
                    el.style.getPropertyValue('visibility'), el.style.getPropertyPriority('visibility'),
                    el.style.getPropertyValue('opacity'), el.style.getPropertyPriority('opacity')
                  ]);
                  el.style.setProperty('visibility', 'hidden', 'important');
                  el.style.setProperty('opacity', '0', 'important');
                  continue;
                }
              }
              if (el.shadowRoot) scanSticky(el.shadowRoot);
              scanSticky(el);
            }
          }
          scanSticky(document.body);
        }

        finishFiniteTransitions();

        // Wait 1 final rAF after finishing transitions & hiding fixed overlays
        await Promise.race([
          new Promise(r => requestAnimationFrame(() => r(true))),
          new Promise(r => setTimeout(() => r(false), 50))
        ]);

        // Check if any visible in-viewport <video> is still un-decoded so the tile cache won't pin a blank frame!
        let hasPendingMedia = false;
        for (let i = 0; i < pendingVids.length; i++) {
          const v = pendingVids[i];
          if (v.readyState < 2 || v.videoWidth === 0) { hasPendingMedia = true; break; }
        }
        if (!hasPendingMedia) {
          for (let i = 0; i < pendingImgs.length; i++) {
            const im = pendingImgs[i];
            if (!im.complete || im.naturalWidth === 0) { hasPendingMedia = true; break; }
          }
        }

        const docH = currentDocH();
        return JSON.stringify({
          actual_y: currentScrollY(),
          doc_h: docH,
          has_pending_media: hasPendingMedia
        });
        """
    }

    static let restoreStickyJS: String = """
    (function() {
      const ns = document.getElementById('__vg_nosnap');
      if (ns && ns.parentNode) ns.parentNode.removeChild(ns);
      const ul = document.getElementById('__vg_unscrolllock');
      if (ul && ul.parentNode) ul.parentNode.removeChild(ul);
      const list = window.__vgHiddenSticky;
      if (Array.isArray(list)) {
        for (let i = 0; i < list.length; i++) {
          try {
            const item = list[i];
            const el = item[0];
            if (item[1]) el.style.setProperty('visibility', item[1], item[2] || '');
            else el.style.removeProperty('visibility');
            if (item[3]) el.style.setProperty('opacity', item[3], item[4] || '');
            else el.style.removeProperty('opacity');
          } catch (e) {}
        }
        window.__vgHiddenSticky = [];
      }
      return true;
    })();
    """

    static func scrollFrameJS(y: Double) -> String {
        return """
        window.scrollTo({ top: \(y), left: 0, behavior: 'instant' });
        window.dispatchEvent(new Event('scroll'));
        const readPos = () => JSON.stringify({
          y: window.scrollY || window.pageYOffset || 0,
          h: Math.max(
            document.documentElement ? document.documentElement.scrollHeight : 0,
            document.body ? document.body.scrollHeight : 0,
            window.innerHeight || 636
          )
        });
        return await Promise.race([
          new Promise(resolve => requestAnimationFrame(() => resolve(readPos()))),
          new Promise(resolve => setTimeout(() => resolve(readPos()), 60))
        ]);
        """
    }

    static func scrollFrameFastJS(y: Double) -> String {
        return """
        (function() {
          window.scrollTo({ top: \(y), left: 0, behavior: 'instant' });
          window.dispatchEvent(new Event('scroll'));
          return JSON.stringify({
            y: window.scrollY || window.pageYOffset || 0,
            h: Math.max(
              document.documentElement ? document.documentElement.scrollHeight : 0,
              document.body ? document.body.scrollHeight : 0,
              window.innerHeight || 636
            )
          });
        })();
        """
    }

    static func scrollJS(y: Double) -> String {
        return """
        (function() {
          window.scrollTo({ top: \(y), left: 0, behavior: 'instant' });
          window.dispatchEvent(new Event('scroll'));
          return window.scrollY || window.pageYOffset || 0;
        })();
        """
    }

    static func tapJS(x: Double, y: Double, scrollY: Double?) -> String {
        let scrollSnippet: String
        if let sy = scrollY {
            scrollSnippet = """
            if (Math.abs((window.scrollY || 0) - \(sy)) > 2) {
              window.scrollTo({ top: \(sy), left: 0, behavior: 'instant' });
            }
            """
        } else {
            scrollSnippet = ""
        }

        return """
        (function() {
          \(scrollSnippet)
          const vh = window.innerHeight || 636;
          let vx = \(x), vy = \(y);
          // Also handle document-relative y > vh cleanly by scrolling it into viewport!
          if (vy > vh) {
            const targetScroll = Math.max(0, vy - vh * 0.5);
            window.scrollTo({ top: targetScroll, left: 0, behavior: 'instant' });
            vy = vy - (window.scrollY || window.pageYOffset || 0);
          }
          const beforeUrl = window.location.href || '';
          let el = document.elementFromPoint(vx, vy);
          // Descend into open Shadow DOM hosts so Shadow DOM buttons/links tap accurately!
          let sdDepth = 0;
          while (el && el.shadowRoot && typeof el.shadowRoot.elementFromPoint === 'function' && sdDepth < 8) {
            const inner = el.shadowRoot.elementFromPoint(vx, vy);
            if (!inner || inner === el) break;
            el = inner;
            sdDepth++;
          }
          if (!el) {
            return JSON.stringify({ focused_input: null, clicked: false, before_url: beforeUrl, likely_nav: false });
          }
          const editable = el.closest('input, textarea');
          if (editable) {
            const rawType = (editable.tagName === 'TEXTAREA') ? 'textarea' : (editable.type || 'text').toLowerCase();
            if (rawType !== 'submit' && rawType !== 'button' && rawType !== 'reset' && rawType !== 'checkbox' && rawType !== 'radio' && rawType !== 'hidden') {
              editable.focus();
              let iid = editable.getAttribute('data-vglass-id');
              if (!iid) {
                iid = 'in_focus_' + Math.floor(Math.random() * 10000);
                editable.setAttribute('data-vglass-id', iid);
              }
              const r = editable.getBoundingClientRect();
              const sx = window.scrollX || 0, sy = window.scrollY || 0;
              const kind = (rawType === 'search' || rawType === 'password' || rawType === 'email' || rawType === 'url' || rawType === 'tel' || rawType === 'number' || rawType === 'textarea') ? rawType : 'text';
              return JSON.stringify({
                focused_input: {
                  id: iid,
                  x: Math.round((r.left + sx) * 10) / 10,
                  y: Math.round((r.top + sy) * 10) / 10,
                  w: Math.round(r.width * 10) / 10,
                  h: Math.round(r.height * 10) / 10,
                  kind: kind,
                  val: (rawType === 'password') ? '' : (editable.value || '').slice(0, 256),
                  ph: (editable.placeholder || '').slice(0, 120)
                },
                clicked: true,
                before_url: beforeUrl,
                likely_nav: false
              });
            }
          }
          let anchor = null;
          let cur = el, sdUp = 0;
          while (cur && !anchor && sdUp < 8) {
            if (typeof cur.closest === 'function') anchor = cur.closest('a[href]');
            if (!anchor) {
              const root = cur.getRootNode && cur.getRootNode();
              cur = (root && root.host) ? root.host : null;
              sdUp++;
            }
          }
          let likelyNav = false;
          if (anchor) {
            const href = (anchor.getAttribute('href') || '').trim().toLowerCase();
            if (href && !href.startsWith('#') && !href.startsWith('javascript:')) likelyNav = true;
          }
          if (!likelyNav && typeof el.closest === 'function' && el.closest('[role="link"]')) {
            likelyNav = true;
          }
          const btn = typeof el.closest === 'function' ? el.closest('button, input') : null;
          if (btn && (btn.type || '').toLowerCase() === 'submit') likelyNav = true;

          const common = { bubbles: true, cancelable: true, view: window, clientX: vx, clientY: vy, button: 0 };
          try { el.dispatchEvent(new PointerEvent('pointerdown', common)); } catch (e) {}
          el.dispatchEvent(new MouseEvent('mousedown', common));
          try { el.dispatchEvent(new PointerEvent('pointerup', common)); } catch (e) {}
          el.dispatchEvent(new MouseEvent('mouseup', common));
          if (typeof el.click === 'function') {
            el.click();
          } else {
            el.dispatchEvent(new MouseEvent('click', common));
          }
          return JSON.stringify({ focused_input: null, clicked: true, before_url: beforeUrl, likely_nav: likelyNav });
        })();
        """
    }

    static func inputJS(id: String, value: String, submit: Bool) -> String {
        let escapedId = jsEscape(id)
        let escapedVal = jsEscape(value)
        return """
        (function() {
          let el = document.querySelector('[data-vglass-id="' + \(escapedId) + '"]');
          if (!el && document.activeElement && (document.activeElement.tagName === 'INPUT' || document.activeElement.tagName === 'TEXTAREA')) {
            el = document.activeElement;
          }
          if (!el) return JSON.stringify({ ok: false });
          el.focus();
          const proto = el.tagName === 'TEXTAREA' ? HTMLTextAreaElement.prototype : HTMLInputElement.prototype;
          const desc = Object.getOwnPropertyDescriptor(proto, 'value');
          if (desc && desc.set) {
            desc.set.call(el, \(escapedVal));
          } else {
            el.value = \(escapedVal);
          }
          el.dispatchEvent(new Event('input', { bubbles: true }));
          el.dispatchEvent(new Event('change', { bubbles: true }));
          if (\(submit ? "true" : "false")) {
            const keyEv = { key: 'Enter', code: 'Enter', keyCode: 13, which: 13, bubbles: true, cancelable: true };
            el.dispatchEvent(new KeyboardEvent('keydown', keyEv));
            el.dispatchEvent(new KeyboardEvent('keypress', keyEv));
            el.dispatchEvent(new KeyboardEvent('keyup', keyEv));
            const form = el.form || el.closest('form');
            if (form) {
              if (typeof form.requestSubmit === 'function') {
                try { form.requestSubmit(); } catch (e) { form.submit(); }
              } else {
                form.submit();
              }
            }
          }
          return JSON.stringify({ ok: true });
        })();
        """
    }

    static let waitOneRAFJS: String = """
    Promise.race([
      new Promise(resolve => requestAnimationFrame(() => resolve(true))),
      new Promise(resolve => setTimeout(() => resolve(false), 60))
    ])
    """

    private static func jsEscape(_ s: String) -> String {
        guard let data = try? JSONSerialization.data(withJSONObject: [s], options: []),
              let arr = String(data: data, encoding: .utf8),
              arr.count >= 2
        else {
            return "\"\""
        }
        return String(arr.dropFirst().dropLast())
    }
}

// MARK: - Glass Session Errors

enum GlassSessionError: Error, CustomStringConvertible {
    case ssrfBlocked(String)
    case sessionNotFound(String)
    case tileOutOfRange(String)
    case tooManySessions(Int)
    case navigationFailed(String)
    case timeout(String)
    case extractionFailed(String)

    var description: String {
        switch self {
        case .ssrfBlocked(let msg): return msg
        case .sessionNotFound(let id): return "Session not found: \(id)"
        case .tileOutOfRange(let msg): return msg
        case .tooManySessions(let max): return "Max concurrent sessions reached (\(max))"
        case .navigationFailed(let msg): return "Navigation failed: \(msg)"
        case .timeout(let msg): return "Timed out: \(msg)"
        case .extractionFailed(let msg): return "Extraction failed: \(msg)"
        }
    }
}

// MARK: - Isolated Per-Session WKWebView (Retina Tiles + Canvas H.264)

final class GlassSession: NSObject, WKNavigationDelegate, WKUIDelegate {
    static let safariMobileUA = "Mozilla/5.0 (iPhone; CPU iPhone OS 18_3 like Mac OS X) AppleWebKit/605.1.15 (KHTML, like Gecko) Version/18.3 Mobile/15E148 Safari/604.1"
    static let maxTileCount = 30

    let sessionId: String
    let ssrfGuard: SSRFGuard
    var width: Int
    var height: Int
    var dpr: Double
    var requestedMode: String = "auto"
    var darkMode: Bool = false

    var lastActivity: Date = Date()
    private var seq: Int = 0
    private var lastMode: String = "tiles"
    private var lastStickyCanvas: Bool = false
    private var lastDocH: Int = 636

    // Thread-safe tile & frame cache (allows lock-only <0.3ms RAM hits off Main Thread!)
    private let cacheLock = NSLock()
    private var frameCache: [String: Data] = [:]
    private var frameOrder: [String] = []
    private let maxCachedFrames = 12
    private var tileCache: [String: TileResult] = [:]
    private var tileOrder: [String] = []
    private let maxCachedTiles = 24

    // Per-session FIFO serial queue on Main Thread for ALL WKWebView scroll/capture ops
    // (guarantees tile fetches, background Tile 1 prefetch, and taps never race over window.scrollY!)
    private var isCaptureBusy: Bool = false
    private var captureQueue: [(cancelIfSeqNot: Int?, onCancel: (() -> Void)?, work: (@escaping () -> Void) -> Void)] = []
    private var inFlightTileWaiters: [String: [(Result<TileResult, GlassSessionError>) -> Void]] = [:]

    private var window: NSWindow?
    private var webView: WKWebView?
    private var dataStore: WKWebsiteDataStore?
    private var contentRuleList: WKContentRuleList?
    private var messageProxy: WeakScriptMessageHandler?
    private let encodeQueue = DispatchQueue(label: "violet.glass.encode", qos: .userInitiated)
    private let h264Encoder = GlassH264Encoder()

    private var isNavigating: Bool = false
    private var didFinishCurrentNav: Bool = true
    private var navGeneration: UInt64 = 0
    private var loadGeneration: UInt64 = 0
    private var isClosed: Bool = false
    private var pendingPolicyCheckCount: Int = 0
    private var policyCheckWaiters: [() -> Void] = []
    private var lastInteractionAt: Date = .distantPast
    private var navContinuation: ((Result<Void, GlassSessionError>) -> Void)?
    private var navTimeoutWork: DispatchWorkItem?
    private var earlyCheckWork: DispatchWorkItem?
    private var earlyOpenCompletion: ((Result<VdsPage, GlassSessionError>) -> Void)?
    private var refreshWaiters: [() -> Void] = []
    private var lastSSRFError: String?
    private var processTerminated: Bool = false

    init(
        sessionId: String,
        width: Int,
        height: Int,
        dpr: Double,
        darkMode: Bool,
        ssrfGuard: SSRFGuard,
        contentRuleList: WKContentRuleList?,
        prewarmed: PrewarmedWebView? = nil
    ) {
        self.sessionId = sessionId
        self.width = max(240, min(1024, width))
        self.height = max(320, min(2048, height))
        self.dpr = max(1.0, min(3.0, dpr))
        self.darkMode = darkMode
        self.ssrfGuard = ssrfGuard
        self.contentRuleList = contentRuleList
        self.lastDocH = self.height
        super.init()
        if let warm = prewarmed {
            adoptPrewarmed(warm)
        } else {
            setupWebView()
        }
    }

    static func createPrewarmed(width: Int = 360, height: Int = 636, contentRuleList: WKContentRuleList?) -> PrewarmedWebView {
        let store = WKWebsiteDataStore.nonPersistent()
        let config = WKWebViewConfiguration()
        config.websiteDataStore = store
        config.defaultWebpagePreferences.preferredContentMode = .mobile
        config.defaultWebpagePreferences.allowsContentJavaScript = true
        // Allow user-tapped JS window.open() / target="_blank" to reach WKUIDelegate.createWebViewWith,
        // which strictly gates same-WebView navigation on recent user interaction and never opens popups.
        config.preferences.javaScriptCanOpenWindowsAutomatically = true
        config.mediaTypesRequiringUserActionForPlayback = []
        config.suppressesIncrementalRendering = false

        let ucc = WKUserContentController()
        let proxy = WeakScriptMessageHandler()
        ucc.add(proxy, name: "vglass")
        ucc.addUserScript(WKUserScript(
            source: VdsScripts.domReadyUserScript,
            injectionTime: .atDocumentStart,
            forMainFrameOnly: true
        ))
        if let rules = contentRuleList {
            ucc.add(rules)
        }
        config.userContentController = ucc

        let frame = NSRect(x: 0, y: 0, width: width, height: height)
        let wv = WKWebView(frame: frame, configuration: config)
        wv.customUserAgent = Self.safariMobileUA
        wv.setValue(false, forKey: "drawsBackground")

        let winRect = NSRect(x: 0, y: 0, width: width, height: height)
        let win = NSWindow(
            contentRect: winRect,
            styleMask: [.borderless],
            backing: .buffered,
            defer: false
        )
        win.isReleasedWhenClosed = false
        win.isOpaque = false
        win.backgroundColor = .clear
        win.alphaValue = 0.005
        win.hasShadow = false
        win.ignoresMouseEvents = true
        win.level = NSWindow.Level(rawValue: Int(CGWindowLevelForKey(.desktopWindow)))
        win.collectionBehavior = [.transient, .ignoresCycle, .canJoinAllSpaces]
        win.appearance = NSAppearance(named: .aqua)
        win.contentView = wv
        win.orderBack(nil)

        return PrewarmedWebView(window: win, webView: wv, dataStore: store, messageProxy: proxy)
    }

    private func adoptPrewarmed(_ warm: PrewarmedWebView) {
        self.window = warm.window
        self.webView = warm.webView
        self.dataStore = warm.dataStore
        self.messageProxy = warm.messageProxy
        warm.messageProxy.target = self
        warm.webView.navigationDelegate = self
        warm.webView.uiDelegate = self
        if let rules = contentRuleList {
            warm.webView.configuration.userContentController.removeAllContentRuleLists()
            warm.webView.configuration.userContentController.add(rules)
        }
        warm.window.setFrame(NSRect(x: 0, y: 0, width: width, height: height), display: false)
        warm.webView.frame = NSRect(x: 0, y: 0, width: width, height: height)
        warm.window.appearance = NSAppearance(named: darkMode ? .darkAqua : .aqua)
        self.processTerminated = false
    }

    private func setupWebView() {
        let warm = Self.createPrewarmed(width: width, height: height, contentRuleList: contentRuleList)
        adoptPrewarmed(warm)
    }

    func resizeIfNeeded(width: Int, height: Int, dpr: Double, darkMode: Bool) {
        let newW = max(240, min(1024, width))
        let newH = max(320, min(2048, height))
        let newDpr = max(1.0, min(3.0, dpr))
        self.dpr = newDpr
        if processTerminated || webView == nil {
            self.width = newW
            self.height = newH
            self.darkMode = darkMode
            teardown()
            setupWebView()
            return
        }
        if newW != self.width || newH != self.height {
            self.width = newW
            self.height = newH
            window?.setFrame(NSRect(x: 0, y: 0, width: newW, height: newH), display: false)
            webView?.frame = NSRect(x: 0, y: 0, width: newW, height: newH)
            clearTiles()
        }
        if darkMode != self.darkMode {
            self.darkMode = darkMode
            window?.appearance = NSAppearance(named: darkMode ? .darkAqua : .aqua)
        }
    }

    func cancelInFlightLoad(reason: String) {
        loadGeneration &+= 1
        webView?.stopLoading()
        earlyCheckWork?.cancel()
        earlyCheckWork = nil
        cancelPendingNavigation(with: .navigationFailed(reason))
        if let pendingOpen = earlyOpenCompletion {
            earlyOpenCompletion = nil
            pendingOpen(.failure(.navigationFailed(reason)))
        }
        notifyRefreshWaiters()
        drainPolicyCheckWaiters()
        let pendingCaptures = captureQueue
        captureQueue.removeAll()
        for item in pendingCaptures {
            item.onCancel?()
        }
    }

    func teardown() {
        isClosed = true
        loadGeneration &+= 1
        cancelPendingNavigation(with: .navigationFailed("Session closed"))
        earlyCheckWork?.cancel()
        earlyCheckWork = nil
        if let pendingOpen = earlyOpenCompletion {
            earlyOpenCompletion = nil
            pendingOpen(.failure(.navigationFailed("Session closed")))
        }
        notifyRefreshWaiters()
        drainPolicyCheckWaiters()
        let pendingCaptures = captureQueue
        captureQueue.removeAll()
        for item in pendingCaptures {
            item.onCancel?()
        }
        let waiters = inFlightTileWaiters
        inFlightTileWaiters.removeAll()
        for (_, list) in waiters {
            for w in list { w(.failure(.sessionNotFound(sessionId))) }
        }
        messageProxy?.target = nil
        messageProxy = nil
        webView?.configuration.userContentController.removeScriptMessageHandler(forName: "vglass")
        webView?.stopLoading()
        webView?.navigationDelegate = nil
        webView?.uiDelegate = nil
        webView?.removeFromSuperview()
        window?.orderOut(nil)
        window?.close()
        window = nil
        webView = nil
        dataStore = nil
        cacheLock.lock()
        frameCache.removeAll()
        frameOrder.removeAll()
        tileCache.removeAll()
        tileOrder.removeAll()
        cacheLock.unlock()
        let enc = self.h264Encoder
        encodeQueue.async { enc.invalidate() }
    }

    // MARK: - Lock-Safe Frame & Tile Caches

    func getFrame(seq: Int, canvasId: String?) -> Data? {
        let key = (canvasId != nil && !canvasId!.isEmpty) ? "\(seq):\(canvasId!)" : "\(seq)"
        cacheLock.lock()
        defer { cacheLock.unlock() }
        return frameCache[key]
    }

    private func storeFrame(_ data: Data, seq: Int, canvasId: String?) {
        let key = (canvasId != nil && !canvasId!.isEmpty) ? "\(seq):\(canvasId!)" : "\(seq)"
        cacheLock.lock()
        frameCache[key] = data
        frameOrder.removeAll { $0 == key }
        frameOrder.append(key)
        while frameOrder.count > maxCachedFrames {
            let evicted = frameOrder.removeFirst()
            frameCache.removeValue(forKey: evicted)
        }
        cacheLock.unlock()
    }

    func getCachedTile(idx: Int, seq reqSeq: Int?) -> TileResult? {
        cacheLock.lock()
        defer { cacheLock.unlock() }
        if let s = reqSeq {
            return tileCache["\(s):\(idx)"]
        }
        return tileCache["\(self.seq):\(idx)"]
    }

    private func storeTile(_ tile: TileResult) {
        let key = "\(tile.seq):\(tile.idx)"
        cacheLock.lock()
        tileCache[key] = tile
        tileOrder.removeAll { $0 == key }
        tileOrder.append(key)
        while tileOrder.count > maxCachedTiles {
            let evicted = tileOrder.removeFirst()
            tileCache.removeValue(forKey: evicted)
        }
        cacheLock.unlock()
    }

    private func clearTiles() {
        cacheLock.lock()
        tileCache.removeAll()
        tileOrder.removeAll()
        cacheLock.unlock()
        // Cancel only background prefetches from superseded seqs, invoking their cleanup callbacks!
        var remaining: [(cancelIfSeqNot: Int?, onCancel: (() -> Void)?, work: (@escaping () -> Void) -> Void)] = []
        for item in captureQueue {
            if let reqSeq = item.cancelIfSeqNot, reqSeq != self.seq {
                item.onCancel?()
            } else {
                remaining.append(item)
            }
        }
        captureQueue = remaining
    }

    // MARK: - Per-Session Serial Capture Queue (Main Thread)

    private func enqueueCapture(
        cancelIfSeqNot: Int? = nil,
        onCancel: (() -> Void)? = nil,
        work: @escaping (@escaping () -> Void) -> Void
    ) {
        captureQueue.append((cancelIfSeqNot: cancelIfSeqNot, onCancel: onCancel, work: work))
        drainCaptureQueue()
    }

    private func drainCaptureQueue() {
        guard !isCaptureBusy else { return }
        while !captureQueue.isEmpty {
            let next = captureQueue.removeFirst()
            if let reqSeq = next.cancelIfSeqNot, reqSeq != self.seq {
                next.onCancel?()
                continue
            }
            isCaptureBusy = true
            next.work { [weak self] in
                DispatchQueue.main.async {
                    guard let self = self else { return }
                    self.isCaptureBusy = false
                    self.drainCaptureQueue()
                }
            }
            return
        }
    }

    // MARK: - Open URL (Progressive DOMContentLoaded Frame 1 + Settling)

    func open(url: URL, mode: String, completion: @escaping (Result<VdsPage, GlassSessionError>) -> Void) {
        lastActivity = Date()
        requestedMode = mode
        lastSSRFError = nil
        didFinishCurrentNav = false
        loadGeneration &+= 1
        let openGen = self.loadGeneration
        earlyCheckWork?.cancel()
        earlyCheckWork = nil

        guard !isClosed, let wv = webView else {
            completion(.failure(.navigationFailed("WebView not initialized")))
            return
        }

        // Claim the /v1/open extraction slot ONCE so early DCL/fallback and didFinish NEVER run two extractions!
        var delivered = false
        let deliverOnce: (Result<VdsPage, GlassSessionError>) -> Void = { [weak self] res in
            guard !delivered else { return }
            delivered = true
            self?.earlyCheckWork?.cancel()
            self?.earlyCheckWork = nil
            self?.earlyOpenCompletion = nil
            completion(res)
        }
        self.earlyOpenCompletion = deliverOnce

        var req = URLRequest(url: url, cachePolicy: .useProtocolCachePolicy, timeoutInterval: 18)
        req.setValue("en-US,en;q=0.9", forHTTPHeaderField: "Accept-Language")

        beginNavigation(timeoutSeconds: 14.0) { [weak self] navResult in
            guard let self = self else { return }
            // Only proceed if early progressive path has NOT already claimed earlyOpenCompletion!
            guard let deliver = self.earlyOpenCompletion else { return }
            self.earlyOpenCompletion = nil
            self.earlyCheckWork?.cancel()
            self.earlyCheckWork = nil
            guard !self.isClosed, self.loadGeneration == openGen else {
                deliver(.failure(.navigationFailed("Superseded by newer open or close")))
                return
            }
            switch navResult {
            case .failure(let err):
                if case .timeout = err {
                    if let ssrf = self.lastSSRFError {
                        deliver(.failure(.ssrfBlocked(ssrf)))
                        return
                    }
                    self.settleAndExtract(settleMs: 80, settling: false, focusedInput: nil, prewarmTileIdx: 0, loadGen: openGen, completion: deliver)
                } else {
                    deliver(.failure(err))
                }
            case .success:
                self.adaptiveOpenSettle(elapsedMs: 0, maxMs: 650, focusedInput: nil, loadGen: openGen, completion: deliver)
            }
        }
        wv.load(req)
    }

    func handleScriptMessage(_ body: Any) {
        guard let msg = body as? String, msg == "dcl" else { return }
        attemptEarlyProgressiveExtract(minMainChars: 120, minMainLinks: 6, rescheduleMs: nil)
    }

    private func scheduleEarlyCommitFallback(delayMs: Int = 600) {
        earlyCheckWork?.cancel()
        guard earlyOpenCompletion != nil, !didFinishCurrentNav else { return }
        let work = DispatchWorkItem { [weak self] in
            self?.attemptEarlyProgressiveExtract(minMainChars: 100, minMainLinks: 4, rescheduleMs: 250)
        }
        earlyCheckWork = work
        DispatchQueue.main.asyncAfter(deadline: .now() + .milliseconds(delayMs), execute: work)
    }

    private func attemptEarlyProgressiveExtract(minMainChars: Int, minMainLinks: Int, rescheduleMs: Int?) {
        guard !isClosed, let deliver = earlyOpenCompletion, !didFinishCurrentNav, let wv = webView else { return }
        let openGen = self.loadGeneration
        if let ssrf = lastSSRFError {
            deliver(.failure(.ssrfBlocked(ssrf)))
            return
        }
        wv.evaluateJavaScript(VdsScripts.readinessProbeJS) { [weak self] result, _ in
            guard let self = self, !self.isClosed, self.loadGeneration == openGen,
                  let deliver = self.earlyOpenCompletion, !self.didFinishCurrentNav else { return }
            var mainChars = 0, mainLinks = 0
            var hasCanvas = false, stickyCanvas = false, rootHidden = false, heroHidden = false
            if let str = result as? String,
               let data = str.data(using: .utf8),
               let obj = try? JSONSerialization.jsonObject(with: data) as? [String: Any]
            {
                mainChars = obj["main_chars"] as? Int ?? 0
                mainLinks = obj["main_links"] as? Int ?? 0
                hasCanvas = obj["has_prominent_canvas"] as? Bool ?? false
                stickyCanvas = obj["sticky_canvas"] as? Bool ?? false
                rootHidden = obj["root_hidden"] as? Bool ?? false
                heroHidden = obj["hero_hidden"] as? Bool ?? false
            }
            // Wait for didFinish on fixed/sticky <canvas> apps (tellviolet.com) or opacity:0 hero curtains, else deliver Tile Frame 1 early!
            if !rootHidden && !heroHidden && !(hasCanvas && stickyCanvas) && mainChars >= minMainChars && mainLinks >= minMainLinks {
                self.earlyOpenCompletion = nil
                self.earlyCheckWork?.cancel()
                self.earlyCheckWork = nil
                self.settleAndExtract(settleMs: 0, settling: !self.didFinishCurrentNav, focusedInput: nil, prewarmTileIdx: 0, loadGen: openGen, completion: deliver)
            } else if let nextMs = rescheduleMs {
                self.scheduleEarlyCommitFallback(delayMs: nextMs)
            }
        }
    }

    // MARK: - Refresh Settled Metadata & Visible Tile (POST /v1/refresh)

    func refresh(completion: @escaping (Result<VdsPage, GlassSessionError>) -> Void) {
        lastActivity = Date()
        guard webView != nil else {
            completion(.failure(.navigationFailed("WebView not initialized")))
            return
        }
        if let ssrf = lastSSRFError {
            completion(.failure(.ssrfBlocked(ssrf)))
            return
        }

        if didFinishCurrentNav {
            settleAndExtract(settleMs: 220, settling: false, focusedInput: nil, prewarmTileIdx: 0, completion: completion)
            return
        }

        var fired = false
        let fireOnce = { [weak self] in
            guard !fired else { return }
            fired = true
            guard let self = self else {
                completion(.failure(.extractionFailed("Session closed during refresh")))
                return
            }
            if let ssrf = self.lastSSRFError {
                completion(.failure(.ssrfBlocked(ssrf)))
                return
            }
            self.settleAndExtract(settleMs: 80, settling: false, focusedInput: nil, prewarmTileIdx: 0, completion: completion)
        }
        refreshWaiters.append(fireOnce)
        DispatchQueue.main.asyncAfter(deadline: .now() + 1.2) {
            fireOnce()
        }
    }

    private func notifyRefreshWaiters() {
        let waiters = refreshWaiters
        refreshWaiters.removeAll()
        for w in waiters { w() }
    }

    // MARK: - GET /v1/tile (WebKit Retina Tile Renderer with Exact Bottom Crop & Zero Duplicate Sticky Bars)

    func fetchTile(idx: Int, expectedSeq: Int?, completion: @escaping (Result<TileResult, GlassSessionError>) -> Void) {
        lastActivity = Date()
        guard idx >= 0 && idx < Self.maxTileCount else {
            completion(.failure(.tileOutOfRange("Tile index \(idx) out of range")))
            return
        }
        // Check cache for requested seq first, then current seq (never hang on stale seq!)
        if let reqS = expectedSeq, let cached = getCachedTile(idx: idx, seq: reqS) {
            completion(.success(cached))
            return
        }
        let targetSeq = self.seq
        if let cached = getCachedTile(idx: idx, seq: targetSeq) {
            completion(.success(cached))
            return
        }

        let waiterKey = "\(targetSeq):\(idx)"
        if inFlightTileWaiters[waiterKey] != nil {
            inFlightTileWaiters[waiterKey]?.append(completion)
            return
        }
        inFlightTileWaiters[waiterKey] = [completion]

        // User HTTP tile fetches are NEVER silently dropped (cancelIfSeqNot = nil) so they always resolve!
        enqueueCapture(cancelIfSeqNot: nil) { [weak self] done in
            guard let self = self else { done(); return }
            let renderSeq = self.seq
            if let cached = self.getCachedTile(idx: idx, seq: renderSeq) {
                let list = self.inFlightTileWaiters.removeValue(forKey: waiterKey) ?? []
                for cb in list { cb(.success(cached)) }
                done()
                return
            }
            self.renderTileSerialized(idx: idx, targetSeq: renderSeq) { [weak self] result in
                guard let self = self else { done(); return }
                if case .success(let tile) = result, self.seq == renderSeq, !tile.hasPendingMedia {
                    self.storeTile(tile)
                }
                let list = self.inFlightTileWaiters.removeValue(forKey: waiterKey) ?? []
                for cb in list { cb(result) }
                done()
            }
        }
    }

    private func scheduleBackgroundTilePrefetch(idx: Int, forSeq: Int) {
        guard idx >= 0 && idx < Self.maxTileCount else { return }
        guard getCachedTile(idx: idx, seq: forSeq) == nil else { return }
        let waiterKey = "\(forSeq):\(idx)"
        guard inFlightTileWaiters[waiterKey] == nil else { return }
        inFlightTileWaiters[waiterKey] = []

        enqueueCapture(
            cancelIfSeqNot: forSeq,
            onCancel: { [weak self] in
                guard let self = self else { return }
                let list = self.inFlightTileWaiters.removeValue(forKey: waiterKey) ?? []
                for cb in list {
                    cb(.failure(.tileOutOfRange("Tile request superseded by seq \(self.seq)")))
                }
            }
        ) { [weak self] done in
            guard let self = self, self.seq == forSeq else {
                if let list = self?.inFlightTileWaiters.removeValue(forKey: waiterKey) {
                    for cb in list { cb(.failure(.tileOutOfRange("Superseded"))) }
                }
                done()
                return
            }
            self.renderTileSerialized(idx: idx, targetSeq: forSeq) { [weak self] result in
                guard let self = self else { done(); return }
                if case .success(let tile) = result, self.seq == forSeq, !tile.hasPendingMedia {
                    self.storeTile(tile)
                }
                let list = self.inFlightTileWaiters.removeValue(forKey: waiterKey) ?? []
                for cb in list { cb(result) }
                done()
            }
        }
    }

    private func renderTileSerialized(
        idx: Int,
        targetSeq: Int,
        isInteraction: Bool = false,
        completion: @escaping (Result<TileResult, GlassSessionError>) -> Void
    ) {
        guard let wv = webView else {
            completion(.failure(.navigationFailed("WebView not initialized")))
            return
        }
        let tileH = self.height
        let tileY = idx * tileH
        // Suppress fixed/sticky overlays ONLY on passive scrolled tiles (idx > 0 && !isInteraction);
        // keep tapped menus/modals visible on active interactions!
        let hideSticky = (idx > 0) && !isInteraction

        wv.callAsyncJavaScript(
            VdsScripts.prepareTileJS(tileY: tileY, hideSticky: hideSticky),
            arguments: [:],
            in: nil,
            in: .page
        ) { [weak self] res in
            guard let self = self, let wv = self.webView else {
                completion(.failure(.extractionFailed("Session closed during tile prepare")))
                return
            }

            var actualScrollY = Double(tileY)
            var actualDocH = max(self.lastDocH, self.height)
            var hasPendingMedia = false
            if case .success(let val) = res,
               let str = val as? String,
               let data = str.data(using: .utf8),
               let obj = try? JSONSerialization.jsonObject(with: data) as? [String: Any]
            {
                if let ay = obj["actual_y"] as? Double { actualScrollY = ay }
                if let dh = obj["doc_h"] as? Double { actualDocH = Int(round(dh)) }
                else if let dhInt = obj["doc_h"] as? Int { actualDocH = dhInt }
                if let pm = obj["has_pending_media"] as? Bool { hasPendingMedia = pm }
            }

            let maxDocH = tileH * Self.maxTileCount
            actualDocH = max(self.height, min(maxDocH, actualDocH))
            self.lastDocH = actualDocH

            let restorePage: () -> Void = {
                // Always restore scroll-snap & hidden fixed/sticky elements after snapshot!
                wv.evaluateJavaScript(VdsScripts.restoreStickyJS, completionHandler: nil)
            }

            // Guard against requesting past bottom of document
            if tileY >= actualDocH {
                restorePage()
                completion(.failure(.tileOutOfRange("Tile \(idx) (y=\(tileY)) >= docH (\(actualDocH))")))
                return
            }

            // Exact bottom-tile crop math: zero overlap / repeat when actualScrollY < tileY!
            let cropY = max(0.0, Double(tileY) - actualScrollY)
            let cropH = min(Double(tileH), Double(actualDocH - tileY), Double(self.height) - cropY)
            guard cropH >= 1.0 else {
                restorePage()
                completion(.failure(.tileOutOfRange("Tile \(idx) cropH < 1")))
                return
            }

            let targetPxWidth = min(720, Int(round(Double(self.width) * self.dpr)))
            let backingScale = Double(self.window?.backingScaleFactor ?? NSScreen.main?.backingScaleFactor ?? 2.0)
            let snapshotPoints = max(1.0, Double(targetPxWidth) / max(1.0, backingScale))

            let config = WKSnapshotConfiguration()
            config.rect = CGRect(x: 0, y: cropY, width: Double(self.width), height: cropH)
            config.snapshotWidth = NSNumber(value: snapshotPoints)
            config.afterScreenUpdates = true

            wv.takeSnapshot(with: config) { [weak self] image, error in
                restorePage()
                guard let self = self, let nsImage = image, error == nil,
                      let rawCg = nsImage.cgImage(forProposedRect: nil, context: nil, hints: nil)
                else {
                    completion(.failure(.extractionFailed(error?.localizedDescription ?? "Tile snapshot failed")))
                    return
                }

                let finalTileH = max(1, Int(round(cropH)))
                let finalDocH = actualDocH
                self.encodeQueue.async {
                    let cgImage = Self.clampCGImageWidth(rawCg, maxWidth: targetPxWidth)
                    guard let jpeg = Self.encodeJPEG(cgImage: cgImage, quality: 0.80) else {
                        DispatchQueue.main.async {
                            completion(.failure(.extractionFailed("Tile JPEG encode failed")))
                        }
                        return
                    }
                    let tile = TileResult(
                        jpeg: jpeg,
                        idx: idx,
                        tileY: tileY,
                        tileH: finalTileH,
                        docH: finalDocH,
                        seq: targetSeq,
                        hasPendingMedia: hasPendingMedia
                    )
                    DispatchQueue.main.async {
                        completion(.success(tile))
                    }
                }
            }
        }
    }

    // MARK: - Fast 1-RTT Canvas Scroll Frame (POST /v1/scroll-frame, VideoToolbox H.264 / JPEG)

    func scrollFrame(
        to scrollY: Double,
        quality: String,
        codec: String,
        forceKeyframe: Bool,
        completion: @escaping (Result<ScrollFrameResult, GlassSessionError>) -> Void
    ) {
        lastActivity = Date()
        guard let wv = webView else {
            completion(.failure(.navigationFailed("WebView not initialized")))
            return
        }
        let clampedY = max(0, min(24000, scrollY))
        let isFinal = (quality.lowercased() == "final")
        let useH264 = (codec.lowercased() == "h264")
        let targetPxWidth = isFinal ? min(720, Int(round(Double(width) * dpr))) : min(360, width)
        let jpegQuality: Double = isFinal ? 0.78 : 0.60
        let h264Bitrate = isFinal ? 2_000_000 : 900_000

        let captureAfterScroll: (Any?) -> Void = { [weak self] val in
            guard let self = self, let wv = self.webView else {
                completion(.failure(.extractionFailed("Session closed during scroll-frame")))
                return
            }
            var actualY = clampedY
            var totalH = self.height
            if let str = val as? String,
               let data = str.data(using: .utf8),
               let obj = try? JSONSerialization.jsonObject(with: data) as? [String: Any]
            {
                if let yVal = obj["y"] as? Double { actualY = yVal }
                if let hVal = obj["h"] as? Double { totalH = min(24000, max(self.height, Int(round(hVal)))) }
                else if let hInt = obj["h"] as? Int { totalH = min(24000, max(self.height, hInt)) }
            }

            let backingScale = Double(self.window?.backingScaleFactor ?? NSScreen.main?.backingScaleFactor ?? 2.0)
            let snapshotPoints = max(1.0, Double(targetPxWidth) / max(1.0, backingScale))
            let config = WKSnapshotConfiguration()
            config.rect = CGRect(x: 0, y: 0, width: self.width, height: self.height)
            config.snapshotWidth = NSNumber(value: snapshotPoints)
            config.afterScreenUpdates = isFinal

            wv.takeSnapshot(with: config) { [weak self] image, error in
                guard let self = self, let nsImage = image, error == nil,
                      let rawCg = nsImage.cgImage(forProposedRect: nil, context: nil, hints: nil)
                else {
                    completion(.failure(.extractionFailed(error?.localizedDescription ?? "takeSnapshot failed")))
                    return
                }
                self.seq += 1
                let currentSeq = self.seq
                let modeSnap = self.lastMode
                let stickySnap = self.lastStickyCanvas
                let encRef = self.h264Encoder

                self.encodeQueue.async { [weak self] in
                    let cgImage = Self.clampCGImageWidth(rawCg, maxWidth: targetPxWidth)
                    if useH264 {
                        if let encoded = encRef.encode(cgImage: cgImage, bitrate: h264Bitrate, forceKeyframe: forceKeyframe) {
                            completion(.success(ScrollFrameResult(
                                payload: encoded.annexB,
                                contentType: "video/h264",
                                scrollY: actualY,
                                seq: currentSeq,
                                totalHeight: totalH,
                                mode: modeSnap,
                                width: encoded.width,
                                height: encoded.height,
                                stickyCanvas: stickySnap,
                                isKeyframe: encoded.isKeyframe,
                                codec: "h264"
                            )))
                            return
                        }
                    }
                    guard let jpeg = Self.encodeJPEG(cgImage: cgImage, quality: jpegQuality) else {
                        completion(.failure(.extractionFailed("JPEG encode failed")))
                        return
                    }
                    self?.storeFrame(jpeg, seq: currentSeq, canvasId: nil)
                    completion(.success(ScrollFrameResult(
                        payload: jpeg,
                        contentType: "image/jpeg",
                        scrollY: actualY,
                        seq: currentSeq,
                        totalHeight: totalH,
                        mode: modeSnap,
                        width: cgImage.width,
                        height: cgImage.height,
                        stickyCanvas: stickySnap,
                        isKeyframe: true,
                        codec: "jpeg"
                    )))
                }
            }
        }

        if isFinal {
            wv.callAsyncJavaScript(VdsScripts.scrollFrameJS(y: clampedY), arguments: [:], in: nil, in: .page) { res in
                captureAfterScroll(try? res.get())
            }
        } else {
            wv.evaluateJavaScript(VdsScripts.scrollFrameFastJS(y: clampedY)) { val, _ in
                DispatchQueue.main.asyncAfter(deadline: .now() + .milliseconds(8)) {
                    captureAfterScroll(val)
                }
            }
        }
    }

    // MARK: - Scroll (Backward-Compatible Refresh)

    func scroll(to scrollY: Double, completion: @escaping (Result<VdsPage, GlassSessionError>) -> Void) {
        lastActivity = Date()
        guard let wv = webView else {
            completion(.failure(.navigationFailed("WebView not initialized")))
            return
        }
        let clampedY = max(0, min(24000, scrollY))
        let tileIdx = max(0, Int(floor(clampedY / Double(max(1, self.height)))))
        wv.evaluateJavaScript(VdsScripts.scrollJS(y: clampedY)) { [weak self] _, _ in
            guard let self = self else { return }
            self.settleAndExtract(settleMs: 0, settling: false, focusedInput: nil, prewarmTileIdx: tileIdx, completion: completion)
        }
    }

    // MARK: - Universal Tap on Tiles & Canvas

    private static func documentURL(_ url: String) -> String {
        if let hash = url.firstIndex(of: "#") {
            return String(url[..<hash])
        }
        return url
    }

    private func waitForPendingPolicyChecks(_ body: @escaping () -> Void) {
        if pendingPolicyCheckCount == 0 {
            body()
        } else {
            policyCheckWaiters.append(body)
        }
    }

    private func drainPolicyCheckWaiters() {
        let waiters = policyCheckWaiters
        policyCheckWaiters.removeAll()
        for w in waiters { w() }
    }

    private func drainPolicyCheckWaitersIfIdle() {
        guard pendingPolicyCheckCount == 0 else { return }
        drainPolicyCheckWaiters()
    }

    func tap(x: Double, y: Double, scrollY: Double?, completion: @escaping (Result<VdsPage, GlassSessionError>) -> Void) {
        lastActivity = Date()
        lastInteractionAt = Date()
        lastSSRFError = nil
        guard !isClosed, webView != nil else {
            completion(.failure(.navigationFailed("WebView not initialized")))
            return
        }

        let tapGen = self.loadGeneration
        let effScrollY = scrollY ?? 0.0
        let prewarmIdx = max(0, Int(floor(effScrollY / Double(max(1, self.height)))))

        // Serialize tapJS through the per-session capture queue so it never races with an in-flight
        // background Tile prefetch (which temporarily scrolls & hides sticky headers)!
        enqueueCapture(
            cancelIfSeqNot: nil,
            onCancel: { completion(.failure(.navigationFailed("Session closed or superseded"))) }
        ) { [weak self] done in
            guard let self = self, !self.isClosed, self.loadGeneration == tapGen, let wv = self.webView else {
                done()
                completion(.failure(.navigationFailed("WebView not initialized")))
                return
            }
            let startNavGen = self.navGeneration
            let startUrl = wv.url?.absoluteString ?? ""
            wv.evaluateJavaScript(VdsScripts.tapJS(x: x, y: y, scrollY: scrollY)) { [weak self] result, _ in
                done()
                guard let self = self else { return }
                guard !self.isClosed, self.loadGeneration == tapGen else {
                    completion(.failure(.navigationFailed("Superseded")))
                    return
                }
                var focused: VdsInput? = nil
                var likelyNav = false
                var beforeUrl = startUrl
                if let str = result as? String,
                   let data = str.data(using: .utf8),
                   let parsed = try? JSONDecoder().decode(RawTapResult.self, from: data)
                {
                    focused = parsed.focused_input
                    likelyNav = parsed.likely_nav ?? false
                    if !parsed.before_url.isEmpty {
                        beforeUrl = parsed.before_url
                    }
                }

                if focused != nil {
                    self.runExtraction(settling: false, focusedInput: focused, prewarmTileIdx: prewarmIdx, isInteraction: true, loadGen: tapGen, completion: completion)
                    return
                }

                // Give in-place JS menus/drawers/modals or click-triggered navigations/routers a beat to fire,
                // then wait for any in-flight async SSRF DNS policy check before deciding whether a nav started!
                let navCheckDelay = likelyNav ? 0.10 : 0.14
                DispatchQueue.main.asyncAfter(deadline: .now() + navCheckDelay) { [weak self] in
                    guard let self = self else { return }
                    self.waitForPendingPolicyChecks { [weak self] in
                        guard let self = self else { return }
                        guard !self.isClosed, self.loadGeneration == tapGen else {
                            completion(.failure(.navigationFailed("Superseded")))
                            return
                        }
                        if let ssrf = self.lastSSRFError {
                            completion(.failure(.ssrfBlocked(ssrf)))
                            return
                        }
                        let startedNewNav = (self.navGeneration != startNavGen)
                        if startedNewNav && self.isNavigating {
                            self.beginNavigation(timeoutSeconds: 12.0) { [weak self] navResult in
                                guard let self = self else { return }
                                guard !self.isClosed, self.loadGeneration == tapGen else {
                                    completion(.failure(.navigationFailed("Superseded")))
                                    return
                                }
                                switch navResult {
                                case .failure(let err):
                                    if case .ssrfBlocked = err {
                                        completion(.failure(err))
                                    } else {
                                        self.settleAndExtract(settleMs: 120, settling: false, focusedInput: nil, prewarmTileIdx: 0, loadGen: tapGen, completion: completion)
                                    }
                                case .success:
                                    self.adaptiveOpenSettle(elapsedMs: 0, maxMs: 650, focusedInput: nil, loadGen: tapGen, completion: completion)
                                }
                            }
                        } else if startedNewNav && self.didFinishCurrentNav {
                            // Fast navigation started AND finished during navCheckDelay -> settle new page from tile 0!
                            self.adaptiveOpenSettle(elapsedMs: 0, maxMs: 650, focusedInput: nil, loadGen: tapGen, completion: completion)
                        } else {
                            let currentUrl = self.webView?.url?.absoluteString ?? ""
                            let spaRouteChanged = !currentUrl.isEmpty && !beforeUrl.isEmpty &&
                                Self.documentURL(currentUrl) != Self.documentURL(beforeUrl)
                            if spaRouteChanged {
                                // Client-side SPA route change (history.pushState): settle new view & prewarm tile 0!
                                self.adaptiveOpenSettle(elapsedMs: 0, maxMs: 650, focusedInput: nil, loadGen: tapGen, completion: completion)
                            } else {
                                self.runExtraction(settling: false, focusedInput: nil, prewarmTileIdx: prewarmIdx, isInteraction: true, loadGen: tapGen, completion: completion)
                            }
                        }
                    }
                }
            }
        }
    }

    // MARK: - Input

    func input(id: String, value: String, submit: Bool, completion: @escaping (Result<VdsPage, GlassSessionError>) -> Void) {
        lastActivity = Date()
        lastInteractionAt = Date()
        lastSSRFError = nil
        guard !isClosed, webView != nil else {
            completion(.failure(.navigationFailed("WebView not initialized")))
            return
        }

        let inputGen = self.loadGeneration
        // Serialize inputJS through the per-session capture queue so it never races with Tile prefetch!
        enqueueCapture(
            cancelIfSeqNot: nil,
            onCancel: { completion(.failure(.navigationFailed("Session closed or superseded"))) }
        ) { [weak self] done in
            guard let self = self, !self.isClosed, self.loadGeneration == inputGen, let wv = self.webView else {
                done()
                completion(.failure(.navigationFailed("WebView not initialized")))
                return
            }
            let startNavGen = self.navGeneration
            let startUrl = wv.url?.absoluteString ?? ""
            wv.evaluateJavaScript(VdsScripts.inputJS(id: id, value: value, submit: submit)) { [weak self] _, _ in
                done()
                guard let self = self else { return }
                guard !self.isClosed, self.loadGeneration == inputGen else {
                    completion(.failure(.navigationFailed("Superseded")))
                    return
                }
                if !submit {
                    self.settleAndExtract(settleMs: 0, settling: false, focusedInput: nil, prewarmTileIdx: 0, loadGen: inputGen, completion: completion)
                    return
                }
                DispatchQueue.main.asyncAfter(deadline: .now() + 0.10) { [weak self] in
                    guard let self = self else { return }
                    self.waitForPendingPolicyChecks { [weak self] in
                        guard let self = self else { return }
                        guard !self.isClosed, self.loadGeneration == inputGen else {
                            completion(.failure(.navigationFailed("Superseded")))
                            return
                        }
                        if let ssrf = self.lastSSRFError {
                            completion(.failure(.ssrfBlocked(ssrf)))
                            return
                        }
                        let startedNewNav = (self.navGeneration != startNavGen)
                        if self.isNavigating && startedNewNav {
                            self.beginNavigation(timeoutSeconds: 12.0) { [weak self] navResult in
                                guard let self = self else { return }
                                guard !self.isClosed, self.loadGeneration == inputGen else {
                                    completion(.failure(.navigationFailed("Superseded")))
                                    return
                                }
                                switch navResult {
                                case .failure(let err):
                                    if case .ssrfBlocked = err {
                                        completion(.failure(err))
                                    } else {
                                        self.settleAndExtract(settleMs: 120, settling: false, focusedInput: nil, prewarmTileIdx: 0, loadGen: inputGen, completion: completion)
                                    }
                                case .success:
                                    self.adaptiveOpenSettle(elapsedMs: 0, maxMs: 650, focusedInput: nil, loadGen: inputGen, completion: completion)
                                }
                            }
                        } else if startedNewNav && self.didFinishCurrentNav {
                            self.adaptiveOpenSettle(elapsedMs: 0, maxMs: 650, focusedInput: nil, loadGen: inputGen, completion: completion)
                        } else {
                            let currentUrl = self.webView?.url?.absoluteString ?? ""
                            if !currentUrl.isEmpty && !startUrl.isEmpty && Self.documentURL(currentUrl) != Self.documentURL(startUrl) {
                                self.adaptiveOpenSettle(elapsedMs: 0, maxMs: 650, focusedInput: nil, loadGen: inputGen, completion: completion)
                            } else {
                                self.settleAndExtract(settleMs: 40, settling: false, focusedInput: nil, prewarmTileIdx: 0, loadGen: inputGen, completion: completion)
                            }
                        }
                    }
                }
            }
        }
    }

    // MARK: - Adaptive Readiness, Hit-Map Extraction & Tile/Canvas Pre-Warm

    private func adaptiveOpenSettle(
        elapsedMs: Int,
        maxMs: Int,
        focusedInput: VdsInput?,
        loadGen: UInt64? = nil,
        completion: @escaping (Result<VdsPage, GlassSessionError>) -> Void
    ) {
        guard !isClosed, loadGen == nil || self.loadGeneration == loadGen, let wv = webView else {
            completion(.failure(.extractionFailed("Session closed or superseded during settle")))
            return
        }
        if let ssrf = lastSSRFError {
            completion(.failure(.ssrfBlocked(ssrf)))
            return
        }

        wv.evaluateJavaScript(VdsScripts.readinessProbeJS) { [weak self] result, _ in
            guard let self = self else { return }
            guard !self.isClosed, loadGen == nil || self.loadGeneration == loadGen else {
                completion(.failure(.extractionFailed("Superseded during settle")))
                return
            }
            var visChars = 0, mainChars = 0, mainLinks = 0
            var hasCanvas = false, stickyCanvas = false, rootHidden = false, heroHidden = false
            if let str = result as? String,
               let data = str.data(using: .utf8),
               let obj = try? JSONSerialization.jsonObject(with: data) as? [String: Any]
            {
                visChars = obj["vis_chars"] as? Int ?? 0
                mainChars = obj["main_chars"] as? Int ?? 0
                mainLinks = obj["main_links"] as? Int ?? 0
                hasCanvas = obj["has_prominent_canvas"] as? Bool ?? false
                stickyCanvas = obj["sticky_canvas"] as? Bool ?? false
                rootHidden = obj["root_hidden"] as? Bool ?? false
                heroHidden = obj["hero_hidden"] as? Bool ?? false
            }

            let isCanvasApp = hasCanvas && stickyCanvas
            let readyTiles = !rootHidden && !heroHidden && !isCanvasApp && (mainChars >= 240 || (mainChars >= 100 && mainLinks >= 10))
            let readyCanvas = !rootHidden && !heroHidden && isCanvasApp && elapsedMs >= 240 && visChars >= 12
            if readyTiles || readyCanvas {
                self.settleAndExtract(settleMs: 0, settling: false, focusedInput: focusedInput, prewarmTileIdx: 0, loadGen: loadGen, completion: completion)
                return
            }
            // Only when page is a blank SPA root (visChars < 40 && mainLinks == 0, e.g. tesla.com mounting)
            // OR hidden behind an anti-flicker root/hero opacity curtain (html/body or above-the-fold h1 ancestor opacity < 0.05),
            // extend poll up to 2,600ms so we never cache a blank hero Frame 1!
            let effectiveMaxMs = (rootHidden || heroHidden || (!isCanvasApp && visChars < 40 && mainLinks == 0)) ? 2600 : maxMs
            if elapsedMs >= effectiveMaxMs {
                let stillHydrating = rootHidden || heroHidden || (!isCanvasApp && !readyTiles)
                self.settleAndExtract(settleMs: 0, settling: stillHydrating, focusedInput: focusedInput, prewarmTileIdx: 0, loadGen: loadGen, completion: completion)
                return
            }

            let step = (elapsedMs >= maxMs) ? 50 : 40
            DispatchQueue.main.asyncAfter(deadline: .now() + .milliseconds(step)) { [weak self] in
                self?.adaptiveOpenSettle(elapsedMs: elapsedMs + step, maxMs: maxMs, focusedInput: focusedInput, loadGen: loadGen, completion: completion)
            }
        }
    }

    private func settleAndExtract(
        settleMs: Int,
        settling: Bool,
        focusedInput: VdsInput?,
        prewarmTileIdx: Int,
        loadGen: UInt64? = nil,
        completion: @escaping (Result<VdsPage, GlassSessionError>) -> Void
    ) {
        let proceed = { [weak self] in
            guard let self = self, !self.isClosed, loadGen == nil || self.loadGeneration == loadGen, let wv = self.webView else {
                completion(.failure(.extractionFailed("Session closed or superseded during settle")))
                return
            }
            if let ssrf = self.lastSSRFError {
                completion(.failure(.ssrfBlocked(ssrf)))
                return
            }
            wv.callAsyncJavaScript("return await \(VdsScripts.waitOneRAFJS);", arguments: [:], in: nil, in: .page) { [weak self] _ in
                self?.runExtraction(settling: settling, focusedInput: focusedInput, prewarmTileIdx: prewarmTileIdx, loadGen: loadGen, completion: completion)
            }
        }
        if settleMs <= 0 {
            proceed()
        } else {
            DispatchQueue.main.asyncAfter(deadline: .now() + .milliseconds(settleMs), execute: proceed)
        }
    }

    private func runExtraction(
        settling: Bool,
        focusedInput: VdsInput?,
        prewarmTileIdx: Int,
        isInteraction: Bool = false,
        loadGen: UInt64? = nil,
        completion: @escaping (Result<VdsPage, GlassSessionError>) -> Void
    ) {
        guard !isClosed, loadGen == nil || self.loadGeneration == loadGen, let wv = webView else {
            completion(.failure(.extractionFailed("WebView missing or superseded")))
            return
        }

        wv.evaluateJavaScript(VdsScripts.hitMapJS) { [weak self] result, error in
            guard let self = self else { return }
            guard !self.isClosed, loadGen == nil || self.loadGeneration == loadGen else {
                completion(.failure(.extractionFailed("Superseded during extraction")))
                return
            }
            if let error = error {
                completion(.failure(.extractionFailed(error.localizedDescription)))
                return
            }
            guard let jsonStr = result as? String,
                  let data = jsonStr.data(using: .utf8),
                  let raw = try? JSONDecoder().decode(RawHitMap.self, from: data)
            else {
                completion(.failure(.extractionFailed("Malformed hit-map payload")))
                return
            }

            let tileH = max(1, raw.vh)
            let maxDocH = tileH * Self.maxTileCount
            let clampedH = max(tileH, min(maxDocH, raw.h))
            let tileCount = max(1, min(Self.maxTileCount, (clampedH + tileH - 1) / tileH))

            // Mode classification: "canvas" ONLY when fixed/sticky prominent <canvas> (tellviolet.com)
            // or non-scrolling canvas app (h <= vh * 1.15); all scrollable pages get crisp WebKit Retina "tiles"!
            let resolvedMode: String
            if self.requestedMode == "canvas" {
                resolvedMode = "canvas"
            } else if self.requestedMode == "tiles" || self.requestedMode == "vds" {
                resolvedMode = "tiles"
            } else {
                let isCanvasApp = raw.has_prominent_canvas && (raw.sticky_canvas || Double(clampedH) <= Double(tileH) * 1.15)
                resolvedMode = isCanvasApp ? "canvas" : "tiles"
            }

            self.seq += 1
            let currentSeq = self.seq
            self.lastMode = resolvedMode
            self.lastStickyCanvas = raw.sticky_canvas
            self.lastDocH = clampedH
            self.clearTiles()

            let encodedSession = self.sessionId.addingPercentEncoding(withAllowedCharacters: .urlQueryAllowed) ?? self.sessionId

            let makePage: (String?) -> VdsPage = { snapURL in
                VdsPage(
                    v: 2,
                    session: self.sessionId,
                    url: raw.url.isEmpty ? (wv.url?.absoluteString ?? "") : raw.url,
                    title: raw.title,
                    bg: raw.bg,
                    w: raw.w,
                    h: clampedH,
                    vw: raw.vw,
                    vh: raw.vh,
                    scroll_y: raw.scroll_y,
                    seq: currentSeq,
                    mode: resolvedMode,
                    tile_h: tileH,
                    tile_count: tileCount,
                    settling: settling,
                    sticky_canvas: raw.sticky_canvas,
                    snapshot_url: snapURL,
                    links: Array(raw.links.prefix(500)),
                    inputs: Array(raw.inputs.prefix(100)),
                    reader: Array(raw.reader.prefix(80)),
                    focused_input: focusedInput
                )
            }

            if resolvedMode == "canvas" {
                self.captureCanvasSnapshot(seq: currentSeq) { ok in
                    let snapURL = ok ? "/v1/frame?session=\(encodedSession)&seq=\(currentSeq)" : nil
                    completion(.success(makePage(snapURL)))
                }
                return
            }

            // Tiles mode: pre-warm the visible tile (Tile 0 on open, or current tile on tap) BEFORE returning
            // so the phone's immediate GET /v1/tile hits RAM in <1ms, then prefetch the next tile asynchronously!
            let warmIdx = min(max(0, prewarmTileIdx), tileCount - 1)
            self.enqueueCapture(
                cancelIfSeqNot: nil,
                onCancel: { completion(.failure(.navigationFailed("Session closed or superseded"))) }
            ) { [weak self] done in
                guard let self = self, !self.isClosed, loadGen == nil || self.loadGeneration == loadGen else {
                    done()
                    completion(.failure(.navigationFailed("Superseded")))
                    return
                }
                self.renderTileSerialized(idx: warmIdx, targetSeq: currentSeq, isInteraction: isInteraction) { [weak self] tileRes in
                    guard let self = self else { done(); return }
                    if case .success(let tile) = tileRes, self.seq == currentSeq, !tile.hasPendingMedia {
                        self.storeTile(tile)
                    }
                    done()
                    guard !self.isClosed, loadGen == nil || self.loadGeneration == loadGen else {
                        completion(.failure(.navigationFailed("Superseded")))
                        return
                    }
                    completion(.success(makePage(nil)))
                    if self.seq == currentSeq && warmIdx + 1 < tileCount {
                        self.scheduleBackgroundTilePrefetch(idx: warmIdx + 1, forSeq: currentSeq)
                    }
                }
            }
        }
    }

    private func captureCanvasSnapshot(seq: Int, completion: @escaping (Bool) -> Void) {
        guard let wv = webView else {
            completion(false)
            return
        }

        let targetPxWidth = min(720, Int(round(Double(width) * dpr)))
        let backingScale = Double(window?.backingScaleFactor ?? NSScreen.main?.backingScaleFactor ?? 2.0)
        let snapshotPoints = max(1.0, Double(targetPxWidth) / max(1.0, backingScale))
        let config = WKSnapshotConfiguration()
        config.rect = CGRect(x: 0, y: 0, width: width, height: height)
        config.snapshotWidth = NSNumber(value: snapshotPoints)
        config.afterScreenUpdates = true

        wv.takeSnapshot(with: config) { [weak self] image, error in
            guard let self = self, let nsImage = image, error == nil,
                  let rawCg = nsImage.cgImage(forProposedRect: nil, context: nil, hints: nil)
            else {
                completion(false)
                return
            }
            self.encodeQueue.async { [weak self] in
                let cgImage = Self.clampCGImageWidth(rawCg, maxWidth: targetPxWidth)
                guard let jpeg = Self.encodeJPEG(cgImage: cgImage, quality: 0.78) else {
                    DispatchQueue.main.async { completion(false) }
                    return
                }
                self?.storeFrame(jpeg, seq: seq, canvasId: nil)
                DispatchQueue.main.async { completion(true) }
            }
        }
    }

    private static func clampCGImageWidth(_ rawCg: CGImage, maxWidth: Int) -> CGImage {
        guard rawCg.width > maxWidth else { return rawCg }
        let targetH = max(1, Int(round(Double(rawCg.height) * Double(maxWidth) / Double(rawCg.width))))
        guard let ctx = CGContext(
            data: nil,
            width: maxWidth,
            height: targetH,
            bitsPerComponent: 8,
            bytesPerRow: 0,
            space: CGColorSpaceCreateDeviceRGB(),
            bitmapInfo: CGImageAlphaInfo.premultipliedLast.rawValue
        ) else {
            return rawCg
        }
        ctx.interpolationQuality = .high
        ctx.draw(rawCg, in: CGRect(x: 0, y: 0, width: maxWidth, height: targetH))
        return ctx.makeImage() ?? rawCg
    }

    private static func encodeJPEG(cgImage: CGImage, quality: Double) -> Data? {
        let data = NSMutableData()
        guard let dest = CGImageDestinationCreateWithData(data, UTType.jpeg.identifier as CFString, 1, nil) else {
            return nil
        }
        let opts: [CFString: Any] = [kCGImageDestinationLossyCompressionQuality: quality]
        CGImageDestinationAddImage(dest, cgImage, opts as CFDictionary)
        guard CGImageDestinationFinalize(dest) else {
            return nil
        }
        return data as Data
    }

    // MARK: - Navigation State Helpers

    private func beginNavigation(timeoutSeconds: Double, completion: @escaping (Result<Void, GlassSessionError>) -> Void) {
        cancelPendingNavigation(with: .navigationFailed("Superseded by new navigation"))
        isNavigating = true
        navContinuation = completion

        let work = DispatchWorkItem { [weak self] in
            guard let self = self, self.navContinuation != nil else { return }
            self.finishNavigation(with: .failure(.timeout("Page load exceeded \(timeoutSeconds)s")))
        }
        navTimeoutWork = work
        DispatchQueue.main.asyncAfter(deadline: .now() + timeoutSeconds, execute: work)
    }

    private func finishNavigation(with result: Result<Void, GlassSessionError>) {
        isNavigating = false
        navTimeoutWork?.cancel()
        navTimeoutWork = nil
        let cb = navContinuation
        navContinuation = nil
        cb?(result)
    }

    private func cancelPendingNavigation(with error: GlassSessionError) {
        guard navContinuation != nil else { return }
        finishNavigation(with: .failure(error))
    }

    // MARK: - WKNavigationDelegate (SSRF Firewall on EVERY Navigation & Redirect!)

    func webView(
        _ webView: WKWebView,
        decidePolicyFor navigationAction: WKNavigationAction,
        decisionHandler: @escaping (WKNavigationActionPolicy) -> Void
    ) {
        guard let url = navigationAction.request.url else {
            decisionHandler(.cancel)
            return
        }

        let isMainFrame = navigationAction.targetFrame?.isMainFrame ?? true
        if !isMainFrame {
            let abs = url.absoluteString.lowercased()
            if abs == "about:blank" || abs == "about:srcdoc" {
                decisionHandler(.allow)
                return
            }
        }

        let guardRef = self.ssrfGuard
        if isMainFrame {
            pendingPolicyCheckCount += 1
        }
        DispatchQueue.global(qos: .userInitiated).async { [weak self] in
            let verdict = guardRef.validate(url: url)
            DispatchQueue.main.async {
                switch verdict {
                case .success:
                    decisionHandler(.allow)
                case .failure(let err):
                    if isMainFrame {
                        self?.lastSSRFError = err.description
                        self?.finishNavigation(with: .failure(.ssrfBlocked(err.description)))
                    }
                    decisionHandler(.cancel)
                }
                if isMainFrame, let self = self {
                    self.pendingPolicyCheckCount = max(0, self.pendingPolicyCheckCount - 1)
                    // Defer waiter drain one runloop turn so WebKit's didStartProvisionalNavigation
                    // runs first and increments navGeneration / sets isNavigating = true.
                    DispatchQueue.main.async { [weak self] in
                        self?.drainPolicyCheckWaitersIfIdle()
                    }
                }
            }
        }
    }

    func webView(_ webView: WKWebView, didStartProvisionalNavigation navigation: WKNavigation!) {
        navGeneration &+= 1
        isNavigating = true
        didFinishCurrentNav = false
    }

    func webView(_ webView: WKWebView, didCommit navigation: WKNavigation!) {
        scheduleEarlyCommitFallback()
    }

    func webView(_ webView: WKWebView, didFinish navigation: WKNavigation!) {
        didFinishCurrentNav = true
        notifyRefreshWaiters()
        finishNavigation(with: .success(()))
    }

    func webView(_ webView: WKWebView, didFail navigation: WKNavigation!, withError error: Error) {
        let nsErr = error as NSError
        if nsErr.domain == NSURLErrorDomain && nsErr.code == NSURLErrorCancelled {
            if let ssrf = lastSSRFError {
                finishNavigation(with: .failure(.ssrfBlocked(ssrf)))
            }
            return
        }
        finishNavigation(with: .failure(.navigationFailed(error.localizedDescription)))
    }

    func webView(_ webView: WKWebView, didFailProvisionalNavigation navigation: WKNavigation!, withError error: Error) {
        let nsErr = error as NSError
        if let ssrf = lastSSRFError {
            finishNavigation(with: .failure(.ssrfBlocked(ssrf)))
            return
        }
        if nsErr.domain == "WebKitErrorDomain" && nsErr.code == 102 {
            finishNavigation(with: .failure(.ssrfBlocked("Navigation blocked by policy")))
            return
        }
        if nsErr.domain == NSURLErrorDomain && nsErr.code == NSURLErrorCancelled {
            return
        }
        finishNavigation(with: .failure(.navigationFailed(error.localizedDescription)))
    }

    func webViewWebContentProcessDidTerminate(_ webView: WKWebView) {
        processTerminated = true
        finishNavigation(with: .failure(.navigationFailed("WebContent process terminated")))
    }

    // MARK: - WKUIDelegate (No Popups / No Modal Blocking)

    func webView(
        _ webView: WKWebView,
        createWebViewWith configuration: WKWebViewConfiguration,
        for navigationAction: WKNavigationAction,
        windowFeatures: WKWindowFeatures
    ) -> WKWebView? {
        // Load user-initiated target="_blank" / window.open() links in the SAME WebView instead of
        // silently dropping the click, while blocking unsolicited background popups!
        let isNewWindowTarget = (navigationAction.targetFrame == nil) || !(navigationAction.targetFrame?.isMainFrame ?? true)
        let recentUserAction = Date().timeIntervalSince(lastInteractionAt) < 3.0
        if isNewWindowTarget, recentUserAction, let url = navigationAction.request.url {
            let guardRef = self.ssrfGuard
            let req = navigationAction.request
            pendingPolicyCheckCount += 1
            DispatchQueue.global(qos: .userInitiated).async { [weak self] in
                let verdict = guardRef.validate(url: url)
                DispatchQueue.main.async {
                    guard let self = self else { return }
                    switch verdict {
                    case .success:
                        if !self.isClosed, self.webView === webView {
                            self.navGeneration &+= 1
                            self.isNavigating = true
                            self.didFinishCurrentNav = false
                            webView.load(req)
                        }
                    case .failure(let err):
                        self.lastSSRFError = err.description
                        self.finishNavigation(with: .failure(.ssrfBlocked(err.description)))
                    }
                    self.pendingPolicyCheckCount = max(0, self.pendingPolicyCheckCount - 1)
                    DispatchQueue.main.async { [weak self] in
                        self?.drainPolicyCheckWaitersIfIdle()
                    }
                }
            }
        }
        return nil
    }

    func webView(_ webView: WKWebView, runJavaScriptAlertPanelWithMessage message: String, initiatedByFrame frame: WKFrameInfo, completionHandler: @escaping () -> Void) {
        completionHandler()
    }

    func webView(_ webView: WKWebView, runJavaScriptConfirmPanelWithMessage message: String, initiatedByFrame frame: WKFrameInfo, completionHandler: @escaping (Bool) -> Void) {
        completionHandler(false)
    }

    func webView(_ webView: WKWebView, runJavaScriptTextInputPanelWithPrompt prompt: String, defaultText: String?, initiatedByFrame frame: WKFrameInfo, completionHandler: @escaping (String?) -> Void) {
        completionHandler(nil)
    }
}

// MARK: - Session Manager (Max 6 Concurrent, 5-Min Idle Reaper, 1 Standby WebView)

final class GlassSessionManager {
    let maxSessions = 6
    let idleTimeoutSeconds: TimeInterval = 300 // 5 minutes
    let ssrfGuard: SSRFGuard

    private var sessions: [String: GlassSession] = [:]
    private var contentRuleList: WKContentRuleList?
    private var standbyWebView: PrewarmedWebView?
    private var reaperTimer: Timer?

    init(ssrfGuard: SSRFGuard) {
        self.ssrfGuard = ssrfGuard
        SSRFGuard.compileContentRuleList(allowTestPorts: ssrfGuard.allowTestPorts) { [weak self] list in
            guard let self = self else { return }
            self.contentRuleList = list
            self.replenishStandbyIfNeeded()
        }
        reaperTimer = Timer.scheduledTimer(withTimeInterval: 30.0, repeats: true) { [weak self] _ in
            self?.reapIdleSessions()
        }
    }

    private func replenishStandbyIfNeeded() {
        guard standbyWebView == nil && sessions.count < maxSessions else { return }
        standbyWebView = GlassSession.createPrewarmed(contentRuleList: contentRuleList)
    }

    func reapIdleSessions() {
        let now = Date()
        let expired = sessions.filter { now.timeIntervalSince($0.value.lastActivity) > idleTimeoutSeconds }.map { $0.key }
        for id in expired {
            if let s = sessions.removeValue(forKey: id) {
                s.teardown()
                fputs("[VioletGlass] Reaped idle session '\(id)'\n", stderr)
            }
        }
    }

    func getOrCreateSession(id: String, width: Int, height: Int, dpr: Double, darkMode: Bool) throws -> GlassSession {
        if let existing = sessions[id] {
            existing.resizeIfNeeded(width: width, height: height, dpr: dpr, darkMode: darkMode)
            existing.lastActivity = Date()
            return existing
        }
        reapIdleSessions()
        if sessions.count >= maxSessions {
            if let oldest = sessions.min(by: { $0.value.lastActivity < $1.value.lastActivity }),
               Date().timeIntervalSince(oldest.value.lastActivity) > 60
            {
                oldest.value.teardown()
                sessions.removeValue(forKey: oldest.key)
            } else {
                throw GlassSessionError.tooManySessions(maxSessions)
            }
        }
        let warm = standbyWebView
        standbyWebView = nil
        let session = GlassSession(
            sessionId: id,
            width: width,
            height: height,
            dpr: dpr,
            darkMode: darkMode,
            ssrfGuard: ssrfGuard,
            contentRuleList: contentRuleList,
            prewarmed: warm
        )
        sessions[id] = session
        DispatchQueue.main.asyncAfter(deadline: .now() + 0.05) { [weak self] in
            self?.replenishStandbyIfNeeded()
        }
        return session
    }

    func existingSession(id: String) -> GlassSession? {
        return sessions[id]
    }

    func closeSession(id: String) -> Bool {
        guard let session = sessions.removeValue(forKey: id) else {
            return false
        }
        session.teardown()
        return true
    }

    func closeAll() {
        if let warm = standbyWebView {
            warm.webView.removeFromSuperview()
            warm.window.orderOut(nil)
            warm.window.close()
            standbyWebView = nil
        }
        for (_, session) in sessions {
            session.teardown()
        }
        sessions.removeAll()
    }
}
