use std::sync::Arc;

use super::attack::{AttackDamage, AttackDefinition};
use super::math;
use super::row::ParamRow;

/// The values of a field, as numbers, so that one without a name is kept.
macro_rules! values {
    ($($(#[$doc:meta])* $name:ident { $($(#[$about:meta])* $value:ident = $n:literal,)* })*) => {
        $(
            $(#[$doc])*
            #[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash)]
            pub struct $name(pub i32);

            impl $name {
                $($(#[$about])* pub const $value: Self = Self($n);)*
            }
        )*
    };
}

values! {
    /// When a bullet may hand over to its chained bullets (`launchConditionType`).
    ChainCondition {
        ALWAYS = 0,
        WATER = 1,
        WATER_OR_SWAMP = 2,
        NOT_CHARACTER = 3,
        CHARACTER_ONLY = 4,
        /// Not defined by any TDF. Elden Ring launches these only when a bullet hits the map or an object, never on a
        /// character or when it runs out (eldenring.exe 14039DA50).
        MAP_ONLY = 5,
        /// Only when another bullet is absorbed, which isn't something that happens in the simulation.
        ABSORBED = 6,
        NO_IMPACT = 254,
        IMPACT_ONLY = 255,
    }

    /// The direction that a bullet created by another one is turned to (`sfxPostureType`).
    ChildPosture {
        PARENT = 0,
        HORIZONTAL = 1,
        IMPACT = 2,
    }

    /// Where a bullet starts (`EmittePosType`).
    EmitPosition {
        SOURCE = 0,
        AROUND_SOURCE = 1,
        ABOVE_SOURCE = 2,
        TARGET = 3,
        AROUND_TARGET = 4,
        PARENT = 5,
        BEHIND_TARGET = 6,
    }

    /// How a spell slot gets used (`consumeType`).
    SpellSlot {
        DEFAULT = 0,
        CHARGED = 1,
        NONE = 2,
    }
}

/// Bits that can be combined.
macro_rules! flags {
    ($($(#[$doc:meta])* $name:ident { $($(#[$about:meta])* $value:ident = $n:literal,)* })*) => {
        $(
            $(#[$doc])*
            #[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash)]
            pub struct $name(pub u32);

            impl $name {
                pub const NONE: Self = Self(0);
                $($(#[$about])* pub const $value: Self = Self($n);)*

                pub fn is_none(self) -> bool {
                    self.0 == 0
                }

                pub fn has(self, flags: Self) -> bool {
                    self.0 & flags.0 == flags.0
                }

                pub fn add(&mut self, flags: Self) {
                    self.0 |= flags.0;
                }

                pub fn without(self, flags: Self) -> Self {
                    Self(self.0 & !flags.0)
                }
            }
        )*
    };
}

pub(super) use flags;

flags! {
    /// The parts of a bullet that have no effect on the simulation.
    Ignored {
        HOMING = 1,
        EMIT_POSITION = 2,
        FOLLOWING = 4,
        ARC = 8,
    }
}

/// A bullet in a spell row.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SpellBullet {
    pub id: i32,
    pub slot: SpellSlot,
}

/// A bullet row with the differences between games taken out of it. The rules follow eldenring.exe where they are known
/// (`Claude/Documentation`, Projectile Editor), and each comes from a field, so a game without the field doesn't have it.
#[derive(Debug, Clone, PartialEq)]
pub struct BulletDefinition {
    pub row_id: i32,
    pub name: Option<Arc<str>>,

    pub attack: Option<AttackDefinition>,
    /// How long a hit is remembered for, after which the same target can be hit again. Forever at 0.
    pub damage_interval: f32,

    /// Forever below 0.
    pub life: f32,
    pub life_random: f32,

    /// Gravity and acceleration each have a value for before and after this distance has been covered.
    pub range: f32,
    pub gravity_in_range: f32,
    pub gravity_out_range: f32,
    pub gravity_start_time: f32,
    pub accel_in_range: f32,
    pub accel_out_range: f32,
    pub accel_start_time: f32,
    pub accel_end_time: f32,
    pub initial_speed: f32,
    pub max_speed: f32,
    pub min_speed: f32,
    pub external_force: f32,

    pub radius: f32,
    pub radius_max: f32,
    pub spread_time: f32,

    /// The most the bullet can turn each second, in degrees, in any direction. `homingAngleX` isn't used: eldenring.exe
    /// never reads it.
    pub homing_rate: f32,
    pub homing_begin_distance: f32,
    pub homing_begin_time: f32,
    /// Homing stops for good on this and the next two, which are off at 0.
    pub homing_end_distance: f32,
    pub homing_stop_range: f32,
    pub homing_stop_angle: f32,
    /// Where the bullet aims relative to the target.
    pub homing_offset: f32,
    pub homing_height_offset: f32,
    /// How far ahead a bullet aims with no target. Off at 0, and below 0 it is the row's own range.
    pub no_lock_target_distance: f32,

    /// Volleys are fired one after the other, and each one is made up of shots fired at the same time. Only Dark Souls II
    /// spaces them out (`automaticInterval`): elsewhere `numShoot` fires in one frame.
    pub volley_count: i32,
    pub volley_interval: f32,
    pub volley_angle_y: f32,
    pub volley_angle_x: f32,
    pub shots_per_volley: i32,
    pub shot_angle_y: f32,
    pub shot_angle_x: f32,
    /// How often the whole volley fires again while its emitter lasts (`shootInterval`), or 0 for once.
    pub batch_interval: f32,

    pub angle_y: f32,
    pub angle_x: f32,
    /// To either side.
    pub angle_y_random: f32,
    pub angle_x_random: f32,
    /// How far a bullet turns towards the target when it's fired, in degrees (`lockShootLimitAng`).
    pub lock_angle: f32,
    /// Whether a bullet aims ahead of a moving target (`predictionShootObserveTime`).
    pub leads_target: bool,

    pub chain_children: Vec<i32>,
    pub chain_condition: ChainCondition,
    pub chain_delay: f32,

    pub interval_children: Vec<i32>,
    pub interval_min: f32,
    pub interval_max: f32,
    pub interval_wait: f32,
    pub interval_limit: i32,

    /// Lobs the bullet at the target (`ballisticCalcType` 1), solving its angle and speed within these limits.
    pub howitzer: bool,
    pub howitzer_angle_min: f32,
    pub howitzer_angle_max: f32,
    pub howitzer_speed_min: f32,
    pub howitzer_speed_max: f32,

    pub emit_position: EmitPosition,
    /// How far around its source or target a bullet can start. Older games have no field for this, as they use a fixed
    /// distance.
    pub emit_radius: Option<f32>,
    /// How this bullet is turned when it's created, or `None` for params without the field, whose bullets are measured from
    /// the horizontal, as `shootAngleXZ` is described.
    pub posture: Option<ChildPosture>,
    pub child_aimed_from_owner: bool,
    pub child_inherits_speed: bool,

    pub penetrates_map: bool,
    pub penetrates_character: bool,

    /// The range multiplier used while the shooter has the special effect that raises it (`spBulletDistUpRate`).
    pub distance_up_rate: f32,
    /// How much of each type of damage a bullet loses per second past its range, from 0 to 1 (the `*DamageDamp` fields).
    pub damage_falloff: AttackDamage,

    /// What the simulation can only follow with a target, or not at all.
    pub ignored: Ignored,
}

impl Default for BulletDefinition {
    /// One bullet that does nothing.
    fn default() -> Self {
        Self {
            row_id: 0,
            name: None,
            attack: None,
            damage_interval: 0.0,
            life: 0.0,
            life_random: 0.0,
            range: 0.0,
            gravity_in_range: 0.0,
            gravity_out_range: 0.0,
            gravity_start_time: 0.0,
            accel_in_range: 0.0,
            accel_out_range: 0.0,
            accel_start_time: 0.0,
            accel_end_time: f32::MAX,
            initial_speed: 0.0,
            max_speed: 0.0,
            min_speed: 0.0,
            external_force: 0.0,
            radius: 0.0,
            radius_max: 0.0,
            spread_time: 0.0,
            homing_rate: 0.0,
            homing_begin_distance: 0.0,
            homing_begin_time: 0.0,
            homing_end_distance: 0.0,
            homing_stop_range: 0.0,
            homing_stop_angle: 0.0,
            homing_offset: 0.0,
            homing_height_offset: 0.0,
            no_lock_target_distance: 0.0,
            volley_count: 1,
            volley_interval: 0.0,
            volley_angle_y: 0.0,
            volley_angle_x: 0.0,
            shots_per_volley: 1,
            shot_angle_y: 0.0,
            shot_angle_x: 0.0,
            batch_interval: 0.0,
            angle_y: 0.0,
            angle_x: 0.0,
            angle_y_random: 0.0,
            angle_x_random: 0.0,
            lock_angle: 0.0,
            leads_target: false,
            chain_children: Vec::new(),
            chain_condition: ChainCondition::ALWAYS,
            chain_delay: 0.0,
            interval_children: Vec::new(),
            interval_min: 0.0,
            interval_max: 0.0,
            interval_wait: 0.0,
            interval_limit: 0,
            howitzer: false,
            howitzer_angle_min: 0.0,
            howitzer_angle_max: 0.0,
            howitzer_speed_min: 0.0,
            howitzer_speed_max: 0.0,
            emit_position: EmitPosition::SOURCE,
            emit_radius: None,
            posture: None,
            child_aimed_from_owner: false,
            child_inherits_speed: false,
            penetrates_map: false,
            penetrates_character: false,
            distance_up_rate: 1.0,
            damage_falloff: AttackDamage::default(),
            ignored: Ignored::NONE,
        }
    }
}

impl BulletDefinition {
    /// The size of a bullet of Dark Souls II, where it is set by the attack.
    const DEFAULT_RADIUS: f32 = 0.2;

    /// `false` for the params whose layouts aren't known yet, where the fields only have placeholder names.
    pub fn is_readable(row: ParamRow) -> bool {
        row.has("initVellocity") || row.has("initialVelocity")
    }

    /// `find_attack` finds an attack by its row ID.
    pub fn of(row: ParamRow, find_attack: impl FnOnce(i32) -> Option<AttackDefinition>) -> Self {
        if row.has("initialVelocity") {
            Self::of_ds2(row)
        } else {
            Self::of_standard(row, find_attack)
        }
    }

    fn of_standard(row: ParamRow, find_attack: impl FnOnce(i32) -> Option<AttackDefinition>) -> Self {
        let float = |field| row.float(0.0, &[field]);
        let percent = |field| row.float(0.0, &[field]) / 100.0;

        let radius = float("hitRadius");
        let radius_max = row.float(-1.0, &["hitRadiusMax"]);
        let homing_rate = float("homingAngle");
        let emit_position = EmitPosition(row.int(0, &["EmittePosType"]));
        let howitzer = row.int(0, &["ballisticCalcType"]) == 1;

        let mut ignored = Ignored::NONE;
        if homing_rate > 0.0 {
            ignored.add(Ignored::HOMING);
        }
        let by_target = [EmitPosition::TARGET, EmitPosition::AROUND_TARGET, EmitPosition::BEHIND_TARGET];
        if by_target.contains(&emit_position) {
            ignored.add(Ignored::EMIT_POSITION);
        }
        if row.flag(&["FollowType"]) {
            ignored.add(Ignored::FOLLOWING);
        }
        if howitzer {
            ignored.add(Ignored::ARC);
        }

        let attack = Some(attack_id(row)).filter(|id| *id > 0);

        Self {
            row_id: row.id(),
            name: row.name().map(Arc::from),
            attack: attack.and_then(find_attack),
            damage_interval: float("dmgHitRecordLifeTime"),
            life: row.float(-1.0, &["life"]),
            life_random: float("lifeRandomRange"),
            range: float("dist"),
            gravity_in_range: float("gravityInRange"),
            gravity_out_range: float("gravityOutRange"),
            gravity_start_time: 0.0,
            accel_in_range: float("accelInRange"),
            accel_out_range: float("accelOutRange"),
            accel_start_time: float("accelTime"),
            accel_end_time: row.float(f32::MAX, &["accelEndTime"]),
            initial_speed: float("initVellocity"),
            max_speed: row.float(f32::MAX, &["maxVellocity"]),
            min_speed: float("minVellocity"),
            external_force: float("externalForce"),
            radius,
            radius_max: if radius_max < 0.0 { radius } else { radius_max },
            spread_time: float("spreadTime"),
            homing_rate,
            homing_begin_distance: float("homingBeginDist"),
            homing_begin_time: float("homingBeginTime"),
            homing_end_distance: 0.0,
            homing_stop_range: row.float(0.0, &["hormingStopRange", "homingStopRange"]),
            homing_stop_angle: 0.0,
            homing_offset: row.float(0.0, &["hormingOffsetRange", "homingOffsetRange"]),
            homing_height_offset: float("targetYOffsetRange"),
            no_lock_target_distance: float("nolockTargetDist"),
            // The whole volley fires in one frame, and again every shootInterval while the emitter lasts
            volley_count: row.int(1, &["numShoot"]).max(1),
            volley_interval: 0.0,
            volley_angle_y: float("shootAngleInterval"),
            volley_angle_x: float("shootAngleXInterval"),
            shots_per_volley: 1,
            shot_angle_y: 0.0,
            shot_angle_x: 0.0,
            batch_interval: float("shootInterval"),
            angle_y: float("shootAngle"),
            angle_x: float("shootAngleXZ"),
            // These are the whole width of the spread, so half of it either way
            angle_y_random: float("shootAngleYMaxRandom") / 2.0,
            angle_x_random: float("shootAngleXMaxRandom") / 2.0,
            lock_angle: row.int(0, &["lockShootLimitAng"]) as f32,
            leads_target: float("predictionShootObserveTime") != 0.0,
            chain_children: row.ids(&["HitBulletID", "hitBulletId"]),
            chain_condition: ChainCondition(row.int(0, &["launchConditionType"])),
            chain_delay: float("expDelay"),
            interval_children: row.ids(&["intervalCreateBulletId"]),
            interval_min: float("intervalCreateTimeMin"),
            interval_max: float("intervalCreateTimeMax"),
            interval_wait: float("intervalCreateWaitTime"),
            interval_limit: row.int(0, &["intervalCreateBulletMax"]),
            howitzer,
            howitzer_angle_min: float("howitzerShootAngleXMin"),
            howitzer_angle_max: float("howitzerShootAngleXMax"),
            howitzer_speed_min: float("howitzerInitMinVelocity"),
            howitzer_speed_max: float("howitzerInitMaxVelocity"),
            emit_position,
            emit_radius: row.has("randomCreateRadius").then(|| float("randomCreateRadius")),
            posture: row.has("sfxPostureType").then(|| ChildPosture(row.int(0, &["sfxPostureType"]))),
            child_aimed_from_owner: row.flag(&["isOwnerOverrideInitAngle"]),
            child_inherits_speed: row.flag(&["isInheritSpeedToChild", "IsInheritSpeedToChild"]),
            penetrates_map: row.flag(&["isPenetrateMap", "IsPenetrateMap"]),
            penetrates_character: row.flag(&["isPenetrateChr", "isPenetrate", "charaPenetrateType"]),
            distance_up_rate: row.float(1.0, &["spBulletDistUpRate"]),
            damage_falloff: AttackDamage {
                physical: percent("damageDamp"),
                magic: row.float(0.0, &["spelDamageDamp", "magicDamageDamp"]) / 100.0,
                fire: percent("fireDamageDamp"),
                lightning: percent("thunderDamageDamp"),
                dark: percent("darkDamageDamp"),
                stamina: percent("staminaDamp"),
            },
            ignored,
        }
    }

    fn of_ds2(row: ParamRow) -> Self {
        let float = |field| row.float(0.0, &[field]);
        // Angles are in degrees everywhere else
        let angle = |field| math::degrees(row.float(0.0, &[field]));

        let children = row.ids(&["childeBulletId", "childeBulletId02", "childeBulletId03"]);
        let (on_impact, on_expiry) = (row.flag(&["isChildeExplosion"]), row.flag(&["isChildeLife"]));
        let chain_condition = match (on_impact, on_expiry) {
            (true, true) => ChainCondition::ALWAYS,
            (true, false) => ChainCondition::IMPACT_ONLY,
            (false, _) => ChainCondition::NO_IMPACT,
        };
        let interval = float("childeInterval");
        let homing_rate = angle("homingAngle");

        Self {
            row_id: row.id(),
            name: row.name().map(Arc::from),
            life: row.float(-1.0, &["bulletLife"]),
            gravity_in_range: float("gravityValue"),
            gravity_out_range: float("gravityValue"),
            gravity_start_time: float("downStartTime"),
            accel_in_range: float("acceleration"),
            accel_out_range: float("acceleration"),
            accel_start_time: float("acceleStartTime"),
            initial_speed: float("initialVelocity"),
            max_speed: row.float(f32::MAX, &["maxSpeed"]),
            external_force: float("externalForce"),
            radius: Self::DEFAULT_RADIUS,
            radius_max: Self::DEFAULT_RADIUS,
            homing_rate,
            homing_begin_time: float("homingStartTime"),
            homing_end_distance: float("homingStopDistance"),
            homing_stop_range: float("homingStopTargetDistance"),
            homing_stop_angle: angle("homingStopAngle"),
            volley_count: row.int(1, &["automaticShootNum"]).max(1),
            volley_interval: float("automaticInterval"),
            volley_angle_y: angle("automaticAngleY"),
            volley_angle_x: angle("automaticAngleXZ"),
            shots_per_volley: row.int(1, &["simultaneouslyNum"]).max(1),
            shot_angle_y: angle("simultaneouslyAngleY"),
            shot_angle_x: angle("simultaneouslyAngleXZ"),
            angle_y: angle("shootAngle"),
            angle_x: angle("shootAngleXZ"),
            chain_condition,
            chain_delay: float("childeDelay"),
            interval_children: if row.flag(&["isChildeContinue"]) { children.clone() } else { Vec::new() },
            interval_min: interval,
            interval_max: interval,
            chain_children: if on_impact || on_expiry { children } else { Vec::new() },
            penetrates_map: row.flag(&["penetrationMap"]),
            penetrates_character: row.flag(&["penetration"]),
            ignored: if homing_rate > 0.0 { Ignored::HOMING } else { Ignored::NONE },
            ..Self::default()
        }
    }
}

/// The attack a bullet row deals, or -1 for none.
pub fn attack_id(row: ParamRow) -> i32 {
    row.int(-1, &["atkId_Bullet", "atkBullet_Id"])
}

/// The effect on a bullet while it flies, or -1 for none.
pub fn flight_effect(row: ParamRow) -> i32 {
    row.int(-1, &["sfxId_Bullet", "bulletSfxId", "sfxIdBullet"])
}

/// The effect a bullet leaves where it hits, or -1 for none.
pub fn hit_effect(row: ParamRow) -> i32 {
    row.int(-1, &["sfxId_Hit", "explosionSfxId", "sfxIdHit"])
}

/// The bullets a bullet row creates, with the field each is in: when it ends (chained) and as it flies (at intervals).
pub fn child_bullets(row: ParamRow) -> Vec<(&'static str, i32)> {
    let fields = [
        "HitBulletID",
        "hitBulletId",
        "intervalCreateBulletId",
        "childeBulletId",
        "childeBulletId02",
        "childeBulletId03",
    ];
    fields.into_iter().map(|field| (field, row.int(0, &[field]))).filter(|(_, id)| *id > 0).collect()
}

/// The bullets in a spell row, which has slots that can also hold attacks and special effects. Each bullet once, with the
/// first slot it is in.
pub fn spell_bullets(row: ParamRow) -> Vec<SpellBullet> {
    /// What `refCategory` has for a bullet.
    const BULLET: i32 = 1;

    let mut bullets: Vec<SpellBullet> = Vec::new();
    let mut add = |id: i32, slot: SpellSlot| {
        if id > 0 && bullets.iter().all(|bullet| bullet.id != id) {
            bullets.push(SpellBullet { id, slot });
        }
    };
    let suffixes = (1..=10).flat_map(|slot| [slot.to_string(), format!("_slot{slot}")]);
    for suffix in std::iter::once(String::new()).chain(suffixes) {
        if row.int(-1, &[&format!("refCategory{suffix}")]) == BULLET {
            let slot = SpellSlot(row.int(0, &[&format!("consumeType{suffix}")]));
            add(row.int(0, &[&format!("refId{suffix}")]), slot);
        }
    }
    add(row.int(0, &["baseSpellBulletId"]), SpellSlot::DEFAULT);
    bullets
}

/// The bullets a spell row casts: its normal slots, or its charged ones. A spell with only one kind casts those either way.
pub fn cast_bullets(spell: ParamRow, charged: bool) -> Vec<i32> {
    let bullets = spell_bullets(spell);
    let of = |slot: SpellSlot| -> Vec<_> { bullets.iter().filter(|b| b.slot == slot).map(|b| b.id).collect() };
    let wanted = of(if charged { SpellSlot::CHARGED } else { SpellSlot::DEFAULT });
    if !wanted.is_empty() {
        return wanted;
    }
    // Without slots of that kind, the normal ones, or failing those every bullet it has
    let normal = of(SpellSlot::DEFAULT);
    if normal.is_empty() {
        bullets.iter().map(|bullet| bullet.id).collect()
    } else {
        normal
    }
}
