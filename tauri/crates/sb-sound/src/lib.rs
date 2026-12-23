//! The sound files of FromSoftware's games: FMOD sample banks and event projects (DS1 to Sekiro), Wwise banks and sounds
//! (from Elden Ring on), and the rules sounds are named by.
//!
//! Only what the Sound Editor shows is read; the audio itself is left to vgmstream. So these aren't
//! [`sb_io::SoulsFile`]s: none can be written, but [`write_bank`] makes a Wwise bank with other sounds in it.
//! Everything is little-endian, except the header of a big-endian wem.

mod bank;
mod bank_writer;
mod banks_info;
mod data;
mod fev;
mod fsb;
mod hirc;
mod names;
mod wem;

pub use bank::{Media, Sound, WwiseBank};
pub use bank_writer::{write_bank, WwiseBankWriteResult, WwiseMediaReplacement};
pub use banks_info::SoundBanksInfo;
pub use fev::{FevEvent, FevFile, SoundDef, Waveform};
pub use fsb::{FsbFile, Sample};
pub use hirc::{Action, HircEvent, Node, NodeType, WwiseHirc};
pub use names::{
    bank_alias, event_name, file_stem, match_event_names, parse_sound_id, BankAlias, EventNameMatches, SoundId,
};
pub use wem::WemHeader;
