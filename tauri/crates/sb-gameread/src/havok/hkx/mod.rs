mod builds;
mod classes_2014;
mod curves;
mod packfile;
mod tagfile;
mod types_2015;
mod types_2016;
mod types_2018;
mod types_2019;
mod walk;

use std::sync::LazyLock;

use fancy_regex::Regex;

pub use builds::HkxHavok;
use packfile::Packfile;
pub(super) use packfile::MAGIC as PACKFILE_MAGIC;
use tagfile::Tagfile;
use walk::Walk;

use crate::reader::GameFileReader;
use crate::{GameFile, GameReadReport, ReadError};

/// Havok files as the games read them. Every tagfile gets its sections, types, items and pointers checked
/// ([`Tagfile`]). Skeletons and animations are then followed the way the game does: root, animation container, first
/// skeleton or first binding, its animation, and every block of the compressed curves.
pub(crate) struct HkxGameReader;

static ANIMATION_NAME: LazyLock<Regex> = LazyLock::new(|| name_pattern(r"a\d+_\d+"));
static SKELETON_NAME: LazyLock<Regex> = LazyLock::new(|| name_pattern("skeleton"));

fn name_pattern(name: &str) -> Regex {
    Regex::new(&format!(r"(?i)(^|[\\/]){name}\.hkx$")).expect("the patterns are in this file")
}

/// An object of a file, or a list of values.
#[derive(Debug, Clone, Copy, Default)]
struct Item<'a> {
    /// Its class, or that of one value. Empty when it isn't known
    pub class: &'a [u8],
    /// From where the objects start
    pub offset: i32,
    pub count: i32,
}

/// The objects of a Havok file, whichever way the file stores them.
trait HkxObjects<'a> {
    /// Where the objects start in the file. Every other position is counted from here.
    fn start(&self) -> i64;

    fn root(&self) -> Item<'a>;

    /// Where the file says what its first object is, for messages.
    fn root_at(&self) -> i64;

    /// What the pointer at a position leads to. A pointer the game wouldn't convert is reported.
    fn follow(&self, at: i32, report: &mut GameReadReport) -> Result<Option<Item<'a>>, ReadError>;

    /// The content of the hkArray at a position, empty when it has none. `size` is the bytes in one element.
    fn array(&self, at: i32, size: i32, report: &mut GameReadReport) -> Result<Item<'a>, ReadError>;
}

/// A zero-terminated string. The game reads until the terminator, so one must be in the file.
fn text<'a>(file: GameFile<'a>, at: i64) -> Result<&'a [u8], ReadError> {
    file.u8(at)?;
    file.text(at, 1)?.ok_or(ReadError::OutOfBounds { offset: file.len(), size: 1, length: file.len() })
}

impl GameFileReader for HkxGameReader {
    fn name(&self) -> &'static str {
        "HkxGameReader"
    }

    fn handles(&self, _: &str, file: GameFile) -> Result<bool, ReadError> {
        // 14170C820 looks at the four letters at 4 only
        Ok(is_packfile(file) || file.len() >= 8 && matches!(file.span(4, 4)?, b"TAG0" | b"TCM0"))
    }

    fn check(&self, name: &str, file: GameFile, report: &mut GameReadReport) -> Result<(), ReadError> {
        let build = report.game.havok.build();
        if build.unread {
            return Ok(());
        }
        let is_animation = ANIMATION_NAME.is_match(name).unwrap_or(false);
        let is_skeleton = SKELETON_NAME.is_match(name).unwrap_or(false);
        if build.packfile {
            if let Some(pack) = Packfile::read(file, report)? {
                Walk::new(file, report, &pack, is_animation, is_skeleton).run()?;
            }
            return Ok(());
        }
        // Old files the game never opens (the a00_0000.hkx of three face partsbnds). As animations, AnibndHkxReader reports
        // them.
        if is_packfile(file) {
            return Ok(());
        }
        let Some(tag) = Tagfile::read(file, report)? else { return Ok(()) };
        if tag.has_types {
            return Walk::new(file, report, &tag, is_animation, is_skeleton).run();
        }
        // 1416B09B0: "Compendium with signature {} needed to load". The IDs known here are those of animations: collision has
        // many more.
        if is_animation || is_skeleton {
            report.notice(
                "HKX-CompendiumId",
                0,
                format!(
                    "The file needs a compendium with the ID {:016X}, which none of the game's own binders has. Without one in \
                     the same binder the game can't load it.",
                    tag.compendium_id
                ),
            );
        }
        Ok(())
    }
}

fn is_packfile(file: GameFile) -> bool {
    file.len() >= 8 && file.u32(0) == Ok(PACKFILE_MAGIC)
}

#[cfg(test)]
mod tests {
    use sb_containers::Game;

    use super::*;
    use crate::work::Work;
    use crate::{testing, GameReadProfile};

    /// Every binding leads to one animation, with blocks that start at these places in its curves.
    fn animation(bindings: u32, blocks: &[u32], tracks: u32, curves: &[u8]) -> Vec<u8> {
        const COMPENDIUM: u64 = 0x45DC_5F39_AF7E_F4FB;
        const VARIANT: u32 = 0x10;
        const CONTAINER: u32 = 0x28;
        const BINDING: u32 = 0x80;
        const ANIMATION: u32 = 0xE0;
        const LISTS: u32 = 0x190;
        const ONE: u32 = 1_f32.to_bits();
        let count = blocks.len() as u32;
        let offsets = LISTS + bindings * 8;
        let start = (offsets + count * 4).next_multiple_of(16);

        let mut data = vec![0; start as usize];
        data.extend(curves);
        let mut put = |at: u32, value: u32| data[at as usize..][..4].copy_from_slice(&value.to_le_bytes());
        let fields = ANIMATION + 0x18;
        let numbers =
            [(0x08, tracks), (0x28, 1), (0x2C, count), (0x30, 2), (0x34, tracks * 4), (0x3C, ONE), (0x40, ONE)];
        numbers.iter().for_each(|(field, value)| put(fields + field, *value));
        blocks.iter().zip(0..).for_each(|(block, index)| put(offsets + index * 4, *block));
        // Where the pointers are, with the number of the item they lead to
        let mut pointers = vec![(0, 2), (VARIANT + 0x10, 3), (CONTAINER + 0x38, 4), (BINDING + 0x20, 6)];
        pointers.extend([(fields + 0x48, 7), (fields + 0x58, 7), (fields + 0x88, 8)]);
        pointers.extend((0..bindings).map(|index| (LISTS + index * 8, 5)));
        pointers.iter().for_each(|(at, item)| put(*at, *item));

        let names = HkxHavok::V2018.build().compendium(COMPENDIUM).unwrap().names;
        let items = [
            ("-1", 0, 0),
            ("hkRootLevelContainer", 0, 1),
            ("hkRootLevelContainer::NamedVariant", VARIANT, 1),
            ("hkaAnimationContainer", CONTAINER, 1),
            ("T*", LISTS, bindings),
            ("hkaAnimationBinding", BINDING, 1),
            ("hkaSplineCompressedAnimation", ANIMATION, 1),
            ("int", offsets, count),
            ("char", start, curves.len() as u32),
        ];
        let items = items.map(|(name, at, count)| {
            let number = names.iter().position(|known| *known == name).unwrap() as u32;
            [number | 0x1000_0000, at, count]
        });
        let patches: Vec<u32> =
            [1, pointers.len() as u32].into_iter().chain(pointers.iter().map(|(at, _)| *at)).collect();

        let section = |id: &[u8], content: &[u8]| [&(content.len() as u32 + 8).to_be_bytes(), id, content].concat();
        let words = |words: &[u32]| words.iter().flat_map(|word| word.to_le_bytes()).collect::<Vec<_>>();
        let index = [section(b"ITEM", &words(items.as_flattened())), section(b"PTCH", &words(&patches))].concat();
        let reference = [&COMPENDIUM.to_le_bytes()[..], &[0; 16]].concat();
        let parts = [section(b"DATA", &data), section(b"TCRF", &reference), section(b"INDX", &index)];
        section(b"TAG0", &parts.concat())
    }

    #[test]
    fn a_file_that_leads_to_the_same_data_again_and_again_is_given_up() {
        let file = |bindings, tracks| animation(bindings, &[0], tracks, &vec![0; tracks as usize * 4]);
        let small = testing::read("HkxGameReader", Game::Er, "h000000.hkx", &file(2, 4)).unwrap().unwrap();
        assert_eq!(small.issues, []);
        assert!(testing::gives_up("HkxGameReader", Game::Er, "h000000.hkx", &file(10_000, 10_000)));
    }

    #[test]
    fn a_usual_animation_needs_little_of_the_work_that_a_file_may_take() {
        // Every bone turns, and every fourth one moves too
        const TRACKS: usize = 80;
        let (mut blocks, mut curves) = (Vec::new(), Vec::new());
        let curve = |curves: &mut Vec<u8>, points: u8, values: usize, point_size: usize| {
            curves.extend([points - 1, 0, 3, 0, 0, 0]);
            curves.extend(0..=points - 3);
            curves.extend([points - 3; 3]);
            let values = if values > 0 { curves.len().next_multiple_of(4) + values * 4 } else { curves.len() };
            curves.resize((values + usize::from(points) * point_size).next_multiple_of(4), 0);
        };
        for _ in 0..8 {
            let start = curves.len();
            blocks.push(start as u32);
            for track in 0..TRACKS {
                curves.extend([1 << 2, if track % 4 == 0 { 0x70 } else { 0 }, 0xF0, 0]);
            }
            for track in 0..TRACKS {
                let points = 4 + (track % 7) as u8;
                if track % 4 == 0 {
                    curve(&mut curves, points, 6, 3);
                }
                curve(&mut curves, points, 0, 5);
            }
        }
        let file = animation(1, &blocks, TRACKS as u32, &curves);

        let work = Work::new(file.len());
        let mut report = GameReadReport::new("", GameReadProfile::of(Game::Er).unwrap(), "");
        assert_eq!(HkxGameReader.check("h000000.hkx", GameFile::new(&file, &work), &mut report), Ok(()));
        assert_eq!(report.issues, []);
        assert_eq!(work.take(Work::LEAST + 4 * file.len() as i64), Ok(()));
    }
}
