//! Maps and Compass share Lastbook's spatial database and one permission-controlled GPS source.
mod archive;
mod destination;
mod interface;
mod world;
pub use interface::run;
