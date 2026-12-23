use std::collections::{HashMap, HashSet};
use std::mem::discriminant;

use ed_projectile::projectile_sim::*;
use sb_io::Vector3;
use sb_settings::settings::{CastOrientation, ImpactSurface, TargetMotion};

use super::words::Words;

/// Sines, cosines and the like come from the system's library, and those of others than Linux can differ in the last bit.
const IS_EXACT: bool = cfg!(target_os = "linux");
/// What the last bit can grow to over a flight.
const TOLERANCE: f32 = if IS_EXACT { 0.0 } else { 0.01 };

/// What of a case isn't the same, and everything of it as one number.
struct Comparison<'a> {
    words: &'a mut Words,
    wrong: Vec<String>,
    all: u32,
}

impl Comparison<'_> {
    fn hash(&mut self, word: u32) {
        let value = if f32::from_bits(word).is_nan() { f32::NAN.to_bits() } else { word };
        for byte in value.to_le_bytes() {
            self.all = (self.all ^ u32::from(byte)).wrapping_mul(16_777_619);
        }
    }

    fn add(&mut self, name: &str, value: u32, is_written: bool) {
        self.hash(value);
        if is_written {
            self.same(name, value);
        }
    }

    fn same(&mut self, name: &str, value: u32) {
        let expected = self.words.word();
        if value != expected {
            self.wrong.push(format!("{name}: {} in C#, {} here", expected as i32, value as i32));
        }
    }

    fn close(&mut self, name: &str, value: f32) {
        let expected = self.words.float();
        let is_same = value.to_bits() == expected.to_bits()
            || value.is_nan() && expected.is_nan()
            || (value - expected).abs() <= TOLERANCE * expected.abs().max(1.0);
        if !is_same {
            self.wrong.push(format!("{name}: {expected:?} in C#, {value:?} here"));
        }
    }

    fn add_float(&mut self, name: &str, value: f32, is_written: bool) {
        self.hash(value.to_bits());
        if is_written {
            self.close(name, value);
        }
    }

    fn add_vector(&mut self, name: &str, value: Vector3, is_written: bool) {
        for value in [value.x, value.y, value.z] {
            self.add_float(name, value, is_written);
        }
    }

    fn add_damage(&mut self, name: &str, value: AttackDamage, is_written: bool) {
        for value in [value.physical, value.magic, value.fire, value.lightning, value.dark, value.stamina] {
            self.add_float(name, value, is_written);
        }
    }

    fn vector(&mut self, name: &str, value: Vector3) {
        for value in [value.x, value.y, value.z] {
            self.close(name, value);
        }
    }
}

fn settings(words: &mut Words) -> SimulationSettings {
    SimulationSettings {
        launch_height: words.float(),
        emit_height: words.float(),
        fixed_emit_radius: words.float(),
        behind_target_height: words.float(),
        behind_target_distance: words.float(),
        orientation: CastOrientation(words.int()),
        ground_collision: words.flag(),
        simulate_wall: words.flag(),
        wall_distance: words.float(),
        wall_width: words.float(),
        wall_height: words.float(),
        surface: ImpactSurface(words.int()),
        simulate_target: words.flag(),
        target_position: words.vector(),
        target_radius: words.float(),
        motion: TargetMotion(words.int()),
        target_speed: words.float(),
        target_range: words.float(),
        seed: words.int(),
        emitter_duration: words.float(),
        distance_scale: words.float(),
        distance_up_effect: words.flag(),
    }
}

/// Reads what C# recorded and compares it, bit for bit where [`TOLERANCE`] is 0.
fn compare(
    words: &mut Words,
    result: &SimulationResult,
    settings: &SimulationSettings,
    bullets: &HashMap<i32, BulletDefinition>,
) -> Vec<String> {
    let mut to = Comparison { words, wrong: Vec::new(), all: 2_166_136_261 };
    to.same("tracks", result.tracks.len() as u32);
    if !to.wrong.is_empty() {
        // Nothing after it can be read
        return to.wrong;
    }
    for (index, track) in result.tracks.iter().enumerate() {
        let name = |what: &str| format!("track {index}, {what}");
        let is_written = index < 6;
        to.add(&name("row"), track.row_id as u32, is_written);
        to.add(&name("origin"), track.origin as u32, is_written);
        to.add(&name("parent"), track.parent.map_or(u32::MAX, |parent| parent as u32), is_written);
        to.add(&name("generation"), track.generation as u32, is_written);
        to.add_float(&name("start"), track.spawn_time, is_written);
        to.add_float(&name("end"), track.end_time, is_written);
        to.add(&name("way it ended"), track.end as u32, is_written);
        to.add(&name("withheld"), u32::from(track.chain_withheld), is_written);
        to.add(&name("samples"), track.samples.len() as u32, is_written);
        if !to.wrong.is_empty() {
            return to.wrong;
        }
        for (at, sample) in track.samples.iter().enumerate() {
            to.add_float(&name(&format!("time {at}")), sample.time, is_written && at % 24 == 0);
            to.add_vector(&name(&format!("position {at}")), sample.position, is_written && at % 24 == 0);
        }
        to.add_vector(&name("last position"), track.samples[track.samples.len() - 1].position, is_written);
        for _ in 0..if index < 3 { 4 } else { 0 } {
            let time = to.words.float();
            if IS_EXACT {
                to.same(&name("active"), u32::from(track.is_active(time)));
            } else {
                to.words.word();
            }
            to.vector(&name("position at a time"), track.position_at(time));
            to.close(&name("radius at a time"), track.radius_at(time));
        }
    }
    to.same("hits", result.damage.len() as u32);
    if !to.wrong.is_empty() {
        return to.wrong;
    }
    for (index, event) in result.damage.iter().enumerate() {
        let name = format!("hit {index}");
        let is_written = index < 3;
        to.add_float(&name, event.time, is_written);
        to.add(&name, event.track as u32, is_written);
        to.add(&name, event.attack.row_id as u32, is_written);
        to.add_damage(&name, event.rates, is_written);
        to.add_damage(&name, event.flat(), is_written);
        to.add_damage(&name, event.correction(), is_written);
    }
    to.close("duration", result.duration);
    to.same("warnings", result.warnings.0);
    let ignored = Ignored(to.words.word());
    // C# means to say what a bullet can't do without a target, but says nothing at all when it has nothing to aim at
    let mut meant = Ignored::NONE;
    for bullet in result.tracks.iter().map(|track| &bullets[&track.row_id]) {
        let aims = bullet.no_lock_target_distance != 0.0;
        meant.add(bullet.ignored.without(if aims { Ignored::HOMING } else { Ignored::NONE }));
    }
    let has_all = !result.warnings.has(Warnings::PROJECTILE_LIMIT) && !result.warnings.has(Warnings::TIME_LIMIT);
    let is_right = match (settings.simulate_target, has_all) {
        (true, _) => result.ignored == ignored,
        (false, true) => result.ignored == meant,
        // Those that were never fired are known too
        (false, false) => result.ignored.has(meant) && result.ignored.has(ignored),
    };
    if !is_right {
        to.wrong.push(format!("ignored: {ignored:?} in C#, {:?} here", result.ignored));
    }
    to.vector("bounds", result.bounds_min);
    to.vector("bounds", result.bounds_max);
    let (all, expected) = (to.all, to.words.word());
    if IS_EXACT && all != expected {
        to.wrong.push("something that isn't written on its own".to_owned());
    }
    to.close("period", settings.target_period());
    to.vector("target", settings.target_position_at(1.7));
    to.wrong
}

#[test]
fn bullets_fly_as_in_csharp() {
    let mut words = Words::open("flights.bin");
    let (mut origins, mut ends) = (HashSet::new(), HashSet::new());
    let (mut warnings, mut ignored) = (Warnings::NONE, Ignored::NONE);
    let (mut hits, mut withheld) = (0, 0);
    let mut wrong = Vec::new();
    for case in 0..words.word() {
        let settings = settings(&mut words);
        let count = words.word();
        let read = |_| words.bullet(|id| Some(format!("B{id}").into()));
        let bullets: HashMap<_, _> = (0..count).map(read).map(|bullet| (bullet.row_id, bullet)).collect();
        let roots = words.list();
        let result = run(&roots, |id| bullets.get(&id).cloned(), &settings);
        let mut recorded = words.part();
        let differences = compare(&mut recorded, &result, &settings, &bullets);
        assert!(!differences.is_empty() || recorded.is_empty(), "case {case} has more than the test reads");
        wrong.extend(differences.into_iter().next().map(|first| format!("case {case}: {first}")));

        for track in &result.tracks {
            assert_eq!(track.name.as_deref(), Some(format!("B{}", track.row_id).as_str()));
            origins.insert(discriminant(&track.origin));
            ends.insert(discriminant(&track.end));
            withheld += usize::from(track.chain_withheld);
        }
        warnings.add(result.warnings);
        ignored.add(result.ignored);
        hits += result.damage.len();
    }
    assert!(words.is_empty(), "the fixture has more than the test reads");
    // In some flights the last bit decides whether a bullet hits something
    let most = if IS_EXACT { 0 } else { 32 };
    assert!(wrong.len() <= most, "{} cases differ:\n{}", wrong.len(), wrong.join("\n"));

    // The cases have some of everything
    assert_eq!((origins.len(), ends.len()), (3, 5));
    assert_eq!((warnings, ignored), (Warnings(47), Ignored(15)));
    assert!(hits > 100 && withheld > 20, "{hits} hits, {withheld} withheld");
}
