//! The values of an action: those its layout names, or without one that fits, the raw words, properties and lists.

use super::{no_such_item, FxrEffect};
use crate::fx_model::effect::no_such_value;
use crate::fx_model::{curves, modifiers};
use crate::fx_model::{FxContent, FxCurveContent, FxEnumMember, FxValue, FxValueKind, ItemId, ValuePath};
use sb_fx::fxr3::{
    curve_factor, FxrAction, FxrActionView, FxrCurve, FxrFieldType, FxrGame, FxrModifier, FxrPropDef, FxrProperty,
    FxrSchema, FxrValueKind,
};
use sb_io::{Error, Result};
use std::borrow::{Borrow, BorrowMut};
use std::fmt;
use std::ops::{Deref, DerefMut};
use std::sync::Arc;

/// An action with what is needed to know its values.
pub(super) struct View<'s, A> {
    view: FxrActionView<'s, A>,
    schema: &'s FxrSchema,
    game: FxrGame,
}

impl<'s, A> Deref for View<'s, A> {
    type Target = FxrActionView<'s, A>;

    fn deref(&self) -> &Self::Target {
        &self.view
    }
}

impl<A> DerefMut for View<'_, A> {
    fn deref_mut(&mut self) -> &mut Self::Target {
        &mut self.view
    }
}

/// Where an action has a value.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum ValuePlace<'s> {
    Named(&'s str),
    Fields1(usize),
    Fields2(usize),
    Properties1(usize),
    Properties2(usize),
    Section10(usize),
}

/// The value's name.
impl fmt::Display for ValuePlace<'_> {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        match self {
            Self::Named(name) => f.write_str(name),
            Self::Fields1(i) => write!(f, "fields1[{i}]"),
            Self::Fields2(i) => write!(f, "fields2[{i}]"),
            Self::Properties1(i) => write!(f, "properties1[{i}]"),
            Self::Properties2(i) => write!(f, "properties2[{i}]"),
            Self::Section10(i) => write!(f, "section10s[{i}]"),
        }
    }
}

impl FxrEffect {
    pub(super) fn describe_values(&self, action: &FxrAction) -> Vec<FxValue> {
        let view = self.view(action);
        view.places().map(|place| view.describe_value(place)).collect()
    }

    pub(super) fn describe_value(&self, action: &FxrAction, index: usize) -> Option<FxValue> {
        let view = self.view(action);
        let place = view.places().nth(index)?;
        Some(view.describe_value(place))
    }

    /// What varies a curve. None for one that the file doesn't have, or that isn't one.
    pub fn modifiers(&self, action: ItemId, path: ValuePath) -> Vec<Arc<FxrModifier>> {
        let action = self.action(action).filter(|_| path.inner == 0);
        let find = |action| {
            let view = self.view(action);
            let place = view.places().nth(path.index)?;
            Some(view.property(&place)?.modifiers.clone())
        };
        action.and_then(find).unwrap_or_default()
    }

    /// Changes an action through one of its values. The action stays as it is if that fails.
    pub(super) fn edit_value(
        &mut self,
        action: ItemId,
        path: ValuePath,
        change: impl FnOnce(&mut View<&mut FxrAction>, ValuePlace) -> Result<()>,
    ) -> Result<()> {
        if path.inner != 0 {
            return Err(no_such_value());
        }
        let (schema, game) = (Arc::clone(&self.schema), self.game);
        let bounds_from_last = self.fxr.component_bounds_from_last;
        let action = self.action_mut(action).ok_or_else(no_such_item)?;
        let before = action.clone();
        let mut view = View::new(&schema, &mut *action, game, bounds_from_last);
        let place = view.places().nth(path.index).ok_or_else(no_such_value)?;
        let result = change(&mut view, place);
        if result.is_err() {
            *action = before;
        }
        result
    }
}

impl<'s, A: Borrow<FxrAction>> View<'s, A> {
    pub fn new(schema: &'s FxrSchema, action: A, game: FxrGame, bounds_from_last: bool) -> Self {
        let mut view = FxrActionView::new(schema, action, game);
        view.component_bounds_from_last = bounds_from_last;
        Self { view, schema, game }
    }

    /// Every value, in the order they are shown in.
    pub fn places(&self) -> impl Iterator<Item = ValuePlace<'s>> {
        let is_typed = self.is_typed();
        let names = self.names().filter(move |_| is_typed).map(ValuePlace::Named);
        let action = self.action();
        let count = |length: usize| 0..if is_typed { 0 } else { length };
        let raw = count(action.fields1.len()).map(ValuePlace::Fields1);
        let raw = raw.chain(count(action.fields2.len()).map(ValuePlace::Fields2));
        let raw = raw.chain(count(action.properties1.len()).map(ValuePlace::Properties1));
        let raw = raw.chain(count(action.properties2.len()).map(ValuePlace::Properties2));
        names.chain(raw).chain(count(action.section10s.len()).map(ValuePlace::Section10))
    }

    fn action(&self) -> &FxrAction {
        self.view.action.borrow()
    }

    /// The property that a value is, if it is one and the action has it.
    pub fn property(&self, place: &ValuePlace) -> Option<&FxrProperty> {
        match *place {
            ValuePlace::Named(name) => self.get_property(name).ok().flatten(),
            ValuePlace::Properties1(i) => self.action().properties1.get(i),
            ValuePlace::Properties2(i) => self.action().properties2.get(i),
            _ => None,
        }
    }

    fn describe_value(&self, place: ValuePlace) -> FxValue {
        match place {
            ValuePlace::Named(name) => self.describe_named(name),
            ValuePlace::Fields1(i) => raw_value(place, FxValueKind::Raw, raw_number(&self.action().fields1, i)),
            ValuePlace::Fields2(i) => raw_value(place, FxValueKind::Raw, raw_number(&self.action().fields2, i)),
            ValuePlace::Properties1(_) | ValuePlace::Properties2(_) => {
                let content = curve_content(self.raw_curve(place), &[], self.property(&place));
                let components = self.property(&place).map_or(1, |property| property.value_type.components());
                FxValue { components, ..raw_value(place, FxValueKind::Curve, content) }
            }
            ValuePlace::Section10(i) => {
                raw_value(place, FxValueKind::IntList, FxContent::List(self.action().section10s.get(i).cloned()))
            }
        }
    }

    fn raw_curve(&self, place: ValuePlace) -> Result<FxrCurve> {
        let mut curve = FxrCurve::decode(self.property(&place).ok_or_else(no_such_value)?)?;
        curve.component_bounds_from_last = self.component_bounds_from_last;
        Ok(curve)
    }

    fn describe_named(&self, name: &str) -> FxValue {
        let def = self.describe(name);
        let (kind, components, content) = self.named_content(name, def);
        FxValue {
            name: name.into(),
            kind,
            components,
            is_unknown: def.is_some_and(FxrPropDef::is_unknown),
            is_stored: self.is_stored(name),
            description: def.and_then(|def| def.description.clone()),
            enum_name: def.and_then(|def| def.r#enum.clone()),
            enum_members: def.map_or(Vec::new(), |def| self.enum_members(def)),
            resource: def.and_then(|def| def.resource.clone()),
            texture_type: def.and_then(|def| def.texture_type.clone()),
            argument: def.and_then(|def| def.argument.clone()),
            is_converted: !self.conversions_of(name).is_empty(),
            is_color: def.is_some_and(|def| def.color.is_some()),
            file_type: None,
            content,
        }
    }

    fn named_content(&self, name: &str, def: Option<&FxrPropDef>) -> (FxValueKind, usize, FxContent) {
        if let Some((_, slot)) = self.find_field(name) {
            let kind = match slot.r#type {
                FxrFieldType::Bool => FxValueKind::Bool,
                FxrFieldType::Int => FxValueKind::Int,
                FxrFieldType::Float => FxValueKind::Float,
                _ => FxValueKind::Vector,
            };
            return (kind, slot.words(), readable(self.get_value(name), FxContent::Numbers));
        }
        if self.kind_of(name) == FxrValueKind::Property {
            let components = def.map_or(1, |def| def.components.try_into().unwrap_or(1));
            let conversions = self.conversions_of(name);
            let factors: Vec<f32> = (0..4).map(|i| curve_factor(&conversions, i) as f32).collect();
            let property = self.property(&ValuePlace::Named(name));
            return (FxValueKind::Curve, components, curve_content(self.get_curve(name), &factors, property));
        }
        (FxValueKind::IntList, 1, readable(self.get_section10(name), |list| FxContent::List(list.cloned())))
    }

    fn enum_members(&self, def: &FxrPropDef) -> Vec<FxEnumMember> {
        let members = self.schema.enums.iter().find(|e| Some(&e.name) == def.r#enum.as_ref()).map(|e| &e.members);
        let member = |m: &sb_fx::fxr3::FxrEnumMember| FxEnumMember {
            name: m.name.clone(),
            value: m.value,
            description: m.description.clone(),
        };
        members.into_iter().flatten().map(member).collect()
    }
}

impl<A: BorrowMut<FxrAction>> View<'_, A> {
    /// The property that a value is. One that a list ends before is added, with the default values of those before it.
    pub fn property_mut(&mut self, place: ValuePlace) -> Result<&mut FxrProperty> {
        let action = match place {
            ValuePlace::Named(name) => return self.view.property_mut(name),
            _ => self.view.action.borrow_mut(),
        };
        let property = match place {
            ValuePlace::Properties1(i) => action.properties1.get_mut(i),
            ValuePlace::Properties2(i) => action.properties2.get_mut(i),
            _ => None,
        };
        property.ok_or_else(no_such_value)
    }
}

fn readable<T>(value: Result<T>, content: impl FnOnce(T) -> FxContent) -> FxContent {
    value.map_or_else(|error| FxContent::Unreadable(error.to_string()), content)
}

fn curve_content(curve: Result<FxrCurve>, factors: &[f32], property: Option<&FxrProperty>) -> FxContent {
    let mut display_factors = [1.0; 4];
    for (to, &from) in display_factors.iter_mut().zip(factors) {
        *to = from;
    }
    let modifier_types =
        property.map_or(Vec::new(), |property| property.modifiers.iter().map(|m| m.modifier_type()).collect());
    readable(curve, |curve| {
        FxContent::Curve(FxCurveContent { curve, display_factors, modifier_types, is_shape_fixed: false })
    })
}

fn raw_number(words: &[u32], index: usize) -> FxContent {
    FxContent::Numbers(words.get(index).map(|&word| f64::from(word as i32)).into_iter().collect())
}

fn raw_value(place: ValuePlace, kind: FxValueKind, content: FxContent) -> FxValue {
    FxValue {
        name: place.to_string(),
        kind,
        components: 1,
        is_unknown: true,
        is_stored: true,
        description: None,
        enum_name: None,
        enum_members: Vec::new(),
        resource: None,
        texture_type: None,
        argument: None,
        is_converted: false,
        is_color: false,
        file_type: None,
        content,
    }
}

pub(super) fn set_numbers(view: &mut View<&mut FxrAction>, place: ValuePlace, shown: &[f64]) -> Result<()> {
    let name = match place {
        ValuePlace::Named(name) => name,
        ValuePlace::Fields1(i) => return set_raw_number(&mut view.view.action.fields1, i, shown),
        ValuePlace::Fields2(i) => return set_raw_number(&mut view.view.action.fields2, i, shown),
        _ => return Err(no_such_value()),
    };
    let old = view.get_value(name)?;
    if old.len() == shown.len() && old.iter().zip(shown).all(|(a, b)| a == b || a.is_nan() && b.is_nan()) {
        return Ok(());
    }
    let old_words = view.get_words(name)?;
    view.set_value(name, shown)?;
    // Converting a number to what is stored may not give the same word again
    let mut words = view.get_words(name)?;
    for (i, word) in words.iter_mut().enumerate() {
        if shown[i] == old[i] {
            *word = old_words[i];
        }
    }
    view.set_words(name, &words)
}

fn set_raw_number(words: &mut [u32], index: usize, shown: &[f64]) -> Result<()> {
    let [shown] = shown else { return Err(Error::invalid_operation("A raw word is one number")) };
    *words.get_mut(index).ok_or_else(no_such_value)? = shown.round_ties_even() as i32 as u32;
    Ok(())
}

pub(super) fn set_curve(view: &mut View<&mut FxrAction>, place: ValuePlace, shown: &FxrCurve) -> Result<()> {
    if let ValuePlace::Named(name) = place {
        if curves::is_same(shown, &view.get_curve(name)?) {
            return Ok(());
        }
        return view.set_curve(name, shown, None);
    }
    let old = view.raw_curve(place)?;
    if curves::is_same(shown, &old) {
        return Ok(());
    }
    let mut curve = shown.clone();
    curve.component_bounds_from_last = view.component_bounds_from_last;
    let game = view.game;
    let property = view.property_mut(place)?;
    curve.encode_into(property, !curve.same_shape(&old))?;
    let packs_type = modifiers::packs_type(game, property.type_enum_b);
    property.type_enum_b = if packs_type { property.pack_type_enum_b() } else { 0 };
    Ok(())
}

pub(super) fn set_list(view: &mut View<&mut FxrAction>, place: ValuePlace, list: &[i32]) -> Result<()> {
    match place {
        ValuePlace::Named(name) => {
            if view.get_section10(name)?.is_some_and(|old| old == list) {
                return Ok(());
            }
            view.set_section10(name, list.to_vec())
        }
        ValuePlace::Section10(i) => {
            let old = view.view.action.section10s.get_mut(i).ok_or_else(no_such_value)?;
            *old = list.to_vec();
            Ok(())
        }
        _ => Err(no_such_value()),
    }
}
