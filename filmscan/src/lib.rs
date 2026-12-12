//! filmscan: hardware-independent film scan processing.
//!
//! - [`frames`]: find strips and frames in a holder preview.
//!
//! Planned: negative inversion (B&W, then color with orange-mask removal),
//! infrared-based dust removal.

pub mod frames;
