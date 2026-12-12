//! filmscan: hardware-independent film scan processing.
//!
//! - [`frames`]: find strips and frames in a holder preview.
//! - [`negative`]: B&W negative to positive conversion in density space.
//! - [`dust`]: dust and speck removal for film without an infrared channel.
//!
//! Planned: color negatives (orange mask), infrared-based dust removal (Digital ICE).

pub mod frames;
pub mod dust;
pub mod negative;
