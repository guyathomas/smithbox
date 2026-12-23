//! Files in which many lists lie over the same data. To go through all of them could take hours, so the check gives up. A large
//! file without that is read to its end.

use sb_containers::Game;
use sb_gameread::{testing, ReadError};

fn put(data: &mut [u8], at: usize, numbers: &[usize]) {
    for (place, number) in data[at..].as_chunks_mut().0.iter_mut().zip(numbers) {
        *place = u32::try_from(*number).unwrap().to_le_bytes();
    }
}

fn assert_too_much(reader: &str, game: Game, name: &str, data: &[u8]) {
    let result = testing::read(reader, game, name, data);
    assert!(matches!(result, Err(ReadError::Failed(_))), "{:?}", result.map(|report| report.unwrap().counts));
}

#[test]
fn nodes_of_a_graph_share_their_lists() {
    const NODES: usize = 0x20;
    let (count, edge) = (8192, NODES + 8192 * 0x20);
    let list = edge + 0x24;
    let mut data = vec![0; list + count * 4];
    put(&mut data, 0, &[1, 0, count, NODES, 1, edge]);
    for i in 0..count {
        put(&mut data, NODES + i * 0x20, &[count, 0, 0, 0, list, list]);
    }
    assert_too_much("OldNavmeshGameReader", Game::Ds1r, "m10.mcg", &data);
}

#[test]
fn timelines_of_a_cutscene_share_their_parameters() {
    const CUT: usize = 0x84;
    const TIMELINES: usize = CUT + 0x60;
    let count = 4000;
    let parameters = TIMELINES + count * 0x14;
    let mut data = vec![0; parameters + count * 0x60];
    data[..4].copy_from_slice(b"MQB ");
    put(&mut data, 8, &[0xCA, 0x24, 0, 1]);
    put(&mut data, 0x24 + 0x48, &[1]);
    put(&mut data, CUT + 0x50, &[count, TIMELINES]);
    for i in 0..count {
        put(&mut data, TIMELINES + i * 0x14, &[0, 0, parameters, count, u32::MAX as usize]);
    }
    assert_too_much("CutsceneGameReader", Game::Er, "s10.mqb", &data);
}

/// An ANIBND with one time act, in which each range has all animations. They import the one before, but for every tenth.
fn anibnd(ranges: usize, animations: usize) -> Vec<u8> {
    const ACT: usize = 0x80;
    let entries = 0x80 + ranges * 0x10;
    let bodies = entries + animations * 0x10;
    let mut act = vec![0; bodies + animations * 0x48];
    put(&mut act, 0x18, &[1, 0, 0x40]);
    put(&mut act, 0x40, &[0, ranges * animations, 0, 0, 0x70]);
    put(&mut act, 0x70, &[ranges, 0, 0x80]);
    for i in 0..ranges {
        put(&mut act, 0x80 + i * 0x10, &[0, animations - 1, entries]);
    }
    for i in 0..animations {
        let body = bodies + i * 0x48;
        put(&mut act, entries + i * 0x10, &[i, 0, body]);
        put(&mut act, body + 0x18, &[body + 0x28]);
        put(&mut act, body + 0x28, &[usize::from(i % 10 > 0), 0, body + 0x38]);
        put(&mut act, body + 0x40, &[i.saturating_sub(1)]);
    }

    let mut data = vec![0; ACT];
    data[..4].copy_from_slice(b"BND4");
    put(&mut data, 0xC, &[1, 0x40, 0]);
    put(&mut data, 0x20, &[0x24]);
    data[0x30..0x32].copy_from_slice(&[1, 0x74]);
    put(&mut data, 0x40, &[0x40, u32::MAX as usize, act.len(), 0, act.len(), 0, ACT, 3_000_000, 0x64]);
    for (i, letter) in "a00.tae".bytes().enumerate() {
        data[0x64 + i * 2] = letter;
    }
    data.extend(act);
    data
}

#[test]
fn a_time_act_can_have_many_animations() {
    let mut data = anibnd(1, 10_000);
    let issues =
        |data: &[u8]| testing::read("AnibndTaeReader", Game::Er, "c0000.anibnd", data).unwrap().unwrap().issues;
    assert_eq!(issues(&data), []);

    // The import of the last one
    let import = data.len() - 8;
    put(&mut data, import, &[10_000]);
    assert!(
        matches!(&issues(&data)[..], [issue] if issue.message.starts_with("Animation 9999 imports animation 10000,"))
    );
}

#[test]
fn ranges_of_a_time_act_share_their_animations() {
    assert_too_much("AnibndTaeReader", Game::Er, "c0000.anibnd", &anibnd(4000, 4000));
}
