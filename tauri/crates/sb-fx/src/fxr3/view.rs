use super::{
    conversions, FxrAction, FxrActionDef, FxrActionLayout, FxrConversion, FxrCurve, FxrFieldSlot, FxrFieldType,
    FxrGame, FxrPropDef, FxrProperty, FxrPropertyFunction, FxrSchema, FxrValueType,
};
use sb_io::{Error, Result};
use serde::Serialize;
use std::borrow::{Borrow, BorrowMut};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub enum FxrValueKind {
    None,
    Field,
    Property,
    Section10,
}

/// An action's values by the names the schema has for them. Made with a `&FxrAction` to read them, or a
/// `&mut FxrAction` to change them.
///
/// Lists can end early: the values after them are the schema's defaults, which are filled in up to one that is set.
/// Values are as stored, except where it says that they are as shown.
#[derive(Debug, Clone)]
pub struct FxrActionView<'s, A> {
    schema: &'s FxrSchema,
    game: FxrGame,
    known: Option<(&'s FxrActionDef, &'s FxrActionLayout)>,
    /// How the bounds of a ComponentHermite curve are found when it is changed: as in the
    /// [file](super::Fxr::component_bounds_from_last).
    pub component_bounds_from_last: bool,
    pub action: A,
}

impl<'s, A: Borrow<FxrAction>> FxrActionView<'s, A> {
    pub fn new(schema: &'s FxrSchema, action: A, game: FxrGame) -> Self {
        let known = schema.layout(action.borrow().r#type.into(), game);
        Self { schema, game, known, component_bounds_from_last: true, action }
    }

    /// None if the schema doesn't have the action in this game.
    pub fn layout(&self) -> Option<&'s FxrActionLayout> {
        self.known.map(|(_, layout)| layout)
    }

    pub fn definition(&self) -> Option<&'s FxrActionDef> {
        self.known.map(|(action, _)| action)
    }

    /// Whether the names can be used. Otherwise the action has to be shown as raw words.
    pub fn is_typed(&self) -> bool {
        self.layout().is_some_and(|layout| layout.fits(self.action.borrow()))
    }

    /// The names of both lists of fields, both of properties, and the section 10 lists.
    pub fn names(&self) -> impl Iterator<Item = &'s str> {
        self.layout().into_iter().flat_map(|layout| {
            let fields = layout.fields1.iter().chain(&layout.fields2).map(|slot| &slot.name);
            fields.chain(&layout.properties1).chain(&layout.properties2).chain(&layout.section10s).map(String::as_str)
        })
    }

    pub fn describe(&self, name: &str) -> Option<&'s FxrPropDef> {
        self.definition()?.prop(name)
    }

    pub fn kind_of(&self, name: &str) -> FxrValueKind {
        if self.find_field(name).is_some() {
            FxrValueKind::Field
        } else if self.find_property(name).is_some() {
            FxrValueKind::Property
        } else if self.find_section10(name).is_some() {
            FxrValueKind::Section10
        } else {
            FxrValueKind::None
        }
    }

    /// Whether the action has the value, rather than the schema's default.
    pub fn is_stored(&self, name: &str) -> bool {
        let action = self.action.borrow();
        if let Some((is_second, slot)) = self.find_field(name) {
            slot.word + slot.words() + self.skip(is_second) <= self.words(is_second).len()
        } else if let Some((is_second, index)) = self.find_property(name) {
            index < properties(action, is_second).len()
        } else {
            self.find_section10(name).is_some_and(|index| index < action.section10s.len())
        }
    }

    /// A field, and whether it is in the second list.
    pub fn find_field(&self, name: &str) -> Option<(bool, &'s FxrFieldSlot)> {
        let layout = self.layout()?;
        let find = |slots: &'s [FxrFieldSlot]| slots.iter().find(|slot| slot.name == name);
        find(&layout.fields1).map(|slot| (false, slot)).or_else(|| find(&layout.fields2).map(|slot| (true, slot)))
    }

    fn find_property(&self, name: &str) -> Option<(bool, usize)> {
        let layout = self.layout()?;
        let find = |names: &[String]| names.iter().position(|n| n == name);
        find(&layout.properties1).map(|i| (false, i)).or_else(|| find(&layout.properties2).map(|i| (true, i)))
    }

    fn find_section10(&self, name: &str) -> Option<usize> {
        self.layout()?.section10s.iter().position(|n| n == name)
    }

    fn not_a(&self, what: &str, name: &str) -> Error {
        let action = self.definition().map_or(self.action.borrow().r#type.to_string(), |def| def.name.clone());
        Error::invalid_operation(format!("'{name}' is not a {what} of {action} in {}", self.game.name()))
    }

    fn field(&self, name: &str) -> Result<(bool, &'s FxrFieldSlot)> {
        self.find_field(name).ok_or_else(|| self.not_a("field", name))
    }

    fn words(&self, is_second: bool) -> &[u32] {
        let action = self.action.borrow();
        if is_second {
            &action.fields2
        } else {
            &action.fields1
        }
    }

    fn skip(&self, is_second: bool) -> usize {
        self.layout().filter(|_| is_second).map_or(0, |layout| layout.fields2_skip(self.action.borrow()))
    }

    // ---- Fields ----

    pub fn get_words(&self, name: &str) -> Result<Vec<u32>> {
        let (is_second, slot) = self.field(name)?;
        let words = self.words(is_second);
        let start = slot.word + self.skip(is_second);
        let default = |i| self.schema.default_word(self.describe(name), slot.r#type, i);
        Ok((0..slot.words()).map(|i| words.get(start + i).copied().unwrap_or_else(|| default(i))).collect())
    }

    fn get_word(&self, name: &str) -> Result<u32> {
        Ok(self.get_words(name)?.first().copied().unwrap_or(0))
    }

    pub fn get_int(&self, name: &str) -> Result<i32> {
        Ok(self.get_word(name)? as i32)
    }

    pub fn get_float(&self, name: &str) -> Result<f32> {
        Ok(f32::from_bits(self.get_word(name)?))
    }

    pub fn get_bool(&self, name: &str) -> Result<bool> {
        Ok(self.get_word(name)? != 0)
    }

    pub fn get_vector(&self, name: &str) -> Result<Vec<f32>> {
        Ok(self.get_words(name)?.into_iter().map(f32::from_bits).collect())
    }

    /// The conversions between a value as stored and as shown. Most have none.
    pub fn conversions_of(&self, name: &str) -> Vec<&'static FxrConversion> {
        self.definition().map_or(Vec::new(), |action| FxrConversion::of(&action.name, name, self.game))
    }

    /// A field as shown. A bool is 0 or 1.
    pub fn get_value(&self, name: &str) -> Result<Vec<f64>> {
        let (_, slot) = self.field(name)?;
        let convert = |word: u32| match slot.r#type {
            FxrFieldType::Int => f64::from(word as i32),
            FxrFieldType::Bool => f64::from(word != 0),
            _ => f64::from(f32::from_bits(word)),
        };
        let mut values: Vec<f64> = self.get_words(name)?.into_iter().map(convert).collect();
        conversions::to_display(&self.conversions_of(name), &mut values);
        Ok(values)
    }

    // ---- Properties ----

    /// None if the action's list ends before it.
    pub fn get_property(&self, name: &str) -> Result<Option<&FxrProperty>> {
        let (is_second, index) = self.find_property(name).ok_or_else(|| self.not_a("property", name))?;
        Ok(properties(self.action.borrow(), is_second).get(index))
    }

    /// A property with the schema's default value.
    pub fn default_property(&self, name: &str) -> FxrProperty {
        let def = self.describe(name);
        let components = def.map_or(1, |def| def.components).clamp(1, 4) as usize;
        let words: Vec<u32> = (0..components).map(|i| self.schema.default_word(def, FxrFieldType::Float, i)).collect();
        FxrProperty::constant(&words, self.game)
    }

    fn decode(&self, property: &FxrProperty) -> Result<FxrCurve> {
        let mut curve = FxrCurve::decode(property)?;
        curve.component_bounds_from_last = self.component_bounds_from_last;
        Ok(curve)
    }

    /// A property's curve as shown.
    pub fn get_curve(&self, name: &str) -> Result<FxrCurve> {
        let mut curve = match self.get_property(name)? {
            Some(property) => self.decode(property)?,
            None => self.decode(&self.default_property(name))?,
        };
        let conversions = self.conversions_of(name);
        for i in 0..curve.components() {
            let factor = conversions::curve_factor(&conversions, i);
            if factor != 1.0 {
                curve.scale_component(i, factor);
            }
        }
        Ok(curve)
    }

    // ---- Section 10 ----

    /// None if the action has fewer lists.
    pub fn get_section10(&self, name: &str) -> Result<Option<&Vec<i32>>> {
        let index = self.find_section10(name).ok_or_else(|| self.not_a("section 10 list", name))?;
        Ok(self.action.borrow().section10s.get(index))
    }
}

impl<A: BorrowMut<FxrAction>> FxrActionView<'_, A> {
    /// Fails if there aren't as many words as the field has.
    pub fn set_words(&mut self, name: &str, value: &[u32]) -> Result<()> {
        let (is_second, slot) = self.field(name)?;
        if value.len() != slot.words() {
            return Err(Error::invalid_operation(format!(
                "'{name}' takes {} words, not {}",
                slot.words(),
                value.len()
            )));
        }
        let start = self.skip(is_second) + slot.word;
        self.pad_fields(is_second, start + value.len());
        let action = self.action.borrow_mut();
        let words = if is_second { &mut action.fields2 } else { &mut action.fields1 };
        if let Some(words) = words.get_mut(start..start + value.len()) {
            words.copy_from_slice(value);
        }
        Ok(())
    }

    /// Fills in defaults up to a count of words.
    fn pad_fields(&mut self, is_second: bool, count: usize) {
        let Some((def, layout)) = self.known else { return };
        let skip = self.skip(is_second);
        let action = self.action.borrow_mut();
        let (words, slots) =
            if is_second { (&mut action.fields2, &layout.fields2) } else { (&mut action.fields1, &layout.fields1) };
        for slot in slots {
            let prop = def.prop(&slot.name);
            for i in 0..slot.words() {
                let index = skip + slot.word + i;
                if index >= words.len() && index < count {
                    words.push(self.schema.default_word(prop, slot.r#type, i));
                }
            }
        }
    }

    pub fn set_int(&mut self, name: &str, value: i32) -> Result<()> {
        self.set_words(name, &[value as u32])
    }

    pub fn set_float(&mut self, name: &str, value: f32) -> Result<()> {
        self.set_words(name, &[value.to_bits()])
    }

    pub fn set_bool(&mut self, name: &str, value: bool) -> Result<()> {
        self.set_words(name, &[value.into()])
    }

    pub fn set_vector(&mut self, name: &str, value: &[f32]) -> Result<()> {
        let words: Vec<u32> = value.iter().map(|v| v.to_bits()).collect();
        self.set_words(name, &words)
    }

    /// Sets a field from what is shown. Ints and bools are rounded.
    pub fn set_value(&mut self, name: &str, shown: &[f64]) -> Result<()> {
        let (_, slot) = self.field(name)?;
        let mut values = shown.to_vec();
        conversions::from_display(&self.conversions_of(name), &mut values);
        let convert = |value: f64| match slot.r#type {
            FxrFieldType::Int => value.round_ties_even() as i32 as u32,
            FxrFieldType::Bool => u32::from(value.round_ties_even() != 0.0),
            _ => (value as f32).to_bits(),
        };
        let words: Vec<u32> = values.into_iter().map(convert).collect();
        self.set_words(name, &words)
    }

    pub fn set_property(&mut self, name: &str, value: FxrProperty) -> Result<()> {
        *self.property_mut(name)? = value;
        Ok(())
    }

    /// The property, after adding it and those before it with defaults if the list ends early.
    pub fn property_mut(&mut self, name: &str) -> Result<&mut FxrProperty> {
        let not_a_property = self.not_a("property", name);
        let Some((is_second, index, layout)) =
            self.find_property(name).zip(self.layout()).map(|((is_second, index), layout)| (is_second, index, layout))
        else {
            return Err(not_a_property);
        };
        let names = if is_second { &layout.properties2 } else { &layout.properties1 };
        let stored = properties(self.action.borrow(), is_second).len();
        let missing: Vec<FxrProperty> =
            names.iter().take(index + 1).skip(stored).map(|name| self.default_property(name)).collect();
        let action = self.action.borrow_mut();
        let list = if is_second { &mut action.properties2 } else { &mut action.properties1 };
        list.extend(missing);
        list.get_mut(index).ok_or(not_a_property)
    }

    /// Stores a curve as shown in a property, which keeps its modifiers. Values that are still what
    /// [`get_curve`](Self::get_curve) gives keep what is stored, as they could change by rounding.
    ///
    /// Bounds are only recomputed if the curve is changed, unless it is said to: those of Bezier can't be found out.
    pub fn set_curve(&mut self, name: &str, shown: &FxrCurve, recompute_bounds: Option<bool>) -> Result<()> {
        self.property_mut(name)?;
        let old_shown = self.get_curve(name)?;
        let old = match self.get_property(name)? {
            Some(property) => self.decode(property)?,
            None => return Err(self.not_a("property", name)),
        };
        let conversions = self.conversions_of(name);
        let mut curve = shown.clone();
        for i in 0..curve.components() {
            let factor = conversions::curve_factor(&conversions, i);
            if factor != 1.0 {
                curve.scale_component(i, 1.0 / factor);
                keep_unchanged(&mut curve, shown, &old, &old_shown, i);
            }
        }
        curve.component_bounds_from_last = self.component_bounds_from_last;
        let recompute_bounds = recompute_bounds.unwrap_or_else(|| !curve.same_shape(&old));

        let game = self.game;
        let property = self.property_mut(name)?;
        // AC6 has both kinds of files
        let packs_type = game.packs_type() || game == FxrGame::Ac6 && property.type_enum_b != 0;
        curve.encode_into(property, recompute_bounds)?;
        property.type_enum_b = if packs_type { property.pack_type_enum_b() } else { 0 };
        Ok(())
    }

    /// Adds empty lists before it if there are too few.
    pub fn set_section10(&mut self, name: &str, values: Vec<i32>) -> Result<()> {
        let index = self.find_section10(name).ok_or_else(|| self.not_a("section 10 list", name))?;
        let lists = &mut self.action.borrow_mut().section10s;
        if lists.len() <= index {
            lists.resize(index + 1, Vec::new());
        }
        lists[index] = values;
        Ok(())
    }
}

impl FxrProperty {
    /// A property with a value for each component, 1 to 4 of them, as the game's files have it: Zero or One if it can be.
    pub fn constant(words: &[u32], game: FxrGame) -> Self {
        let is_all = |value: f32| words.iter().all(|&word| word == value.to_bits());
        let function = if is_all(0.0) {
            FxrPropertyFunction::Zero
        } else if is_all(1.0) {
            FxrPropertyFunction::One
        } else {
            FxrPropertyFunction::Constant
        };
        let mut property = Self {
            value_type: FxrValueType::from_bits(words.len().wrapping_sub(1) as u16),
            function,
            ..Self::default()
        };
        if function == FxrPropertyFunction::Constant {
            property.fields = words.to_vec();
        }
        if game.packs_type() {
            property.type_enum_b = property.pack_type_enum_b();
        }
        property
    }
}

fn properties(action: &FxrAction, is_second: bool) -> &[FxrProperty] {
    if is_second {
        &action.properties2
    } else {
        &action.properties1
    }
}

/// Puts back the stored values of a component where what is shown is what was shown before.
fn keep_unchanged(curve: &mut FxrCurve, shown: &FxrCurve, old: &FxrCurve, old_shown: &FxrCurve, component: usize) {
    if curve.function != old.function || curve.value_type != old.value_type {
        return;
    }
    let (shown, old, old_shown) = (parts(shown, component), parts(old, component), parts(old_shown, component));
    let mut values = Vec::new();
    values.extend([&mut curve.constant, &mut curve.min, &mut curve.max].map(|list| part_mut(list.as_mut(), component)));
    let (keyframes, i) = if curve.function == FxrPropertyFunction::ComponentHermite {
        (curve.component_keyframes.as_mut().and_then(|lists| lists.get_mut(component)), 0)
    } else {
        (Some(&mut curve.keyframes), component)
    };
    for keyframe in keyframes.into_iter().flatten() {
        let lists = [Some(&mut keyframe.value), keyframe.r#in.as_mut(), keyframe.out.as_mut()];
        values.extend(lists.map(|list| part_mut(list, i)));
    }
    if values.len() != old.len() {
        // Keyframes were added or removed
        values.truncate(3);
    }
    for (i, value) in values.into_iter().enumerate() {
        if let (Some(value), Some(shown), Some(old), Some(old_shown)) = (value, shown[i], old[i], old_shown[i]) {
            if shown == old_shown {
                *value = old;
            }
        }
    }
}

fn part_mut(list: Option<&mut Vec<f32>>, index: usize) -> Option<&mut f32> {
    list?.get_mut(index)
}

/// All values of a component: the constant and the bounds, then three for each keyframe.
fn parts(curve: &FxrCurve, component: usize) -> Vec<Option<f32>> {
    let part = |list: Option<&Vec<f32>>, i: usize| list?.get(i).copied();
    let mut parts: Vec<_> =
        [&curve.constant, &curve.min, &curve.max].map(|list| part(list.as_ref(), component)).to_vec();
    let (keyframes, i) = if curve.function == FxrPropertyFunction::ComponentHermite {
        (curve.component_keyframes.as_ref().and_then(|lists| lists.get(component)), 0)
    } else {
        (Some(&curve.keyframes), component)
    };
    for keyframe in keyframes.into_iter().flatten() {
        parts.extend([Some(&keyframe.value), keyframe.r#in.as_ref(), keyframe.out.as_ref()].map(|list| part(list, i)));
    }
    parts
}
