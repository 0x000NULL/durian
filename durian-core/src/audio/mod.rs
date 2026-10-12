//! Sound: the YM2610 (SSG, ADPCM-A, ADPCM-B, timers; FM from Plum's OPN core).

pub mod adpcm;
/// Plum's OPN FM core (`plum-core/src/opn` at 9af936e), a COPY: never edit it here (CLEAN-ROOM).
pub mod opn;
pub mod ssg;
pub mod ym2610;
