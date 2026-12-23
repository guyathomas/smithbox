use std::collections::HashSet;

use super::hkx::{Effort, PACKFILE_MAGIC};
use crate::formats::binder3::AnibndFile;
use crate::reader::GameFileReader;
use crate::{GameFile, GameReadReport, ReadError};

const COMPENDIUM_FILE_ID: i32 = 7_000_000;

/// What only shows with the whole ANIBND: whether the compendium the game loads (binder ID 7000000, 140CCF640) has the types
/// each Havok file asks for by ID (1416B09B0). The files themselves are left to `HkxGameReader`.
pub(crate) struct AnibndHkxReader;

impl GameFileReader for AnibndHkxReader {
    fn name(&self) -> &'static str {
        "AnibndHkxReader"
    }

    fn handles(&self, name: &str, file: GameFile) -> Result<bool, ReadError> {
        AnibndFile::handles(name, file)
    }

    fn check(&self, _: &str, file: GameFile, report: &mut GameReadReport) -> Result<(), ReadError> {
        if !report.game.havok_animations {
            return Ok(());
        }
        let mut effort = Effort::default();
        let mut known: Option<HashSet<u64>> = None;
        let mut needs = Vec::new();

        let files = AnibndFile::read(file)?;
        for inner in &files {
            let (at, size) = (inner.data, inner.size);
            if !file.has(at, size) || size < 8 {
                continue;
            }

            // The IDs of animations start at 1,000,000,000 (1401B5BB0), in DSR they end at 999,999 (1405217C0)
            let is_animation = if report.game.first_generation {
                (0..1_000_000).contains(&inner.id)
            } else {
                inner.id as u32 >= 1_000_000_000
            };
            if report.game.havok.build().packfile {
                // DS3 140827500 ignores the check for it (141571720)
                if is_animation && file.u32(at)? != PACKFILE_MAGIC {
                    report.fatal(
                        "HKX-Magic",
                        at,
                        format!(
                            "{} is not a Havok packfile, the only kind of animation the game reads. It will likely crash.",
                            inner.name()
                        ),
                    );
                }
                continue; // there are no compendiums
            }

            // 14170C820, 1416B3070
            if is_animation && file.span(at + 4, 4)? != b"TAG0" {
                report.fatal(
                    "HKX-Magic",
                    at,
                    format!(
                        "{} is not a Havok tagfile, the only kind of animation the game reads. It can't load it and will \
                         likely crash.",
                        inner.name()
                    ),
                );
            } else if inner.id == COMPENDIUM_FILE_ID {
                if known.is_none() {
                    known = section(file.span(at, size)?, b"TCM0", b"TCID", &mut effort)?
                        .map(|ids| compendium_ids(&ids).collect());
                }
            } else if let Some(reference) = section(file.span(at, size)?, b"TAG0", b"TCRF", &mut effort)? {
                if let Some(id) = compendium_ids(&reference).next() {
                    needs.push((id, inner.name(), at + reference.at as i64));
                }
            }
        }

        for (id, name, offset) in needs {
            // "Compendium with signature {} needed to load". Every load that is tried fails, and the game uses the result anyway.
            let message = match &known {
                None => format!(
                    "{name} takes its data types from a compendium, and this archive has none with the file ID \
                     {COMPENDIUM_FILE_ID}. The game can't load it and will likely crash."
                ),
                Some(known) if !known.contains(&id) => format!(
                    "{name} was made for another character's compendium (ID {id:016X}), which this archive's compendium doesn't \
                     include. The game can't load it and will likely crash."
                ),
                Some(_) => continue,
            };
            report.fatal("HKX-CompendiumMissing", offset, message);
        }
        Ok(())
    }
}

/// The ID of the compendium a Havok file takes its types from, or `None` if it has its own.
pub fn compendium_needed(hkx: &[u8]) -> Option<u64> {
    let reference = section(hkx, b"TAG0", b"TCRF", &mut Effort::default()).ok()??;
    let id = compendium_ids(&reference).next();
    id
}

/// Whether the compendium has the types that go by the ID.
pub fn compendium_has(compendium: &[u8], id: u64) -> bool {
    match section(compendium, b"TCM0", b"TCID", &mut Effort::default()) {
        Ok(Some(ids)) => compendium_ids(&ids).any(|known| known == id),
        _ => false,
    }
}

/// The content of a section directly inside the root section.
struct Section<'a> {
    at: usize,
    data: &'a [u8],
}

fn compendium_ids<'a>(section: &Section<'a>) -> impl Iterator<Item = u64> + 'a {
    section.data.as_chunks::<8>().0.iter().map(|id| u64::from_le_bytes(*id))
}

/// Sizes are big endian, with two flag bits.
fn section<'a>(
    hkx: &'a [u8],
    root: &[u8; 4],
    id: &[u8; 4],
    effort: &mut Effort,
) -> Result<Option<Section<'a>>, ReadError> {
    if hkx.get(4..8) != Some(root) {
        return Ok(None);
    }
    let mut at = 8;
    while let Some((size, rest)) = hkx.get(at..).and_then(|rest| rest.split_first_chunk::<4>()) {
        effort.spend(8)?;
        let size = (u32::from_be_bytes(*size) & 0x3FFF_FFFF) as usize;
        // HkxGameReader reports it
        let Some(content) = size.checked_sub(8).and_then(|size| rest.get(4..)?.get(..size)) else { return Ok(None) };
        if rest.starts_with(id) {
            return Ok(Some(Section { at: at + 8, data: content }));
        }
        at += size;
    }
    Ok(None)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fixture(path: &str) -> Vec<u8> {
        std::fs::read(format!("{}/../{path}", env!("CARGO_MANIFEST_DIR"))).unwrap()
    }

    #[test]
    fn a_file_is_matched_with_its_compendium() {
        let compendium = fixture("sb-havok/tests/fixtures/tagfile/er_compendium.hkx");
        let animation = fixture("sb-havok/tests/fixtures/tagfile/er_uses_compendium.hkx");
        let id = compendium_needed(&animation).unwrap();
        assert_eq!(id, 0x1122_3344_5566_7788);
        assert!(compendium_has(&compendium, id) && compendium_has(&compendium, 5));
        assert!(!compendium_has(&compendium, 6));
        // Neither is taken for the other, and a file with its own types needs none
        assert!(!compendium_has(&animation, id));
        assert_eq!(compendium_needed(&compendium), None);
        assert_eq!(compendium_needed(&fixture("sb-havok/tests/fixtures/tagfile/er.hkx")), None);
    }

    #[test]
    fn a_cut_file_needs_no_compendium() {
        let animation = fixture("sb-havok/tests/fixtures/tagfile/er_uses_compendium.hkx");
        let needed = (0..animation.len()).filter(|length| compendium_needed(&animation[..*length]).is_some()).min();
        assert!(needed.is_some_and(|length| length > 16));
        assert_eq!(compendium_needed(&[]), None);
        assert!(!compendium_has(&[], 0));
    }
}
