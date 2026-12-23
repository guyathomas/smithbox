//! Reads the files of 32-bit words of `VisualProjectileSim.cs`.

use std::path::Path;
use std::sync::Arc;

use ed_projectile::projectile_sim::*;
use sb_io::Vector3;

pub struct Words(std::vec::IntoIter<u32>);

pub fn fixture(name: &str) -> Vec<u8> {
    std::fs::read(Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/projectile_sim").join(name)).unwrap()
}

impl Words {
    pub fn open(name: &str) -> Self {
        let words: Vec<_> = fixture(name).as_chunks::<4>().0.iter().map(|word| u32::from_le_bytes(*word)).collect();
        Self(words.into_iter())
    }

    /// A part that has its length before it.
    pub fn part(&mut self) -> Self {
        let length = self.word() as usize;
        Self(self.0.by_ref().take(length).collect::<Vec<_>>().into_iter())
    }

    pub fn is_empty(&self) -> bool {
        self.0.len() == 0
    }

    pub fn word(&mut self) -> u32 {
        self.0.next().expect("the fixture is too short")
    }

    pub fn int(&mut self) -> i32 {
        self.word() as i32
    }

    pub fn flag(&mut self) -> bool {
        self.word() != 0
    }

    pub fn float(&mut self) -> f32 {
        f32::from_bits(self.word())
    }

    pub fn vector(&mut self) -> Vector3 {
        Vector3::new(self.float(), self.float(), self.float())
    }

    pub fn list(&mut self) -> Vec<i32> {
        (0..self.word()).map(|_| self.int()).collect()
    }

    pub fn bytes(&mut self, count: usize) -> Vec<u8> {
        let mut bytes: Vec<_> = (0..count.div_ceil(4)).flat_map(|_| self.word().to_le_bytes()).collect();
        bytes.truncate(count);
        bytes
    }

    pub fn damage(&mut self) -> AttackDamage {
        AttackDamage {
            physical: self.float(),
            magic: self.float(),
            fire: self.float(),
            lightning: self.float(),
            dark: self.float(),
            stamina: self.float(),
        }
    }

    pub fn attack(&mut self) -> Option<AttackDefinition> {
        self.flag().then(|| AttackDefinition {
            row_id: self.int(),
            flat: self.damage(),
            correction: self.damage(),
            radius: self.float(),
        })
    }

    /// `name` is what it has in C# too, which the words leave out.
    pub fn bullet(&mut self, name: impl FnOnce(i32) -> Option<Arc<str>>) -> BulletDefinition {
        let row_id = self.int();
        BulletDefinition {
            row_id,
            name: name(row_id),
            attack: self.attack(),
            damage_interval: self.float(),
            life: self.float(),
            life_random: self.float(),
            range: self.float(),
            gravity_in_range: self.float(),
            gravity_out_range: self.float(),
            gravity_start_time: self.float(),
            accel_in_range: self.float(),
            accel_out_range: self.float(),
            accel_start_time: self.float(),
            accel_end_time: self.float(),
            initial_speed: self.float(),
            max_speed: self.float(),
            min_speed: self.float(),
            external_force: self.float(),
            radius: self.float(),
            radius_max: self.float(),
            spread_time: self.float(),
            homing_rate: self.float(),
            homing_begin_distance: self.float(),
            homing_begin_time: self.float(),
            homing_end_distance: self.float(),
            homing_stop_range: self.float(),
            homing_stop_angle: self.float(),
            homing_offset: self.float(),
            homing_height_offset: self.float(),
            no_lock_target_distance: self.float(),
            volley_count: self.int(),
            volley_interval: self.float(),
            volley_angle_y: self.float(),
            volley_angle_x: self.float(),
            shots_per_volley: self.int(),
            shot_angle_y: self.float(),
            shot_angle_x: self.float(),
            batch_interval: self.float(),
            angle_y: self.float(),
            angle_x: self.float(),
            angle_y_random: self.float(),
            angle_x_random: self.float(),
            lock_angle: self.float(),
            leads_target: self.flag(),
            chain_children: self.list(),
            chain_condition: ChainCondition(self.int()),
            chain_delay: self.float(),
            interval_children: self.list(),
            interval_min: self.float(),
            interval_max: self.float(),
            interval_wait: self.float(),
            interval_limit: self.int(),
            howitzer: self.flag(),
            howitzer_angle_min: self.float(),
            howitzer_angle_max: self.float(),
            howitzer_speed_min: self.float(),
            howitzer_speed_max: self.float(),
            emit_position: EmitPosition(self.int()),
            emit_radius: self.option(Self::float),
            posture: self.option(|words| ChildPosture(words.int())),
            child_aimed_from_owner: self.flag(),
            child_inherits_speed: self.flag(),
            penetrates_map: self.flag(),
            penetrates_character: self.flag(),
            distance_up_rate: self.float(),
            damage_falloff: self.damage(),
            ignored: Ignored(self.word()),
        }
    }

    /// Its place is there also when there is none.
    fn option<T>(&mut self, read: impl FnOnce(&mut Self) -> T) -> Option<T> {
        let is_there = self.flag();
        let value = read(self);
        is_there.then_some(value)
    }
}
