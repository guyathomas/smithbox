use std::f32::consts::PI;

use sb_assets::flver::Dummy;
use sb_contract::ProjectType;
use sb_io::numerics::Matrix4x4;
use sb_io::Vector3;
use sb_resources::animation_data::ModelRig;

use super::appearance::{CharacterPart, Hand};
use super::character::Characters;
use super::row::FieldRow;

/// Where a row of `WepAbsorpPosParam` can put a weapon: in one hand, in both, or at the body.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum WeaponLocation {
    Right,
    Left,
    RightBoth,
    LeftBoth,
    RightHang,
    LeftHang,
}

impl WeaponLocation {
    pub const ALL: [Self; 6] =
        [Self::Right, Self::Left, Self::RightBoth, Self::LeftBoth, Self::RightHang, Self::LeftHang];

    const fn field(self) -> &'static str {
        match self {
            Self::Right => "right_0",
            Self::Left => "left_0",
            Self::RightBoth => "both_0",
            Self::LeftBoth => "leftBoth_0",
            Self::RightHang => "rightHang_0",
            Self::LeftHang => "leftHang_0",
        }
    }
}

/// How a weapon is held.
#[derive(Debug, Clone, PartialEq)]
pub struct Attachment {
    /// The bone of the character that it follows.
    pub node: String,
    /// The transform to the space of the bone.
    pub offset: Matrix4x4,
}

impl Characters<'_> {
    /// How a weapon is held in its hand. `None` for what is worn.
    pub fn attachment(&self, part: &CharacterPart) -> Option<Attachment> {
        let hand = part.hand?;
        let location = match hand {
            Hand::Right => WeaponLocation::Right,
            Hand::Left => WeaponLocation::Left,
        };
        Some(self.placement(part, location).unwrap_or_else(|| Attachment {
            node: hand.node().to_owned(),
            offset: grip(&self.body().rig, hand.node()),
        }))
    }

    /// Where a weapon goes that an animation moves to a place. `None` if its row doesn't say, as in the older games, if it is bound to
    /// the skeleton, or if the body has no such dummy poly.
    pub fn placement(&self, part: &CharacterPart, location: WeaponLocation) -> Option<Attachment> {
        let row = self.absorption(part)?;
        if row.int("isSkeletonBind") != 0 || !row.has(location.field()) {
            return None;
        }
        self.placement_at_dummy(row.int(location.field()))
    }

    /// Where a weapon goes that sits on a dummy poly of the body, as events of Sekiro say. `None` if the body has no such one.
    pub fn placement_at_dummy(&self, dummy: i32) -> Option<Attachment> {
        let body = self.body();
        let dummy = body.dummies.iter().find(|other| i32::from(other.reference_id) == dummy)?;
        let index = if dummy.attach_bone_index >= 0 { dummy.attach_bone_index } else { dummy.parent_bone_index };
        let node = body.rig.nodes().get(usize::try_from(index).ok()?)?;
        if dummy.forward == Vector3::ZERO {
            return None;
        }
        let from_model = node.reference_world.invert()?;
        let mut world = dummy_world(dummy, &body.rig);
        // Weapons point down -Y, and this has blades go the way the thumb does. Armored Core has it its own way
        if self.game() != ProjectType::AC6 {
            world = Matrix4x4::from_rotation_y(PI) * world;
        }
        Some(Attachment { node: node.name.clone(), offset: world * from_model })
    }

    /// `wepInvisibleType_0` of a weapon's `WepAbsorpPosParam` row, which events compare theirs with.
    pub fn invisible_type(&self, part: &CharacterPart) -> Option<i32> {
        self.absorption(part).filter(|row| row.has("wepInvisibleType_0")).map(|row| row.int("wepInvisibleType_0"))
    }

    fn absorption(&self, part: &CharacterPart) -> Option<FieldRow<'_>> {
        let weapon = self.row("EquipParamWeapon", part.weapon?)?;
        self.row("WepAbsorpPosParam", weapon.has("absorpParamId").then(|| weapon.int("absorpParamId"))?)
    }
}

fn dummy_world(dummy: &Dummy, rig: &ModelRig) -> Matrix4x4 {
    let has_up = dummy.use_upward_vector && dummy.upward != Vector3::ZERO;
    let up = if has_up { dummy.upward.normalize() } else { Vector3::UNIT_Y };
    let local = create_world(dummy.position, dummy.forward.normalize(), up);
    match usize::try_from(dummy.parent_bone_index).ok().and_then(|index| rig.nodes().get(index)) {
        Some(parent) => local * parent.reference_world,
        None => local,
    }
}

/// `Matrix4x4.CreateWorld`
fn create_world(position: Vector3, forward: Vector3, up: Vector3) -> Matrix4x4 {
    let z = (-forward).normalize();
    let x = up.cross(z).normalize();
    let y = z.cross(x);
    Matrix4x4::from_rows([x.extend(0.0), y.extend(0.0), z.extend(0.0), position.extend(1.0)])
}

/// For when nothing says how a weapon is held. It points down -Y from its grip, and the front of the character is -Z. The bones of
/// the hands face another way in some games. Turned around the forearm, a blade goes the other way and a shield has its plate
/// outside.
fn grip(rig: &ModelRig, node: &str) -> Matrix4x4 {
    let node = rig.find_node(node).map(|index| &rig.nodes()[index]);
    match node {
        Some(node) if Vector3::UNIT_Y.transform_normal(&node.reference_world).z < 0.0 => Matrix4x4::from_rotation_x(PI),
        _ => Matrix4x4::IDENTITY,
    }
}
