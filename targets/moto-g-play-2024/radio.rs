//! Moto G Play (2024) Radio service.
#[cfg(fogona_wlan)]
#[path = "wlan/service.rs"]
mod wlan;
#[cfg(fogona_wlan)]
pub use wlan::run;

#[cfg(not(fogona_wlan))]
#[path = "radio_diagnostic.rs"]
mod diagnostic;
#[cfg(not(fogona_wlan))]
pub use diagnostic::run;
