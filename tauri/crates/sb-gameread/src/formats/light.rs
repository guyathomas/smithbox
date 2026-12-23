use crate::checker::without_end;
use crate::reader::GameFileReader;
use crate::{GameFile, GameReadReport, ReadError};

/// How a game reads the light files of maps.
#[derive(Debug, Clone, Copy)]
pub struct LightRules {
    /// The newest version of lights the game tells apart
    pub newest: u32,
    /// Whether offsets take 8 bytes
    pub wide: bool,
    /// Whether the game's maps have atlases and probes
    pub atlases: bool,
    /// Whether the game's own files hold directional lights, which it skips
    pub has_directional: bool,
}

impl LightRules {
    pub const fn new(newest: u32) -> Self {
        Self { newest, wide: true, atlases: false, has_directional: false }
    }
}

const HEADER: i64 = 0x3C;

/// The light files of maps as the games read them: lights (BTL), light atlases (BTAB) and light probes (BTPB). The games turn
/// the offsets into pointers without a check, then go through the records.
/// - Lights: ER 1419F8E20 (the version decides the size of a record), 141A29690 (makes the lights); DS3 140003EE0, 140018490;
///   DS2 140403680, 1403C5390
/// - Atlases: DS3 140001000, DS2 140402F40
/// - Probes: DS3 140003FB0, DS2 140404500
pub(crate) struct LightGameReader;

impl GameFileReader for LightGameReader {
    fn name(&self) -> &'static str {
        "LightGameReader"
    }

    fn handles(&self, name: &str, _: GameFile) -> Result<bool, ReadError> {
        Ok([".btl", ".btab", ".btpb"].iter().any(|end| without_end(name, end).is_some()))
    }

    fn check(&self, name: &str, file: GameFile, report: &mut GameReadReport) -> Result<(), ReadError> {
        let Some(rules) = report.game.lights else { return Ok(()) };
        if !file.has(0, HEADER) {
            report.fatal(
                "BTL-Format",
                0,
                "The file is too short to be a light file of this game. The game doesn't check this and will likely crash.",
            );
            return Ok(());
        }
        let mut lights = LightFile { file, rules, version: (file.u32(0)?, file.u32(4)?), report };
        if without_end(name, ".btl").is_some() {
            lights.check_lights()
        } else if !rules.atlases {
            Ok(())
        } else if without_end(name, ".btab").is_some() {
            lights.check_atlas()
        } else {
            lights.check_probes()
        }
    }
}

struct LightFile<'a, 'r> {
    file: GameFile<'a>,
    rules: LightRules,
    version: (u32, u32),
    report: &'r mut GameReadReport,
}

impl LightFile<'_, '_> {
    fn offset(&self, at: i64) -> Result<i64, ReadError> {
        if self.rules.wide {
            self.file.i64(at)
        } else {
            Ok(self.file.u32(at)?.into())
        }
    }

    /// Whether there is a name with an end. `offset` counts from the end of the header.
    fn has_name(&self, offset: i64) -> Result<bool, ReadError> {
        Ok(offset >= 0 && self.file.text(offset.wrapping_add(HEADER), 2)?.is_some())
    }

    /// Where each record starts. They follow the names, whose length is in the header. `None` when the game would read
    /// something else.
    fn records(
        &mut self,
        rule: &'static str,
        what: &str,
        size: u32,
    ) -> Result<Option<impl Iterator<Item = i64>>, ReadError> {
        let start = HEADER + i64::from(self.file.u32(0xC)?);
        let count = self.file.u32(8)?;
        if !self.file.has(start, i64::from(count) * i64::from(size)) {
            let message = format!(
                "The file should hold {count} {what} of {size} bytes each, but it is shorter. The game doesn't check this \
                 and will likely crash."
            );
            self.report.fatal(rule, 8, message);
            return Ok(None);
        }
        // The game ignores it, and goes by the version
        let own = self.file.u32(0x14)?;
        if own != size {
            let message = format!(
                "The {what} take {own} bytes each, but the game reads them as {size} bytes because of the file's version. \
                 It would read nonsense, and likely crash."
            );
            self.report.fatal(rule, 0x14, message);
            return Ok(None);
        }
        Ok(Some((0..i64::from(count)).map(move |index| start + index * i64::from(size))))
    }

    fn check_lights(&mut self) -> Result<(), ReadError> {
        let LightRules { newest, wide, has_directional, .. } = self.rules;
        let (kind, version) = self.version;
        if kind > 2 || !wide && self.version < (1, 2) {
            let message = format!(
                "The file has version {kind}.{version}, which the game doesn't take. It would refuse the file or read \
                 nonsense, and no light of it would show."
            );
            self.report.fatal("BTL-Version", 0, message);
            return Ok(());
        }
        if wide && self.file.u8(0x18)? != 0 {
            self.report.fatal(
                "BTL-Format",
                0x18,
                "The file is marked as already loaded, so the game would take its offsets for pointers and crash.",
            );
            return Ok(());
        }

        let size = match self.version {
            _ if !wide => 0xC0,
            version if version < (2, 1) => 0x88,
            version if version < (2, 8) || newest < 8 => 0xC8,
            version if version < (2, 0xD) => 0xD8,
            (2, 0xF) => 0xF0,
            _ => 0xE8,
        };
        let Some(records) = self.records("BTL-Data", "lights", size)? else { return Ok(()) };
        if self.version > (2, newest) {
            let message = format!(
                "The file has version {version}, from a newer game. The newest this game knows is {newest}, and it reads \
                 the lights as if they had that one."
            );
            self.report.notice("BTL-Version", 4, message);
        }

        for (index, at) in records.enumerate() {
            if !self.has_name(self.offset(at + 0x10)?)? {
                let message = format!(
                    "The name of light {index} is not in the file. The game doesn't check this and will likely crash."
                );
                self.report.fatal("BTL-Data", at + 0x10, message);
                continue;
            }

            let kind = self.file.u32(at + if wide { 0x18 } else { 0x14 })?;
            if kind > 1 {
                let directional = if kind == 2 { " (directional)" } else { "" };
                let message = format!(
                    "Light {index} has type {kind}{directional}, and the game only makes point and spot lights from this \
                     file. It won't show."
                );
                if kind == 2 && has_directional {
                    self.report.notice("BTL-Type", at, message);
                } else {
                    self.report.wrong("BTL-Type", at, message);
                }
            }

            if size <= 0x88 || !wide || self.file.u8(at + 0xA8)? == 0 {
                continue;
            }
            let texture = self.file.i64(at + 0xB0)?;
            // ER 141A47740 reads the name without a look at whether there is one
            if texture == 0 && kind == 1 {
                let message = format!(
                    "Light {index} is set to project a texture, but has no texture name. The game will crash. Set a name, \
                     or turn the projection off."
                );
                self.report.fatal("BTL-Texture", at + 0xA8, message);
            } else if texture != 0 && !self.has_name(texture)? {
                let message = format!(
                    "The texture name of light {index} is not in the file. The game doesn't check this and will likely \
                     crash."
                );
                self.report.fatal("BTL-Data", at + 0xB0, message);
            }
        }
        Ok(())
    }

    fn check_atlas(&mut self) -> Result<(), ReadError> {
        let (kind, version) = self.version;
        if self.version != (1, 0) {
            let message = format!(
                "The file has version {kind}.{version}, but the game only takes 1.0. It would refuse the file, and the map \
                 would be lit wrong."
            );
            self.report.fatal("BTAB-Version", 0, message);
            return Ok(());
        }
        let (size, width) = if self.rules.wide { (0x28, 8) } else { (0x1C, 4) };
        let Some(records) = self.records("BTAB-Data", "entries", size)? else { return Ok(()) };
        for (index, at) in records.enumerate() {
            let (part, material) = (self.offset(at)?, self.offset(at + width)?);
            if !self.has_name(part)? || !self.has_name(material)? {
                let message = format!(
                    "The part or material name of entry {index} is not in the file. The game doesn't check this and will \
                     likely crash."
                );
                self.report.fatal("BTAB-Data", at, message);
            }
        }
        Ok(())
    }

    fn check_probes(&mut self) -> Result<(), ReadError> {
        let wide = self.rules.wide;
        let (kind, version) = self.version;
        if !wide && self.version < (1, 2) {
            let message = format!(
                "The file has version {kind}.{version}, which the game refuses. The light probes of the map would be \
                 missing."
            );
            self.report.fatal("BTPB-Version", 0, message);
            return Ok(());
        }
        let size = match self.version {
            _ if !wide => 0x40,
            version if version < (3, 0) => 0x48,
            _ => 0x98,
        };
        let probe_size: u32 = if wide { 0x48 } else { 0x1C };
        let Some(records) = self.records("BTPB-Data", "probe groups", size)? else { return Ok(()) };
        let own = self.file.u32(0x18)?;
        if own != probe_size {
            let message = format!(
                "The light probes take {own} bytes each, but the game reads them as {probe_size} bytes. It would read \
                 nonsense, and likely crash."
            );
            self.report.fatal("BTPB-Data", 0x18, message);
            return Ok(());
        }

        let (kind_at, count_at, probes_at) = if wide { (8, 0xC, 0x40) } else { (4, 8, 0x3C) };
        for (index, at) in records.enumerate() {
            if self.file.i32(at + kind_at)? == 1 && !self.has_name(self.offset(at)?)? {
                let message = format!(
                    "The name of probe group {index} is not in the file. The game doesn't check this and will likely crash."
                );
                self.report.fatal("BTPB-Data", at, message);
            }
            let count = self.file.i32(at + count_at)?;
            let probes = self.offset(at + probes_at)?;
            let is_inside =
                probes >= 0 && self.file.has(HEADER.wrapping_add(probes), i64::from(count) * i64::from(probe_size));
            if count > 0 && !is_inside {
                let message = format!(
                    "The {count} probes of group {index} don't fit in the file. The game doesn't check this and will likely \
                     crash."
                );
                self.report.fatal("BTPB-Data", at + count_at, message);
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use sb_containers::Game;

    use crate::{testing, ReadError};

    #[test]
    fn a_long_name_does_not_take_minutes() {
        const LIGHTS: u32 = 1000;
        const SIZE: u32 = 0x88;
        let mut data = vec![0; 300_000];
        // The first text, which is where the offsets of all lights lead
        let length = (data.len() - 0x3C) as u32 - LIGHTS * SIZE;
        data[0x3C..][..length as usize - 2].fill(1);
        for (at, number) in [(8, LIGHTS), (0xC, length), (0x14, SIZE)] {
            data[at..][..4].copy_from_slice(&number.to_le_bytes());
        }
        let report = testing::read("LightGameReader", Game::Er, "a.btl", &data);
        assert!(matches!(report, Err(ReadError::Failed(_))), "{report:?}");
    }
}
