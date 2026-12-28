//! What Violet's stores are made of: the OS Store (apps/open/osstore) and the App Store (apps/open/store) are one
//! design (companion/mac/taste/os-store, version 8; docs/design/os-store/settled.md), so they draw with the same
//! parts. `parts` are the keys, signs and lines, `pics` the phones, `page` a whole page: laid out, drawn and touched;
//! `turn` moves one page over another, `pages` is that for an application whose pages all come from the right, and `ready` has the page
//! under it drawn before a finger asks for it; `arrival` is what a page shows of something that comes: its key, and the picture over it
//! that comes into focus; `stars` are those this phone gave. `worn` is what comes with the phone in more than one form, as the OS Store
//! and Home speak of it. `depth` is whole phones close behind each other, on black (Time Machine). `product` is the page of an app, in the App Store and in My Violet,
//! `versions` the one of its versions, `head` the head of a page that goes away with what scrolls and comes back, and `tones` what a page is drawn in that is there for light and for dark. `apart` writes a file and `meter` says what took
//! long: what draws waits for nothing.
pub mod apart;
pub mod arrival;
mod blend;
pub mod depth;
pub mod head;
mod lens;
pub mod meter;
pub mod page;
pub mod pages;
pub mod parts;
pub mod pics;
pub mod product;
pub mod ready;
pub mod stars;
pub mod tones;
pub mod turn;
pub mod versions;
pub mod worn;
