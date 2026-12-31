//! FL Studio desktop projects (`.flp`). The event container ([`container`], [`event`], [`check`], [`error`]) is
//! vendored from Lemon Studio's `os-flp` (GPL-3.0-or-later, credited in `THIRD_PARTY_NOTICES.md`); the mapping both
//! ways is Honeydew's own: [`import`] reads a project into a [`crate::song::Song`], [`export`] writes one.
//!
//! The event ids are the public FLP event list (as PyFLP and Lemon Studio document it): an id's size class is its
//! range (0–63 a byte, 64–127 a word, 128–191 a dword, 192–255 a varint length and data). IDs above 255 use
//! `0xAC` followed by a little-endian u32; their top nibble selects the same payload widths, including no payload.
//! Unknown events are therefore skipped whole without losing the following event's alignment.

pub mod check;
pub mod container;
pub mod error;
pub mod event;
pub mod export;
pub mod import;
pub mod mixer;
pub mod wrapper;

pub use check::check_alignment;
pub use container::{Chunk, ChunkBody, FlpFile, Header, Tag};
pub use event::{Event, Value};

/// The file type.
pub const FLP_EXT: &str = "flp";

/// The event ids Honeydew reads or writes.
pub(crate) mod id {
    pub const CH_ENABLED: u32 = 0;
    /// Before FL 4: the channel's volume and pan bytes.
    pub const CH_VOL_BYTE: u32 = 2;
    pub const CH_PAN_BYTE: u32 = 3;
    pub const CH_TYPE: u32 = 21;
    /// Before the word event 104: the channel's mixer insert, signed.
    pub const CH_TARGET_BYTE: u32 = 22;
    pub const CH_LOCKED: u32 = 32;
    pub const PL_COLOR_FLAG: u32 = 43;
    pub const CH_COLOR_FLAG: u32 = 41;
    pub const TIME_NUM: u32 = 17;
    pub const TIME_DEN: u32 = 18;
    pub const ARR_UNKNOWN: u32 = 36;
    pub const CH_END: u32 = 51;
    pub const PAT_META_END: u32 = 52;
    pub const CH_NEW: u32 = 64;
    pub const PAT_NEW: u32 = 65;
    /// Before FL 3.4: the tempo in whole BPM; 93 adds thousandths.
    pub const TEMPO_COARSE: u32 = 66;
    /// Before the Levels blob: the channel's volume and pan words.
    pub const CH_VOL_WORD: u32 = 72;
    pub const CH_PAN_WORD: u32 = 73;
    pub const TEMPO_FINE: u32 = 93;
    pub const MX_SLOT: u32 = 98;
    pub const ARR_NEW: u32 = 99;
    pub const ARR_CURRENT: u32 = 100;
    pub const CH_TARGET: u32 = 104;
    pub const CH_COLOR: u32 = 128;
    pub const CH_ROOT: u32 = 135;
    pub const CH_GROUP: u32 = 145;
    pub const MX_OUTPUT: u32 = 147;
    pub const MX_COLOR: u32 = 149;
    pub const PAT_COLOR: u32 = 150;
    pub const MX_INPUT: u32 = 154;
    pub const PLUGIN_ICON: u32 = 155;
    pub const TEMPO: u32 = 156;
    pub const BUILD: u32 = 159;
    pub const PAT_LENGTH: u32 = 164;
    pub const PLAYLIST_FIX: u32 = 169;
    pub const PAT_171: u32 = 171;
    /// Before 203: the channel's name.
    pub const CH_NAME_OLD: u32 = 192;
    pub const PAT_NAME: u32 = 193;
    pub const TITLE: u32 = 194;
    pub const SAMPLE_PATH: u32 = 196;
    pub const VERSION: u32 = 199;
    pub const PLUGIN_NAME: u32 = 201;
    pub const DISPLAY_NAME: u32 = 203;
    pub const MX_NAME: u32 = 204;
    pub const PLUGIN_REC: u32 = 212;
    pub const PLUGIN_STATE: u32 = 213;
    pub const INIT_CONTROLS: u32 = 216;
    pub const CH_LEVELS: u32 = 219;
    pub const PAT_NOTES: u32 = 224;
    pub const MX_PARAMS: u32 = 225;
    pub const AUTO_LINK: u32 = 227;
    pub const PLAYLIST: u32 = 233;
    pub const AUTO_DATA: u32 = 234;
    pub const MX_ROUTES: u32 = 235;
    pub const MX_FLAGS: u32 = 236;
    pub const WORK_TIME: u32 = 237;
    pub const PL_TRACK: u32 = 238;
    pub const PL_NAME: u32 = 239;
    pub const ARR_NAME: u32 = 241;
    pub const PAT_252: u32 = 252;
    pub const PAT_253: u32 = 253;
    /// A Layer channel's child, by its channel number; one event each.
    pub const CH_LAYER_CHILD: u32 = 94;
    /// A channel's sample and Misc settings; ints at 68 and 72 are its key zone (0 and 256: none).
    pub const CH_SAMPLE_SETTINGS: u32 = 215;
}

#[cfg(test)]
pub(crate) mod tests;
