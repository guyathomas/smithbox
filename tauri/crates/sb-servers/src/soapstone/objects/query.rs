//! Soapstone's AND of ORs. Equality observes the scalar type, while
//! ordering may compare different numeric types. A collection matches if
//! any one element matches, even for NotEqual and NotMatches.
use super::*;
use fancy_regex::{Regex, RegexBuilder};
use std::cmp::Ordering;
use PropertyComparisonType as Op;
use Scalar::*;

pub(super) fn print(value: &Scalar) -> String {
    match value {
        S8Value(v) | S16Value(v) | S32Value(v) => v.to_string(),
        U8Value(v) | U16Value(v) | U32Value(v) => v.to_string(),
        S64Value(v) => v.to_string(),
        U64Value(v) => v.to_string(),
        F32Value(v) => sb_params::format_f32(*v),
        F64Value(v) => sb_params::format_f64(*v),
        BoolValue(v) => if *v { "True" } else { "False" }.to_owned(),
        StringValue(v) => v.clone(),
    }
}
pub(super) fn non_trivial(value: &Scalar) -> bool {
    match value {
        S8Value(v) | S16Value(v) | S32Value(v) => *v > 0,
        U8Value(v) | U16Value(v) | U32Value(v) => *v > 0,
        S64Value(v) => *v > 0,
        U64Value(v) => *v > 0,
        StringValue(v) => !v.is_empty(),
        _ => true,
    }
}

fn integer(value: &Scalar) -> Option<i128> {
    Some(match value {
        S8Value(v) | S16Value(v) | S32Value(v) => (*v).into(),
        U8Value(v) | U16Value(v) | U32Value(v) => (*v).into(),
        S64Value(v) => (*v).into(),
        U64Value(v) => (*v).into(),
        BoolValue(v) => (*v).into(),
        StringValue(v) => v.trim().parse().ok()?,
        _ => return None,
    })
}
fn number(value: &Scalar) -> Option<f64> {
    match value {
        F32Value(v) => Some((*v).into()),
        F64Value(v) => Some(*v),
        StringValue(v) => v.trim().parse().ok(),
        _ => integer(value).map(|v| v as f64),
    }
}
fn compare(a: &Scalar, b: &Scalar) -> Option<Ordering> {
    if let (StringValue(a), StringValue(b)) = (a, b) {
        return Some(a.cmp(b));
    }
    if let (Some(a), Some(b)) = (integer(a), integer(b)) {
        return Some(a.cmp(&b));
    }
    let (a, b) = (number(a)?, number(b)?);
    if a.is_nan() || b.is_nan() {
        return Some(b.is_nan().cmp(&a.is_nan()));
    }
    a.partial_cmp(&b)
}

struct Test {
    key: String,
    op: Op,
    value: Option<Scalar>,
    pattern: Option<Regex>,
}
impl Test {
    fn new(condition: PropertyCondition) -> Result<Self, Status> {
        let op = condition.r#type();
        let value = condition.value.and_then(|v| v.value);
        let pattern = if matches!(op, Op::Matches | Op::NotMatches) {
            value
                .as_ref()
                .map(|v| {
                    let source = print(v);
                    RegexBuilder::new(&source)
                        .backtrack_limit(100_000)
                        .build()
                        .map_err(|e| Status::invalid_argument(e.to_string()))
                })
                .transpose()?
        } else {
            None
        };
        Ok(Self { key: condition.key, op, value, pattern })
    }
    fn matches(&self, v: &Scalar) -> bool {
        let Some(value) = &self.value else { return false };
        match self.op {
            Op::Equal | Op::NotEqual => {
                let same = v == value
                    || matches!((v,value),(F32Value(a),F32Value(b)) if a.is_nan()&&b.is_nan())
                    || matches!((v,value),(F64Value(a),F64Value(b)) if a.is_nan()&&b.is_nan());
                same == (self.op == Op::Equal)
            }
            Op::Greater => compare(v, value).is_some_and(Ordering::is_gt),
            Op::Less => compare(v, value).is_some_and(Ordering::is_lt),
            Op::GreaterOrEqual => compare(v, value).is_some_and(Ordering::is_ge),
            Op::LessOrEqual => compare(v, value).is_some_and(Ordering::is_le),
            Op::Matches | Op::NotMatches => self
                .pattern
                .as_ref()
                .and_then(|re| re.is_match(&print(v)).ok())
                .is_some_and(|matched| matched == (self.op == Op::Matches)),
            Op::Unspecified => false,
        }
    }
}

pub(super) struct Filter(Vec<Vec<Test>>);
impl Filter {
    pub(super) fn new(search: PropertySearch) -> Result<Self, Status> {
        search
            .all_of_any_conditions
            .into_iter()
            .map(|group| group.conditions.into_iter().map(Test::new).collect())
            .collect::<Result<_, _>>()
            .map(Self)
    }

    pub(super) fn matches(&self, element: &Element<'_>) -> bool {
        self.0.iter().all(|any| any.iter().any(|t| element.property(&t.key).iter().any(|v| t.matches(v))))
    }

    /// GetKeyFilter in SoapstoneLib. A mixed disjunction makes that
    /// key unsafe to use as an early file filter.
    pub(super) fn file(&self, element: &Element<'_>, key: &str) -> bool {
        if self.0.iter().any(|g| g.iter().any(|t| t.key == key) && g.iter().any(|t| t.key != key)) {
            return true;
        }
        self.0
            .iter()
            .filter(|group| group.first().is_some_and(|t| t.key == key))
            .all(|group| group.iter().any(|test| element.property(key).iter().any(|v| test.matches(v))))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn test(op: Op, value: Scalar) -> Test {
        Test::new(PropertyCondition {
            r#type: op.into(),
            key: "ID".to_owned(),
            value: Some(PropertyValue { value: Some(value) }),
        })
        .unwrap()
    }
    #[test]
    fn exact_scalar_types_and_mixed_signed_order() {
        assert!(!test(Op::Equal, S32Value(7)).matches(&U32Value(7)));
        assert!(test(Op::NotEqual, S32Value(7)).matches(&U32Value(7)));
        assert!(test(Op::Greater, U64Value(u64::MAX - 1)).matches(&U64Value(u64::MAX)));
        assert!(test(Op::Less, U32Value(2)).matches(&S32Value(-1)));
        assert!(test(Op::GreaterOrEqual, F32Value(1.5)).matches(&F64Value(1.5)));
        assert!(test(Op::LessOrEqual, F32Value(1.5)).matches(&S16Value(1)));
    }
    #[test]
    fn regex_and_trivial_rules() {
        assert!(test(Op::Matches, StringValue("^c(?=10)".into())).matches(&StringValue("c1000".into())));
        assert!(test(Op::NotMatches, StringValue("9".into())).matches(&S32Value(7)));
        assert!(!non_trivial(&S64Value(-1)));
        assert!(!non_trivial(&StringValue(String::new())));
        assert!(non_trivial(&BoolValue(false)));
        assert!(non_trivial(&F64Value(0.)));
    }
}
