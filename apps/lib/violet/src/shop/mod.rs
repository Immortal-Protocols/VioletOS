//! What Violet's stores are made of: the OS Store (apps/open/osstore) and the App Store (apps/open/store) are one
//! design (companion/mac/taste/os-store, version 8; docs/design/os-store/settled.md), so they draw with the same
//! parts. `parts` are the keys, signs and lines, `pics` the phones, `page` a whole page: laid out, drawn and touched;
//! `turn` moves one page over another, `pages` is that for an application whose pages all come from the right, and `ready` has the page
//! under it drawn before a finger asks for it; `arrival` is what a page shows of something that comes: its key, and the picture over it
//! that comes into focus; `stars` are those this phone gave. `worn` is what comes with the phone in more than one form, as the OS Store
//! and Home speak of it. `depth` is whole phones close behind each other, on black (Time Machine). `product` is the page of an app, in the App Store and in My Violet,
//! `strip` is pages side by side under a finger, `bar` what stands at the foot of a store's first pages, `find` its search and `sift` what stays of a page of phones and what goes when others are wanted.
//! `versions` is the page of an app's versions, and `tones` what a page is drawn in that is there for light and for dark. `apart` writes a file and `meter` says what took
//! long: what draws waits for nothing.
pub mod apart;
pub mod arrival;
pub mod bar;
mod blend;
pub mod depth;
pub mod find;
pub mod foot;
mod lens;
pub mod meter;
pub mod page;
pub mod pages;
pub mod parts;
pub mod pics;
pub mod product;
pub mod ready;
pub mod selector;
pub mod sift;
pub mod stars;
pub mod strip;
pub mod tones;
pub mod turn;
pub mod versions;
pub mod worn;
