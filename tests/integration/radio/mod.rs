//! Radio's handset Wi-Fi station as the host can build it: the shipped
//! sources of targets/moto-g-pure (the scan, the station frames, the driver,
//! SAE, EAP and its BearSSL TLS client, the credential record and join.rs),
//! unchanged, against the firmware's register model (test_radio_bus.rs, the
//! same one test_pmf.rs drives) with a software access point plugged into it
//! (ap.rs). Only hostap's 4-way handshake is not here: on the handset it
//! takes the PMK join.rs hands over (`Env::handshake`), and these tests check
//! that PMK against the access point's own; `make test-wpa` runs hostap's
//! handshake with the same key managements.
#[path = "../../../targets/moto-g-pure/passive_scan.rs"]
pub mod passive_scan;
#[path = "../../../targets/moto-g-pure/pmf.rs"]
pub mod pmf;
#[path = "../../../targets/moto-g-pure/phone_clock.rs"]
pub mod phone_clock;
#[path = "../../../targets/moto-g-pure/sae.rs"]
pub mod sae;
#[path = "../../../targets/moto-g-pure/eap.rs"]
pub mod eap;
#[path = "../../../targets/moto-g-pure/softap.rs"]
pub mod softap;
#[path = "../../../targets/moto-g-pure/station.rs"]
pub mod station;
#[path = "../../../targets/moto-g-pure/wlan_axi.rs"]
pub mod wlan_axi;
#[path = "../../../targets/moto-g-pure/credential.rs"]
pub mod credential;
#[path = "../../../targets/moto-g-pure/join.rs"]
pub mod join;
/// The firmware's registers, rings and DMA, and its answers.
#[path = "../../../targets/moto-g-pure/test_radio_bus.rs"]
pub mod radio_io;
pub mod ap;

/// The driver starts from `Axi::started`; the firmware download is not
/// under test here (targets/moto-g-pure/test_radio.rs has it).
pub mod wlan_download {
    pub trait Transport {
        type Error;
        fn command(&mut self, frame: &[u8]) -> Result<(), Self::Error>;
        fn command_result(&mut self) -> Result<&[u8], Self::Error>;
        fn data(&mut self, frame: &[u8]) -> Result<(), Self::Error>;
    }
    pub enum Error<E> {
        Image,
        Bus(E),
    }
    pub fn upload<T: Transport>(_: &[u8], _: &mut u8, _: &mut T) -> Result<(), Error<T::Error>> {
        Err(Error::Image)
    }
}
