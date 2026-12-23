use std::ops::Add;

use super::math;
use super::row::ParamRow;

/// An amount for each type of damage.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct AttackDamage {
    pub physical: f32,
    pub magic: f32,
    pub fire: f32,
    pub lightning: f32,
    /// Holy in Elden Ring and Nightreign.
    pub dark: f32,
    pub stamina: f32,
}

impl AttackDamage {
    pub const ONE: Self = Self::splat(1.0);

    /// The same amount of every type.
    pub const fn splat(amount: f32) -> Self {
        Self { physical: amount, magic: amount, fire: amount, lightning: amount, dark: amount, stamina: amount }
    }

    fn with(self, other: Self, combine: impl Fn(f32, f32) -> f32) -> Self {
        Self {
            physical: combine(self.physical, other.physical),
            magic: combine(self.magic, other.magic),
            fire: combine(self.fire, other.fire),
            lightning: combine(self.lightning, other.lightning),
            dark: combine(self.dark, other.dark),
            stamina: combine(self.stamina, other.stamina),
        }
    }

    /// Each type multiplied by its own rate.
    pub fn scale(self, rates: Self) -> Self {
        self.with(rates, |amount, rate| amount * rate)
    }

    /// Each rate lowered by its own amount, stopping at 0.
    pub fn reduce(self, by: Self) -> Self {
        self.with(by, |rate, by| math::max(0.0, rate - by))
    }

    pub fn is_zero(self) -> bool {
        self == Self::default()
    }
}

impl Add for AttackDamage {
    type Output = Self;

    fn add(self, other: Self) -> Self {
        self.with(other, |a, b| a + b)
    }
}

/// What a bullet deals, taken from its attack row.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct AttackDefinition {
    pub row_id: i32,
    /// The attack power of the row.
    pub flat: AttackDamage,
    /// Percentages of the attack power of whatever fired the bullet, which isn't known here. These are 100 on most rows,
    /// also for types of damage that the row doesn't deal, so only other values say anything.
    pub correction: AttackDamage,
    /// The reach of the attack, which is 0 if it is left to the bullet's own radius.
    pub radius: f32,
}

impl AttackDefinition {
    const HITS: usize = 16;

    pub fn of(row: ParamRow) -> Self {
        let radii = (0..Self::HITS).map(|hit| read(row, &format!("hit{hit}_Radius")));
        Self {
            row_id: row.id(),
            flat: damage(row, ""),
            correction: damage(row, "Correction"),
            radius: radii.fold(0.0, math::max),
        }
    }
}

fn damage(row: ParamRow, suffix: &str) -> AttackDamage {
    let read = |field| read(row, &format!("{field}{suffix}"));
    AttackDamage {
        physical: read("atkPhys"),
        magic: read("atkMag"),
        fire: read("atkFire"),
        lightning: read("atkThun"),
        dark: read("atkDark"),
        stamina: read("atkStam"),
    }
}

/// Dark Souls III has most of these fields with a capital letter.
fn read(row: ParamRow, field: &str) -> f32 {
    let capital = field[..1].to_uppercase() + &field[1..];
    row.float(0.0, &[field, &capital])
}
