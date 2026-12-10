//! Privacy & lightweight ad/tracker subresource shield.
//!
//! Zero external dependencies: blocks known ad, analytics, and tracking hosts
//! for subresources (stylesheets, images, beacons) before any socket is opened,
//! enforces strict no-cross-origin Referer policy, and exposes blocked counts
//! for the Faceplate shield indicator.
use std::sync::atomic::{AtomicU64, Ordering};

use crate::url::Url;

static BLOCKED_TOTAL: AtomicU64 = AtomicU64::new(0);

/// Curated set of high-volume ad, analytics, and third-party tracking domains.
/// Matched against the host exact-or-subdomain (`host == d || host.ends_with(".d")`).
const TRACKER_DOMAINS: &[&str] = &[
    // Google Ads / Analytics / Tag Manager
    "doubleclick.net",
    "googlesyndication.com",
    "googleadservices.com",
    "google-analytics.com",
    "googletagmanager.com",
    "googletagservices.com",
    "adservice.google.com",
    "adsense.google.com",
    "analytics.google.com",
    "2mdn.net",
    // Meta / Facebook / Instagram
    "connect.facebook.net",
    "pixel.facebook.com",
    "an.facebook.com",
    "graph.facebook.com",
    // Twitter / X / TikTok / Snap / Pinterest / LinkedIn
    "ads-twitter.com",
    "analytics.twitter.com",
    "static.ads-twitter.com",
    "analytics.tiktok.com",
    "business-api.tiktok.com",
    "tr.snapchat.com",
    "sc-static.net",
    "ct.pinterest.com",
    "px.ads.linkedin.com",
    "snap.licdn.com",
    // Major ad networks & RTB exchanges
    "adnxs.com",
    "adsystem.com",
    "amazon-adsystem.com",
    "aax-us-east.amazon-adsystem.com",
    "rubiconproject.com",
    "pubmatic.com",
    "openx.net",
    "casalemedia.com",
    "criteo.com",
    "criteo.net",
    "taboola.com",
    "outbrain.com",
    "mgid.com",
    "revcontent.com",
    "adroll.com",
    "zedo.com",
    "serving-sys.com",
    "smartadserver.com",
    "sharethrough.com",
    "indexww.com",
    "lijit.com",
    "sovrn.com",
    "media.net",
    "bidswitch.net",
    "rlcdn.com",
    "tapad.com",
    "adsrvr.org",
    "mathtag.com",
    "yieldmo.com",
    "teads.tv",
    "3lift.com",
    "gumgum.com",
    "contextweb.com",
    "spotxchange.com",
    // Analytics, session replay, telemetry & attribution
    "scorecardresearch.com",
    "quantserve.com",
    "quantcount.com",
    "bat.bing.com",
    "clarity.ms",
    "hotjar.com",
    "hotjar.io",
    "mixpanel.com",
    "segment.io",
    "segment.com",
    "cdn.segment.com",
    "amplitude.com",
    "fullstory.com",
    "newrelic.com",
    "nr-data.net",
    "bam.nr-data.net",
    "omtrdc.net",
    "demdex.net",
    "krxd.net",
    "bluekai.com",
    "chartbeat.com",
    "chartbeat.net",
    "parsely.com",
    "optimizely.com",
    "bounceexchange.com",
    "moatads.com",
    "doubleverify.com",
    "adsafeprotected.com",
    "branch.io",
    "adjust.com",
    "appsflyer.com",
    "onesignal.com",
    "permutive.com",
    "permutive.app",
    "piano.io",
    "tinypass.com",
    "kissmetrics.com",
    "crazyegg.com",
    "mouseflow.com",
    "heapanalytics.com",
    "pendo.io",
    "bugsnag.com",
    "sentry.io",
    "browser-intake-datadoghq.com",
];

/// Returns true if `host` matches a known ad/analytics/tracker domain or subdomain.
pub fn is_tracker_host(host: &str) -> bool {
    let h = host
        .trim_start_matches('[')
        .trim_end_matches(']')
        .trim_end_matches('.')
        .to_ascii_lowercase();
    if h.is_empty() {
        return false;
    }
    TRACKER_DOMAINS.iter().any(|&domain| domain_matches(&h, domain))
}

#[inline]
fn domain_matches(host: &str, domain: &str) -> bool {
    if host == domain {
        return true;
    }
    if host.len() > domain.len() && host.ends_with(domain) {
        let dot_idx = host.len() - domain.len() - 1;
        return host.as_bytes()[dot_idx] == b'.';
    }
    false
}

/// Returns true if a subresource URL (stylesheet, image, etc.) should be blocked by the shield.
pub fn is_blocked_subresource(url: &Url) -> bool {
    is_tracker_host(url.host())
}

/// Increment the global tracker/ad shield blocked counter.
pub fn record_blocked(count: u64) {
    if count > 0 {
        BLOCKED_TOTAL.fetch_add(count, Ordering::Relaxed);
    }
}

/// Total number of tracker/ad subresources blocked during this session.
pub fn blocked_count() -> u64 {
    BLOCKED_TOTAL.load(Ordering::Relaxed)
}

/// Reset the session blocked counter (e.g. when clearing browsing data or in tests).
#[allow(dead_code)]
pub fn reset_blocked_count() {
    BLOCKED_TOTAL.store(0, Ordering::Relaxed);
}

/// Compute a privacy-preserving `Referer` header value:
/// - Never sent cross-origin (returns `None`).
/// - Same-origin only, stripped to origin (`scheme://authority/`) so query strings
///   and paths are not leaked.
pub fn referer_for(from: Option<&Url>, to: &Url) -> Option<String> {
    let from = from?;
    if !from.same_origin(to) {
        return None;
    }
    Some(format!(
        "{}://{}/",
        if from.https { "https" } else { "http" },
        from.authority
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn blocks_known_trackers_and_subdomains() {
        for host in [
            "doubleclick.net",
            "ad.doubleclick.net",
            "pagead2.googlesyndication.com",
            "www.google-analytics.com",
            "www.googletagmanager.com",
            "connect.facebook.net",
            "sb.scorecardresearch.com",
            "cdn.taboola.com",
            "widgets.outbrain.com",
            "DOUBLECLICK.NET.",
        ] {
            assert!(is_tracker_host(host), "{host} should be blocked");
        }
    }

    #[test]
    fn allows_legitimate_content_hosts() {
        for host in [
            "example.com",
            "info.cern.ch",
            "en.m.wikipedia.org",
            "news.ycombinator.com",
            "lite.cnn.com",
            "text.npr.org",
            "ladybird.org",
            "github.com",
            "www.rust-lang.org",
            "www.youtube.com",
            "m.youtube.com",
            "i.ytimg.com",
            "yt3.ggpht.com",
            "notdoubleclick.net", // suffix without dot boundary must NOT match
            "localhost",
            "127.0.0.1",
        ] {
            assert!(!is_tracker_host(host), "{host} must NOT be blocked");
        }
    }

    #[test]
    fn suppresses_cross_origin_referer() {
        let a = Url::parse("https://example.com/secret?token=123").unwrap();
        let same = Url::parse("https://example.com/style.css").unwrap();
        let cross = Url::parse("https://cdn.other.org/style.css").unwrap();
        let downgrade = Url::parse("http://example.com/style.css").unwrap();

        assert_eq!(referer_for(Some(&a), &same).as_deref(), Some("https://example.com/"));
        assert_eq!(referer_for(Some(&a), &cross), None);
        assert_eq!(referer_for(Some(&a), &downgrade), None);
        assert_eq!(referer_for(None, &same), None);
    }
}
