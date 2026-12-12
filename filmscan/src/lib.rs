//! filmscan: hardware-independent film scan processing.
//!
//! - [`frames`]: find strips and frames in a holder preview.
//! - [`negative`]: B&W negative to positive conversion in density space.
//!
//! Planned: color negatives (orange mask), infrared-based dust removal.

pub mod frames;
pub mod negative;
