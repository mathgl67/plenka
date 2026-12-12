//! filmscan: hardware-independent film scan processing.
//!
//! - [`frames`]: find strips and frames in a holder preview.
//! - [`negative`]: B&W and color negative to positive conversion in density
//!   space.
//! - [`dust`]: dust and speck removal for film without an infrared channel.
//! - [`ice`]: dust and scratch removal from the infrared pass (color film).

pub mod frames;
pub mod ice;
pub mod dust;
pub mod negative;
