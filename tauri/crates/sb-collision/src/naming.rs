//! How each game names a map collision: the model's ID (the model name without its h), the files and bodies of each
//! layer, and the collision part.
//!
//! | Games | Model | File | Body | Part |
//! |---|---|---|---|---|
//! | DS3 and later, BB | h001234 | h10_00_00_00_001234.hkx.dcx | h001234 | h001234_0000 |
//! | DES | h0000B0 | h0000b0.hkx (loose) | h0000B0 | as its model |
//! | DS1, DS1R | h1000B1 | h1000B1A10.hkx (DS1R .hkx.dcx) | h1000B1 | as its model |
//! | DS2, DS2S | h01_0200 | h01_0200.hkx.dcx | h01_0200 | h01_0200_0000 |

use std::cmp::Reverse;
use std::collections::{BTreeMap, HashSet};

use sb_containers::Game;
use sb_io::{Error, Result};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Style {
    /// Six digits: 001234.
    Digits,
    /// A number and a block: 1234B1.
    Block,
    /// A group and a number: 01_0200.
    Group,
}

/// The names of a game's map collisions.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Naming {
    game: Game,
    style: Style,
}

impl Naming {
    pub fn new(game: Game) -> Self {
        let style = match game {
            Game::Des | Game::Ds1 | Game::Ds1r => Style::Block,
            Game::Ds2 | Game::Ds2s => Style::Group,
            _ => Style::Digits,
        };
        Self { game, style }
    }

    /// The ID's form, for messages.
    pub fn example(self) -> &'static str {
        match self.style {
            Style::Digits => "001234",
            Style::Block => "1234B1",
            Style::Group => "01_0200",
        }
    }

    /// The most characters an ID can be typed with.
    pub fn max_length(self) -> usize {
        match self.style {
            Style::Digits => 6,
            Style::Block | Style::Group => 7,
        }
    }

    /// The ID's form for [`split_match`].
    fn pattern(self) -> &'static str {
        match self.style {
            Style::Digits => "000000",
            Style::Block => "0000B0",
            Style::Group => "00_0000",
        }
    }

    /// Whether a typed ID has the game's form.
    pub fn is_valid(self, id: &str) -> bool {
        // C# checks it with a regular expression, whose $ allows a line break at the end
        matches!(split_match(id, self.pattern()), Some((_, "" | "\n")))
    }

    /// An ID as the game writes it in model names (DES's and DS1's B upper case).
    pub fn normalize(self, id: &str) -> String {
        if self.style == Style::Block {
            id.to_ascii_uppercase()
        } else {
            id.to_owned()
        }
    }

    pub fn model_name(self, id: &str) -> String {
        self.body_name("h", id)
    }

    /// The name of the body in a layer's file: the model's, with the layer's letter (h, l).
    pub fn body_name(self, layer: &str, id: &str) -> String {
        format!("{layer}{}", self.normalize(id))
    }

    /// The file of a layer (h, l) of a model of a map (such as m10_00_00_00).
    pub fn file_name(self, layer: &str, map_id: &str, id: &str) -> Result<String> {
        let part = |part: Option<&str>| {
            part.map(str::to_owned).ok_or_else(|| Error::invalid_operation(format!("\"{map_id}\" isn't a map's ID.")))
        };
        let body = self.body_name(layer, id);
        Ok(match self.game {
            Game::Des => format!("{layer}{}.hkx", id.to_ascii_lowercase()),
            Game::Ds1 => format!("{body}A{}.hkx", part(map_id.get(1..3))?),
            Game::Ds1r => format!("{body}A{}.hkx.dcx", part(map_id.get(1..3))?),
            Game::Ds2 | Game::Ds2s => format!("{body}.hkx.dcx"),
            _ => format!("{layer}{}_{id}.hkx.dcx", part(map_id.get(1..))?),
        })
    }

    /// The model ID of a collision file, or None if it isn't named as the game names them.
    pub fn id_from_file(self, file_name: &str) -> Option<String> {
        let id = match self.style {
            Style::Digits => file_name.match_indices('_').find_map(|(i, separator)| {
                let (id, rest) = split_match(&file_name[i + separator.len()..], self.pattern())?;
                split_match(rest, ".hkx").map(|_| id)
            }),
            Style::Block | Style::Group => {
                let rest = file_name.strip_prefix(['h', 'l', 'f', 'H', 'L', 'F'])?;
                let (id, rest) = split_match(rest, self.pattern())?;
                let area = if self.style == Style::Block { split_match(rest, "A00") } else { None };
                split_match(area.map_or(rest, |(_, rest)| rest), ".hkx").map(|_| id)
            }
        }?;
        Some(self.normalize(id))
    }

    /// The model ID of a model name (h and the ID), or None.
    pub fn id_from_model(self, model_name: &str) -> Option<String> {
        let id = model_name.strip_prefix(['h', 'H'])?;
        self.is_valid(id).then(|| self.normalize(id))
    }

    /// A new ID after the map's used ones: the next free number after the highest (below 900000 for six digits, 9000
    /// for the older games' four, those numbers being kept apart), in the block (DES, DS1) or group (DS2, DS2S) the
    /// map uses most. Empty if none is free.
    ///
    /// An error if a used ID has digits other than 0 to 9, such as full-width ones, which [`is_valid`](Self::is_valid)
    /// allows.
    pub fn suggest<'a>(self, used: impl IntoIterator<Item = &'a str>) -> Result<String> {
        let parse = |number: &str| {
            number.trim_end().parse::<u32>().map_err(|_| Error::invalid_data(format!("\"{number}\" isn't a number.")))
        };
        let taken: HashSet<String> = used.into_iter().map(|id| self.normalize(id)).collect();
        let valid = taken.iter().filter(|id| self.is_valid(id));

        if self.style == Style::Digits {
            let numbers = valid.map(|id| parse(id)).collect::<Result<HashSet<_>>>()?;
            let highest = numbers.iter().copied().filter(|&n| n < 900_000).max().unwrap_or(0);
            let free = (highest + 1..1_000_000).find(|n| !numbers.contains(n));
            return Ok(free.map_or_else(String::new, |n| format!("{n:06}")));
        }

        // The numbers in each block or group
        let mut groups: BTreeMap<String, Vec<String>> = BTreeMap::new();
        for id in valid {
            let characters = |from: usize, count: usize| id.chars().skip(from).take(count).collect();
            let (group, number) = match self.style {
                Style::Block => (characters(5, 1), characters(0, 4)),
                _ => (characters(0, 2), characters(3, 4)),
            };
            groups.entry(group).or_default().push(number);
        }
        let most_used = groups.iter().min_by_key(|(_, numbers)| Reverse(numbers.len()));
        let (group, first) = match most_used {
            Some((group, numbers)) => {
                let numbers = numbers.iter().map(|number| parse(number)).collect::<Result<Vec<_>>>()?;
                // Below 9000, as the maps keep their 9xxx models apart (DES m01_00_00_00 has h9999B0)
                (group.as_str(), numbers.into_iter().filter(|&n| n < 9000).max().map_or(0, |highest| highest + 1))
            }
            None => (if self.style == Style::Block { "0" } else { "00" }, 0),
        };
        let make = |n: u32| match self.style {
            Style::Block => format!("{n:04}B{group}"),
            _ => format!("{group}_{n:04}"),
        };
        // If nothing is free past the highest, the lowest free number
        let free = (first..9000).chain(0..10000).map(make).find(|id| !taken.contains(id));
        Ok(free.unwrap_or_default())
    }

    /// The name of a new collision part and its instance number: DES and DS1 name a part as its model (a second one
    /// with an instance number); the others its model and the first free instance number. `is_taken` should ignore
    /// case, as C# does.
    pub fn part_name(self, model_name: &str, is_taken: impl Fn(&str) -> bool) -> (String, i32) {
        if self.style == Style::Block && !is_taken(model_name) {
            return (model_name.to_owned(), 0);
        }
        let mut instance = 0;
        loop {
            let name = format!("{model_name}_{instance:04}");
            if !is_taken(&name) {
                return (name, instance);
            }
            instance += 1;
        }
    }

    /// The entity ID of a part with no entity.
    pub fn no_entity_id(self) -> i32 {
        if self.style == Style::Block {
            -1
        } else {
            0
        }
    }
}

/// Splits off the start of a text if it has the form of a pattern, in which 0 is any digit. Case doesn't matter.
fn split_match<'a>(text: &'a str, pattern: &str) -> Option<(&'a str, &'a str)> {
    let mut characters = text.chars();
    for expected in pattern.chars() {
        let c = characters.next()?;
        let is_match = match expected {
            '0' => is_digit(c),
            // .NET's regular expressions take the Kelvin sign for a K
            'k' => matches!(c, 'k' | 'K' | '\u{212A}'),
            _ => c.eq_ignore_ascii_case(&expected),
        };
        if !is_match {
            return None;
        }
    }
    let rest = characters.as_str();
    Some((&text[..text.len() - rest.len()], rest))
}

/// Whether a character is a digit to .NET's `\d`, which those of every script are.
fn is_digit(c: char) -> bool {
    /// Where ten digits start, outside ASCII.
    const ZEROS: [u16; 36] = [
        0x0660, 0x06F0, 0x07C0, 0x0966, 0x09E6, 0x0A66, 0x0AE6, 0x0B66, 0x0BE6, 0x0C66, 0x0CE6, 0x0D66, 0x0DE6, 0x0E50,
        0x0ED0, 0x0F20, 0x1040, 0x1090, 0x17E0, 0x1810, 0x1946, 0x19D0, 0x1A80, 0x1A90, 0x1B50, 0x1BB0, 0x1C40, 0x1C50,
        0xA620, 0xA8D0, 0xA900, 0xA9D0, 0xA9F0, 0xAA50, 0xABF0, 0xFF10,
    ];
    c.is_ascii_digit() || ZEROS.iter().any(|&zero| (u32::from(zero)..u32::from(zero) + 10).contains(&u32::from(c)))
}
