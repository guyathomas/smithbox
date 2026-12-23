//! Archives, texts and effects whose lists lie over each other, so that looking at everything they lead to would take too long.

use sb_containers::{BinderFile, Bnd4, Game};
use sb_gameread::{testing, GameReadReport, ReadError};
use sb_io::SoulsFile;

type Read = Result<Option<GameReadReport>, ReadError>;

fn set(data: &mut [u8], at: usize, number: usize) {
    data[at..at + 4].copy_from_slice(&(number as u32).to_le_bytes());
}

fn assert_too_much(read: Read) {
    let message = "the file leads to the same data too often to follow it all";
    assert_eq!(read.unwrap_err(), ReadError::Failed(message.to_owned()));
}

/// Not all of the mistakes were looked at, but one is enough to know that the game can't load the file.
fn assert_fatal(read: Read, rule: &str, all: usize) {
    let report = read.unwrap().unwrap();
    assert!(report.broken);
    assert!(report.counts[rule] < all, "{} of {all}", report.counts[rule]);
}

/// Groups that all have the same texts, each of them the same long one.
fn texts(groups: usize, texts: usize, text: &[u8]) -> Vec<u8> {
    let list = 0x28 + groups * 0x10;
    let start = list + texts * 8;
    let mut data = vec![0; start];
    data.extend(text);
    (data[2], data[8]) = (2, 1);
    set(&mut data, 0xC, groups);
    set(&mut data, 0x18, list);
    for group in 0..groups {
        set(&mut data, 0x28 + group * 0x10 + 8, texts - 1);
    }
    for i in 0..texts {
        set(&mut data, list + i * 8, start);
    }
    data
}

#[test]
fn texts_can_share_a_long_one() {
    let read = |data: &[u8]| testing::read("FmgGameReader", Game::Er, "a.fmg", data);
    let mut text = vec![b'a'; 1 << 20];
    assert_fatal(read(&texts(2_000, 2_000, &text)), "FMG-Text", 2_000 * 2_000);
    text.extend([0; 2]);
    assert!(read(&texts(1, 2_000, &text)).unwrap().unwrap().issues.is_empty());
}

// The lists of an effect
const STATE_LISTS: usize = 0;
const STATES: usize = 1;
const CONDITIONS: usize = 2;
const NODES: usize = 3;
const ACTIONS: usize = 5;
const BLOCKS: usize = 9;
const VALUES: usize = 10;

struct Effect {
    data: Vec<u8>,
    lists: [usize; 11],
}

impl Effect {
    const SIZES: [usize; 11] = [0x10, 0x10, 0x60, 0x30, 0x20, 0x40, 0x28, 0x20, 0x18, 0x10, 4];

    /// Lists of this many records that are all zeros, and a first node with others below it.
    fn new(counts: &[(usize, usize)], children: usize) -> Self {
        let mut effect = Self { data: vec![0; 0x88], lists: [0; 11] };
        effect.data[..9].copy_from_slice(b"FXR\0\0\0\x05\0\x01");
        effect.set(0xC, 1);
        for list in 0..11 {
            let count = counts.iter().find(|(filled, _)| *filled == list).map_or(0, |(_, count)| *count);
            effect.lists[list] = effect.data.len();
            effect.set(0x10 + list * 8, effect.lists[list]);
            effect.set(0x14 + list * 8, count);
            effect.data.resize(effect.lists[list] + count * Self::SIZES[list], 0);
        }
        let root = effect.at(NODES, 0);
        effect.set(root, 2000);
        effect.set(root + 0x10, children);
        effect.set(root + 0x28, root + 0x30);
        effect
    }

    fn at(&self, list: usize, record: usize) -> usize {
        self.lists[list] + record * Self::SIZES[list]
    }

    fn set(&mut self, at: usize, number: usize) {
        set(&mut self.data, at, number);
    }

    fn read(&self) -> Read {
        testing::read("FxrGameReader", Game::Er, "f1.fxr", &self.data)
    }
}

#[test]
fn states_can_share_conditions() {
    const COUNT: usize = 1_000;
    let mut effect = Effect::new(&[(STATE_LISTS, 1), (STATES, COUNT), (CONDITIONS, COUNT), (NODES, 1)], 0);
    let list = effect.at(STATE_LISTS, 0);
    effect.set(list + 4, COUNT);
    effect.set(list + 8, effect.at(STATES, 0));
    for i in 0..COUNT {
        let state = effect.at(STATES, i);
        effect.set(state + 4, COUNT);
        effect.set(state + 8, effect.at(CONDITIONS, 0));
    }
    assert_too_much(effect.read());
}

#[test]
fn every_node_can_be_below_every_other() {
    const COUNT: usize = 3_000;
    let mut effect = Effect::new(&[(STATE_LISTS, 1), (NODES, COUNT)], 0);
    for i in 0..COUNT {
        let node = effect.at(NODES, i);
        effect.set(node, 2000);
        effect.set(node + 0x10, COUNT);
        effect.set(node + 0x28, effect.at(NODES, 0));
    }
    assert_fatal(effect.read(), "FXR-SharedNode", COUNT * COUNT);
}

#[test]
fn nodes_can_share_the_configs_of_their_states() {
    const COUNT: usize = 2_000;
    let lists = [(STATE_LISTS, 1), (NODES, 1 + COUNT), (ACTIONS, 1), (BLOCKS, 1), (VALUES, COUNT)];
    let mut effect = Effect::new(&lists, COUNT);
    let (action, block) = (effect.at(ACTIONS, 0), effect.at(BLOCKS, 0));
    effect.set(action + 0xC, 1);
    effect.set(action + 0x28, block);
    effect.set(block, effect.at(VALUES, 0));
    effect.set(block + 8, COUNT);
    for i in 1..=COUNT {
        let node = effect.at(NODES, i);
        effect.set(node, 2200);
        effect.set(node + 0xC, 1);
        effect.set(node + 0x20, action);
    }
    assert_too_much(effect.read());
}

#[test]
fn a_name_lookup_table_can_have_one_group() {
    const COUNT: usize = 6_000;
    let files =
        (0..COUNT as i32).map(|id| BinderFile { id, name: Some(id.to_string()), ..Default::default() }).collect();
    let mut data = Bnd4 { files, extended: 4, ..Default::default() }.to_bytes().unwrap();
    let table = u32::from_le_bytes(data[0x38..0x3C].try_into().unwrap()) as usize;
    set(&mut data, table + 8, 1);
    let group = table + usize::from(data[table + 0xC]);
    set(&mut data, group, COUNT);
    set(&mut data, group + 4, 0);
    assert_too_much(testing::read("Bnd4GameReader", Game::Er, "a.objbnd", &data));
}
