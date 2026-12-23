use super::classes::{count, stored_count, write_list};
use super::{Class, ClassTable, Evaluatable, Param, StreamFormat};
use sb_io::{Reader, Result, Writer};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct FxEffect {
    /// 5 in DS2, 3 or 4 in DES.
    pub class_version: Option<i32>,
    pub id: i32,
    pub param_list1: ParamList,
    pub param_list2: ParamList,
    pub state_map: StateMap,
    pub resource_set: ResourceSet,
    /// DES only: the effect is a list of complete effects with its ID. The other fields aren't used then.
    pub variants: Option<Vec<Variant>>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Variant {
    /// Unknown; usually 1.
    pub unk00: i16,
    /// Differs per variant but repeats across related effects. Perhaps a hash.
    pub hash: u32,
    pub effect: FxEffect,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct ParamList {
    /// 2 in DS2, 1 or 2 in DES.
    pub class_version: Option<i32>,
    /// Unknown. Version 1 doesn't have it.
    pub unk04: i32,
    pub params: Vec<Param>,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct StateMap {
    pub class_version: Option<i32>,
    pub states: Vec<State>,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct State {
    pub class_version: Option<i32>,
    pub actions: Vec<Action>,
    pub triggers: Vec<Trigger>,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Action {
    pub class_version: Option<i32>,
    pub id: i32,
    pub param_list: ParamList,
}

/// Goes to another state when a condition is met.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Trigger {
    pub class_version: Option<i32>,
    pub state_index: i32,
    pub evaluator: Evaluatable,
}

/// The IDs of the files the effect uses.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ResourceSet {
    pub class_version: Option<i32>,
    pub vector1: Vec<i32>,
    pub vector2: Vec<i32>,
    pub vector3: Vec<i32>,
    pub vector4: Vec<i32>,
    pub vector5: Vec<i32>,
}

impl FxEffect {
    pub(super) fn read(br: &mut Reader, classes: &mut ClassTable) -> Result<Self> {
        classes.read_object(br, Class::Effect, |br, classes, version| {
            let mut effect = Self { class_version: Some(version), ..Self::default() };
            if classes.format() == StreamFormat::DES && br.get_i32(br.position())? == 1 {
                br.assert_i32(&[1])?;
                effect.id = br.read_i32()?;
                br.assert_i32(&[0])?;
                br.assert_i16(&[classes.number(Class::Vector)])?;
                effect.variants = Some(classes.read_list(br, |br, classes| {
                    Ok(Variant {
                        unk00: br.read_i16()?,
                        hash: br.read_u32()?,
                        effect: classes.nested(|classes| Self::read(br, classes))?,
                    })
                })?);
                return Ok(effect);
            }
            Self::read_plain(br, classes, version)
        })
    }

    /// Apart from the rest, so that nested effects use less of the stack.
    #[inline(never)]
    fn read_plain(br: &mut Reader, classes: &mut ClassTable, version: i32) -> Result<Self> {
        let mut effect = Self { class_version: Some(version), ..Self::default() };
        br.assert_i32(&[0])?;
        effect.id = br.read_i32()?;
        br.assert_i32(&[0])?;
        br.assert_i32(&[0])?;
        br.assert_i32(&[2])?;
        br.assert_i16(&[0])?;
        // Probably an empty vector, whose class is always the second one
        br.assert_i16(&[2])?;
        br.assert_i32(&[0])?;

        effect.param_list1 = ParamList::read(br, classes)?;
        effect.param_list2 = ParamList::read(br, classes)?;
        effect.state_map = StateMap::read(br, classes)?;
        effect.resource_set = ResourceSet::read(br, classes)?;
        if version >= 4 {
            br.assert_u8(&[0])?;
        }
        Ok(effect)
    }

    pub(super) fn add_classes(&self, classes: &mut ClassTable) -> Result<()> {
        classes.add(Class::Effect);
        classes.add(Class::Vector);
        if let Some(variants) = &self.variants {
            return variants.iter().try_for_each(|v| classes.nested(|classes| v.effect.add_classes(classes)));
        }
        self.param_list1.add_classes(classes)?;
        self.param_list2.add_classes(classes)?;
        self.state_map.add_classes(classes)?;
        self.resource_set.add_classes(classes);
        Ok(())
    }

    pub(super) fn write(&self, bw: &mut Writer, classes: &ClassTable) -> Result<()> {
        classes.write_object(bw, Class::Effect, self.class_version, |bw, version| {
            if let Some(variants) = &self.variants {
                bw.write_i32(1);
                bw.write_i32(self.id);
                bw.write_i32(0);
                bw.write_i16(classes.number(Class::Vector));
                return write_list(bw, variants, |bw, variant| {
                    bw.write_i16(variant.unk00);
                    bw.write_u32(variant.hash);
                    variant.effect.write(bw, classes)
                });
            }

            bw.write_i32(0);
            bw.write_i32(self.id);
            bw.write_i32(0);
            bw.write_i32(0);
            bw.write_i32(2);
            bw.write_i16(0);
            bw.write_i16(2);
            bw.write_i32(0);

            self.param_list1.write(bw, classes)?;
            self.param_list2.write(bw, classes)?;
            self.state_map.write(bw, classes)?;
            self.resource_set.write(bw, classes)?;
            if version >= 4 {
                bw.write_u8(0);
            }
            Ok(())
        })
    }
}

impl Default for Variant {
    fn default() -> Self {
        Self { unk00: 1, hash: 0, effect: FxEffect::default() }
    }
}

impl ParamList {
    pub fn new(params: Vec<Param>) -> Self {
        Self { params, ..Self::default() }
    }

    pub(super) fn read(br: &mut Reader, classes: &mut ClassTable) -> Result<Self> {
        classes.read_object(br, Class::ParamList, |br, classes, version| {
            let param_count = count(br.read_i32()?)?;
            let unk04 = if version >= 2 { br.read_i32()? } else { 0 };
            let params = classes.read_items(br, param_count, Param::read)?;
            Ok(Self { class_version: Some(version), unk04, params })
        })
    }

    pub(super) fn add_classes(&self, classes: &mut ClassTable) -> Result<()> {
        classes.add(Class::ParamList);
        self.params.iter().try_for_each(|p| p.add_classes(classes))
    }

    pub(super) fn write(&self, bw: &mut Writer, classes: &ClassTable) -> Result<()> {
        classes.write_object(bw, Class::ParamList, self.class_version, |bw, version| {
            bw.write_i32(stored_count(self.params.len())?);
            if version >= 2 {
                bw.write_i32(self.unk04);
            }
            self.params.iter().try_for_each(|p| p.write(bw, classes))
        })
    }
}

impl StateMap {
    fn read(br: &mut Reader, classes: &mut ClassTable) -> Result<Self> {
        classes.read_object(br, Class::StateMap, |br, classes, version| {
            Ok(Self { class_version: Some(version), states: classes.read_list(br, State::read)? })
        })
    }

    fn add_classes(&self, classes: &mut ClassTable) -> Result<()> {
        classes.add(Class::StateMap);
        self.states.iter().try_for_each(|s| s.add_classes(classes))
    }

    fn write(&self, bw: &mut Writer, classes: &ClassTable) -> Result<()> {
        classes.write_object(bw, Class::StateMap, self.class_version, |bw, _| {
            write_list(bw, &self.states, |bw, state| state.write(bw, classes))
        })
    }
}

impl State {
    fn read(br: &mut Reader, classes: &mut ClassTable) -> Result<Self> {
        classes.read_object(br, Class::State, |br, classes, version| {
            let action_count = count(br.read_i32()?)?;
            let trigger_count = count(br.read_i32()?)?;
            Ok(Self {
                class_version: Some(version),
                actions: classes.read_items(br, action_count, Action::read)?,
                triggers: classes.read_items(br, trigger_count, Trigger::read)?,
            })
        })
    }

    fn add_classes(&self, classes: &mut ClassTable) -> Result<()> {
        classes.add(Class::State);
        self.actions.iter().try_for_each(|a| a.add_classes(classes))?;
        self.triggers.iter().try_for_each(|t| t.add_classes(classes))
    }

    fn write(&self, bw: &mut Writer, classes: &ClassTable) -> Result<()> {
        classes.write_object(bw, Class::State, self.class_version, |bw, _| {
            bw.write_i32(stored_count(self.actions.len())?);
            bw.write_i32(stored_count(self.triggers.len())?);
            self.actions.iter().try_for_each(|a| a.write(bw, classes))?;
            self.triggers.iter().try_for_each(|t| t.write(bw, classes))
        })
    }
}

impl Action {
    pub fn new(id: i32, params: Vec<Param>) -> Self {
        Self { class_version: None, id, param_list: ParamList::new(params) }
    }

    fn read(br: &mut Reader, classes: &mut ClassTable) -> Result<Self> {
        classes.read_object(br, Class::Action, |br, classes, version| {
            Ok(Self { class_version: Some(version), id: br.read_i32()?, param_list: ParamList::read(br, classes)? })
        })
    }

    fn add_classes(&self, classes: &mut ClassTable) -> Result<()> {
        classes.add(Class::Action);
        self.param_list.add_classes(classes)
    }

    fn write(&self, bw: &mut Writer, classes: &ClassTable) -> Result<()> {
        classes.write_object(bw, Class::Action, self.class_version, |bw, _| {
            bw.write_i32(self.id);
            self.param_list.write(bw, classes)
        })
    }
}

impl Trigger {
    pub fn new(state_index: i32, evaluator: impl Into<Evaluatable>) -> Self {
        Self { class_version: None, state_index, evaluator: evaluator.into() }
    }

    fn read(br: &mut Reader, classes: &mut ClassTable) -> Result<Self> {
        classes.read_object(br, Class::Trigger, |br, classes, version| {
            Ok(Self {
                class_version: Some(version),
                state_index: br.read_i32()?,
                evaluator: Evaluatable::read(br, classes)?,
            })
        })
    }

    fn add_classes(&self, classes: &mut ClassTable) -> Result<()> {
        classes.add(Class::Trigger);
        self.evaluator.add_classes(classes)
    }

    fn write(&self, bw: &mut Writer, classes: &ClassTable) -> Result<()> {
        classes.write_object(bw, Class::Trigger, self.class_version, |bw, _| {
            bw.write_i32(self.state_index);
            self.evaluator.write(bw, classes)
        })
    }
}

impl ResourceSet {
    fn read(br: &mut Reader, classes: &mut ClassTable) -> Result<Self> {
        classes.read_object(br, Class::ResourceSet, |br, classes, version| {
            Ok(Self {
                class_version: Some(version),
                vector1: classes.read_vector(br)?,
                vector2: classes.read_vector(br)?,
                vector3: classes.read_vector(br)?,
                vector4: classes.read_vector(br)?,
                vector5: classes.read_vector(br)?,
            })
        })
    }

    fn add_classes(&self, classes: &mut ClassTable) {
        classes.add(Class::ResourceSet);
        classes.add(Class::Vector);
    }

    fn write(&self, bw: &mut Writer, classes: &ClassTable) -> Result<()> {
        classes.write_object(bw, Class::ResourceSet, self.class_version, |bw, _| {
            for vector in [&self.vector1, &self.vector2, &self.vector3, &self.vector4, &self.vector5] {
                classes.write_vector(bw, vector)?;
            }
            Ok(())
        })
    }
}
