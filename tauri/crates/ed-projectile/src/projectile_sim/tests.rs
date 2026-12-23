//! What stands in for .NET's own functions, compared with them (`VisualProjectileSim.cs` in tauri/parity-app).

use super::math;
use super::queue::Queue;
use super::random::Random;

macro_rules! words {
    ($name:literal) => {
        include_bytes!(concat!("../../tests/fixtures/projectile_sim/", $name))
            .as_chunks::<4>()
            .0
            .iter()
            .map(|word| u32::from_le_bytes(*word))
    };
}

#[test]
fn random_numbers_are_those_of_dotnet() {
    let mut words = words!("random.bin");
    let mut seeds = 0;
    while let Some(seed) = words.next() {
        let mut random = Random::new(seed as i32);
        let expected: Vec<_> = words.by_ref().take(120).map(f32::from_bits).collect();
        let actual: Vec<_> = expected.iter().map(|_| random.next_f32()).collect();
        assert_eq!(actual, expected, "seed {}", seed as i32);
        seeds += 1;
    }
    assert_eq!(seeds, 11);
}

#[test]
fn functions_treat_nan_and_zeros_as_dotnet() {
    let words: Vec<_> = words!("math.bin").map(f32::from_bits).collect();
    let rows: Vec<_> = words.chunks(5 + 16 * 6).collect();
    let mut expected = Vec::new();
    let mut actual = Vec::new();
    for row in &rows {
        let x = row[0];
        expected.extend(&row[1..]);
        actual.extend([math::radians(x), math::degrees(x), math::clamp(x, 0.0, 1.0), math::clamp(x, -90.0, 90.0)]);
        for other in &rows {
            let y = other[0];
            let (max, min) = (math::max(x, y), math::min(x, y));
            actual.extend([max, min, max, min, math::lerp(x, y, 0.3), math::lerp(0.6, x, y)]);
        }
    }
    assert_eq!((rows.len(), actual.len()), (16, expected.len()));
    let is_same = |(a, b): (&f32, &f32)| a.to_bits() == b.to_bits() || a.is_nan() && b.is_nan();
    let wrong: Vec<_> = actual.iter().zip(&expected).enumerate().filter(|(_, pair)| !is_same(*pair)).collect();
    assert!(wrong.is_empty(), "{wrong:?}");
}

#[test]
fn a_queue_gives_equal_priorities_in_the_order_of_dotnet() {
    const ROUNDS: usize = 40;
    let mut words = words!("queue.bin");
    let mut taken = 0;
    for round in 0..ROUNDS {
        let mut queue = Queue::default();
        for step in 0..60 {
            let (takes, priority, value) = (words.next(), words.next().unwrap(), words.next().unwrap());
            if takes == Some(0) {
                queue.push(f32::from_bits(priority), value);
                continue;
            }
            let first = queue.first().unwrap();
            assert!(first.to_bits() == priority || first.is_nan() && f32::from_bits(priority).is_nan());
            assert_eq!(queue.pop(), Some(value), "round {round}, step {step}");
            taken += 1;
        }
    }
    assert!(words.next().is_none() && taken > 500, "{taken}");
}
