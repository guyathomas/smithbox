//! Time acts, state machines and event files whose numbers or nesting would keep a reader busy too long, or overflow its stack.

use sb_containers::Game;
use sb_gameread::{testing, GameReadReport, ReadError};

/// A file of zeros with these numbers in it.
fn file(length: usize, numbers: &[(usize, u32)]) -> Vec<u8> {
    let mut data = vec![0; length];
    for (at, number) in numbers {
        data[*at..at + 4].copy_from_slice(&number.to_le_bytes());
    }
    data
}

fn rules(report: Result<Option<GameReadReport>, ReadError>) -> Vec<&'static str> {
    report.unwrap().unwrap().counts.keys().copied().collect()
}

#[test]
fn an_id_range_can_be_as_long_as_it_says() {
    const TAE: u32 = 0x20454154;
    let numbers = [
        (0, TAE),
        (8, 0x1000D),
        (0x18, 1),
        (0x20, 0x40),
        // Four billion animations, and nothing that says where
        (0x44, u32::MAX),
        (0x50, 0x70),
        // One range that has them all
        (0x70, 1),
        (0x78, 0x80),
        (0x80, 0),
        (0x84, u32::MAX - 1),
    ];
    let report = testing::read("TaeGameReader", Game::Er, "a00.tae", &file(0x100, &numbers));
    assert_eq!(rules(report), ["TAE-Count", "OutOfBounds"]);
}

#[test]
fn conditions_can_be_inside_each_other_without_limit() {
    const COUNT: usize = 200_000;
    let start = 0x6C;
    let machine = start + 0x2C;
    let state = machine + 0x10;
    let conditions = state + 0x24;
    let links = conditions + COUNT * 0x1C;
    let expression = links + COUNT * 4;
    let offset = |at: usize| (at - start) as u32;

    let mut numbers = vec![
        (0, u32::from_le_bytes(*b"fSSL")),
        (8, 2),
        (0xC, 2),
        (0x10, 0x54),
        (0x14, offset(expression + 4)),
        (0x18, 6),
        (0x1C, 0x2C),
        (0x20, 1),
        (0x24, 0x10),
        (0x28, 1),
        (0x2C, 0x24),
        (0x30, 1),
        (0x34, 0x1C),
        (0x38, COUNT as u32),
        (0x3C, 0x10),
        (0x44, 8),
        (0x4C, offset(links)),
        (0x50, COUNT as u32),
        (machine + 4, offset(state)),
        (machine + 8, 1),
        (machine + 0xC, offset(state)),
        (state + 4, offset(links)),
        (state + 8, 1),
        (expression, 0xA141),
    ];
    for i in 0..COUNT {
        let condition = conditions + i * 0x1C;
        numbers.extend([
            (condition, u32::MAX),
            (condition + 0xC, offset(links + (i + 1) * 4)),
            (condition + 0x10, u32::from(i + 1 < COUNT)),
            (condition + 0x14, offset(expression)),
            (condition + 0x18, 2),
            (links + i * 4, offset(condition)),
        ]);
    }
    let data = file(expression + 4, &numbers);
    assert!(rules(testing::read("EsdGameReader", Game::Ds2, "a.esd", &data)).is_empty());

    // The last one leads back to the first
    numbers
        .extend([(conditions + (COUNT - 1) * 0x1C + 0xC, offset(links)), (conditions + (COUNT - 1) * 0x1C + 0x10, 1)]);
    let data = file(expression + 4, &numbers);
    assert_eq!(rules(testing::read("EsdGameReader", Game::Ds2, "a.esd", &data)), ["ESD-Loop"]);
}

#[test]
fn lists_that_many_events_share_end_the_check() {
    const EVENTS: usize = 2_000;
    const INSTRUCTIONS: usize = 20_000;
    let events = 0x54;
    let instructions = events + EVENTS * 0x1C;
    let length = instructions + INSTRUCTIONS * 0x18;
    let mut numbers = vec![
        (0, u32::from_le_bytes(*b"EVD\0")),
        (0xC, length as u32),
        (0x10, EVENTS as u32),
        (0x14, events as u32),
        (0x1C, instructions as u32),
    ];
    for i in 0..EVENTS {
        numbers.extend([(events + i * 0x1C, i as u32), (events + i * 0x1C + 4, 10)]);
    }
    let read =
        |numbers: &[(usize, u32)]| testing::read("EmevdGameReader", Game::Ds1r, "a.emevd", &file(length, numbers));
    assert!(rules(read(&numbers)).is_empty());

    numbers.extend((0..EVENTS).map(|i| (events + i * 0x1C + 4, INSTRUCTIONS as u32)));
    assert!(matches!(read(&numbers), Err(ReadError::Failed(_))));
}
