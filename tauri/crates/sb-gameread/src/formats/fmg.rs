use crate::checker::without_end;
use crate::reader::GameFileReader;
use crate::{GameFile, GameReadReport, ReadError};

/// A text file. 1426716F0 copies it and turns the offset at 0x18 into a pointer. Nothing is checked, not even the version. A
/// text is looked up by its ID in the groups by halving the list (142671370), then by its place in the list of offsets.
/// Dark Souls II (140503F70) and Remastered (14053DF10) do the same with 32-bit offsets.
pub(crate) struct FmgGameReader;

/// Where the parts of the file are, and how large.
struct Layout {
    /// The offset of the list of texts
    texts: i64,
    groups: i64,
    group_size: i64,
    offset_size: i64,
}

const WIDE: Layout = Layout { texts: 0x18, groups: 0x28, group_size: 0x10, offset_size: 8 };
const NARROW: Layout = Layout { texts: 0x14, groups: 0x1C, group_size: 0xC, offset_size: 4 };

impl Layout {
    fn offset(&self, file: GameFile, at: i64) -> Result<i64, ReadError> {
        if self.offset_size == 8 {
            file.i64(at)
        } else {
            Ok(file.u32(at)?.into())
        }
    }
}

impl GameFileReader for FmgGameReader {
    fn name(&self) -> &'static str {
        "FmgGameReader"
    }

    fn handles(&self, name: &str, _: GameFile) -> Result<bool, ReadError> {
        Ok(without_end(name, ".fmg").is_some())
    }

    fn check(&self, _: &str, file: GameFile, report: &mut GameReadReport) -> Result<(), ReadError> {
        let (layout, own_version) = if report.game.wide_files { (WIDE, 2) } else { (NARROW, 1) };
        if !file.has(0, layout.groups) {
            report.fatal("FMG-Format", 0, "The text file is too short to have a header. The game reads past its end.");
            return Ok(());
        }
        let (is_console, version) = (file.u8(1)? != 0, file.u8(2)?);
        if is_console || version != own_version {
            report.fatal(
                "FMG-Format",
                1,
                format!(
                    "The text file is in the format of another game (version {version}{}). {} doesn't check this and will \
                     likely crash.",
                    if is_console { ", console byte order" } else { "" },
                    report.game.name
                ),
            );
            return Ok(());
        }
        if file.u8(8)? == 0 {
            report.wrong(
                "FMG-Encoding",
                8,
                "The text is stored with one or two bytes per letter. The game always reads it as UTF-16, so it shows the \
                 wrong letters.",
            );
        }

        let (count, texts) = (i64::from(file.u32(0xC)?), layout.offset(file, layout.texts)?);
        if count == 0 {
            return Ok(());
        }
        if !file.has(layout.groups, count * layout.group_size) {
            report.fatal(
                "FMG-Groups",
                0xC,
                format!("The file says it has {count} groups of texts, but they do not fit in it."),
            );
            return Ok(());
        }
        if texts == 0 {
            report.fatal(
                "FMG-Texts",
                layout.texts,
                "The file has no list of texts. The game crashes when it looks one up.",
            );
            return Ok(());
        }
        check_groups(file, &layout, count, texts, report)
    }
}

fn check_groups(
    file: GameFile,
    layout: &Layout,
    count: i64,
    texts: i64,
    report: &mut GameReadReport,
) -> Result<(), ReadError> {
    let mut before = -1;
    for i in 0..count {
        let group = layout.groups + i * layout.group_size;
        let index = i64::from(file.i32(group)?);
        let (first_id, last_id) = (file.u32(group + 4)?, file.u32(group + 8)?);
        let (first, last) = (i64::from(first_id), i64::from(last_id));
        let range = format_args!("{} to {}", first_id as i32, last_id as i32);
        if first > last || first <= before {
            report.wrong(
                "FMG-Order",
                group,
                format!(
                    "The texts {range} are out of order. The game expects rising IDs without repeats, so some texts will be \
                     missing."
                ),
            );
        }
        before = before.max(last);
        if first > last {
            continue;
        }

        let start = texts.wrapping_add(index * layout.offset_size);
        if index < 0 || !file.has(start, (last - first + 1) * layout.offset_size) {
            report.fatal(
                "FMG-Texts",
                group,
                format!(
                    "The offsets of the texts {range} are outside the file. The game crashes when it looks one up."
                ),
            );
            continue;
        }
        for id in first..=last {
            let at = start + (id - first) * layout.offset_size;
            let text = layout.offset(file, at)?;
            if text != 0 && !has_terminator(file, text) {
                report.fatal(
                    "FMG-Text",
                    at,
                    format!(
                        "The text {} is outside the file, or has no end. The game reads on until it finds one.",
                        id as i32
                    ),
                );
            }
        }
    }
    Ok(())
}

fn has_terminator(file: GameFile, text: i64) -> bool {
    let rest = usize::try_from(text).ok().and_then(|text| file.data.get(text..));
    rest.is_some_and(|rest| rest.as_chunks::<2>().0.contains(&[0, 0]))
}
