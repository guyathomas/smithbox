//! The values of a material by name, and the expressions of the tables that are worked out from them.

use std::collections::HashMap;

use serde::Serialize;

/// Values by name. Numbers, vectors and colors are all lists of floats here, and a bool is 0 or 1.
#[derive(Debug, Clone, Default, PartialEq, Serialize)]
pub struct Params(HashMap<String, Vec<f32>>);

impl Params {
    pub fn get(&self, name: &str) -> Option<&[f32]> {
        self.0.get(name).map(Vec::as_slice)
    }

    pub fn contains(&self, name: &str) -> bool {
        self.0.contains_key(name)
    }

    /// The first component, or `fallback` for a param that is missing or empty.
    pub fn first(&self, name: &str, fallback: f32) -> f32 {
        self.get(name).and_then(|value| value.first().copied()).unwrap_or(fallback)
    }

    pub(super) fn insert(&mut self, name: String, value: Vec<f32>) {
        self.0.insert(name, value);
    }

    /// As [`first`](Self::first), for a param a table may not name.
    pub(super) fn first_of(&self, name: Option<&str>, fallback: f32) -> f32 {
        name.map_or(fallback, |name| self.first(name, fallback))
    }

    /// The first components, or none for a param with fewer.
    pub(super) fn vector<const N: usize>(&self, name: Option<&str>) -> Option<[f32; N]> {
        self.get(name?)?.first_chunk().copied()
    }

    /// A color that multiplies a texture, at most 1. White if there is none.
    pub(super) fn tint(&self, name: Option<&str>) -> [f32; 3] {
        self.vector(name).unwrap_or([1.0; 3]).map(at_most_one)
    }

    /// A sum of products: `2*snp_0_float_52_0 + -1`.
    pub(super) fn sum(&self, expression: &str) -> f32 {
        // From 0, as in C#. `sum` starts at -0, which it then returns where all terms are that
        let terms = expression.split(" + ").map(|term| f64::from(self.product(term.trim())));
        terms.fold(0.0, |sum, term| sum + term) as f32
    }

    /// Numbers and params joined by `*`. A param ends in the component that is used. One the material doesn't set is 0,
    /// which is what the shader's constant would hold.
    pub(super) fn product(&self, expression: &str) -> f32 {
        let mut result = 1.0;
        for factor in expression.split('*') {
            let number = parse_float(factor, true).or_else(|| self.component(factor));
            let Some(number) = number.or_else(|| self.get(factor)?.first().copied()) else {
                return 0.0;
            };
            result *= number;
        }
        result
    }

    fn component(&self, factor: &str) -> Option<f32> {
        let (name, number) = split_number(factor)?;
        self.get(name)?.get(usize::try_from(number).ok()?).copied()
    }

    /// `snp_0_float2_1:1` is the second component of `snp_0_float2_1`. Without a number it is the first.
    pub(super) fn colon_component(&self, name: &str) -> Option<f32> {
        let mut parts = name.split(':');
        let value = self.get(parts.next()?)?;
        let component = parts.next().and_then(parse_int).unwrap_or(0);
        value.get(usize::try_from(component).ok()?).copied()
    }
}

/// `AlbedoMap_1` is `AlbedoMap` and 1. A number too large for an `int` is no number (C# fails there).
pub(super) fn split_number(name: &str) -> Option<(&str, i32)> {
    let (name, digits) = name.rsplit_once('_')?;
    Some((name, parse_digits(digits)?))
}

pub(super) fn parse_digits(digits: &str) -> Option<i32> {
    // `parse` would take a sign
    digits.bytes().all(|b| b.is_ascii_digit()).then(|| digits.parse().ok())?
}

/// `int.TryParse`
pub(super) fn parse_int(text: &str) -> Option<i32> {
    sb_params::parse_integer(text).ok()
}

/// `float.TryParse` with the invariant culture. `NumberStyles.Float` has no `thousands`; without a style they are
/// allowed, anywhere between the digits before the point.
pub(super) fn parse_float(text: &str, thousands: bool) -> Option<f32> {
    let is_white = |c: char| matches!(c, '\t'..='\r' | ' ');
    let number = text.trim_start_matches(is_white);
    // Nearly every text is a param's name
    if !number.starts_with(|c: char| c.is_ascii_digit() || matches!(c, '+' | '-' | '.')) {
        return named_float(text);
    }
    let unsigned = number.strip_prefix(['+', '-']).unwrap_or(number);
    let mut digits = String::with_capacity(number.len());
    digits.push_str(&number[..number.len() - unsigned.len()]);

    let mut rest = unsigned;
    let (mut any_digit, mut point) = (false, false);
    while let Some(c) = rest.chars().next() {
        match c {
            '0'..='9' => any_digit = true,
            '.' if !point => point = true,
            ',' if thousands && any_digit && !point => {
                rest = &rest[1..];
                continue;
            }
            _ => break,
        }
        digits.push(c);
        rest = &rest[1..];
    }
    if !any_digit {
        return named_float(text);
    }
    if let Some(exponent) = rest.strip_prefix(['e', 'E']) {
        let number = exponent.strip_prefix(['+', '-']).unwrap_or(exponent);
        let after = number.trim_start_matches(|c: char| c.is_ascii_digit());
        if after.len() < number.len() {
            digits.push_str(&rest[..rest.len() - after.len()]);
            rest = after;
        }
    }
    // .NET leaves null characters at the end out
    let ends = rest.trim_start_matches(is_white).chars().all(|c| c == '\0');
    ends.then(|| digits.parse().ok())?
}

fn named_float(text: &str) -> Option<f32> {
    let text = text.trim();
    let is = |name| text.eq_ignore_ascii_case(name);
    if is("Infinity") || is("+Infinity") {
        Some(f32::INFINITY)
    } else if is("-Infinity") {
        Some(f32::NEG_INFINITY)
    } else {
        (is("NaN") || is("+NaN") || is("-NaN")).then_some(f32::NAN)
    }
}

/// `Math.Min(value, 1)`, which keeps a NaN. `f32::min` doesn't.
pub(super) fn at_most_one(value: f32) -> f32 {
    if value > 1.0 {
        1.0
    } else {
        value
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[derive(serde::Deserialize)]
    #[serde(rename_all = "PascalCase")]
    struct Expected {
        params: HashMap<String, Vec<f32>>,
        /// The bits without a style and with `NumberStyles.Float`.
        floats: HashMap<String, [Option<String>; 2]>,
        products: HashMap<String, String>,
        sums: HashMap<String, String>,
    }

    fn bits(value: f32) -> String {
        if value.is_nan() {
            "NaN".to_owned()
        } else {
            format!("{:08x}", value.to_bits())
        }
    }

    #[test]
    fn numbers_and_expressions_are_read_as_in_csharp() {
        let expected = include_str!("../../tests/fixtures/material_definitions/values.json");
        let expected: Expected = serde_json::from_str(expected).unwrap();
        for (text, expected) in &expected.floats {
            let actual = [true, false].map(|thousands| parse_float(text, thousands).map(bits));
            assert_eq!(actual, *expected, "{text:?}");
        }

        let mut params = Params(expected.params);
        params.insert("nan".to_owned(), vec![f32::NAN]);
        for (text, expected) in &expected.products {
            assert_eq!(bits(params.product(text)), *expected, "product of {text:?}");
        }
        for (text, expected) in &expected.sums {
            assert_eq!(bits(params.sum(text)), *expected, "sum of {text:?}");
        }
    }
}
