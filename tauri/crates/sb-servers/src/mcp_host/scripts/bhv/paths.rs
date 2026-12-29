use super::*;

pub(super) struct Location {
    pub path: String,
    pub place: Place,
    pub object: u32,
    pub record: Option<Record>,
}

impl Location {
    /// Resolve an index path once and reject any trailing components. A
    /// typo in an inner path must never delete its enclosing record.
    pub fn new(file: &BhvFile, path: &str) -> ToolResult<Self> {
        let parts = path.trim().to_ascii_lowercase();
        let parts = parts.split('/').filter(|s| !s.is_empty()).collect::<Vec<_>>();
        let index = |text: &str| {
            text.trim().parse::<usize>().map_err(|_| ToolError::new(format!("'{path}' needs a non-negative index.")))
        };
        let (place, record, canonical) = match parts.as_slice() {
            ["file"] => (Place::File, None, "file".to_owned()),
            ["preamble"] => (Place::File, Some(Record::Preamble), "preamble".to_owned()),
            ["state", s] => {
                let state = index(s)?;
                (Place::State { state }, Some(Record::StateBody), format!("state/{state}"))
            }
            ["state", s, "transition", t] => {
                let (state, transition) = (index(s)?, index(t)?);
                (
                    Place::Transition { state, transition },
                    Some(Record::TransitionParams),
                    format!("state/{state}/transition/{transition}"),
                )
            }
            ["state", s, "transition", t, "condition", k] => {
                let (state, transition, condition) = (index(s)?, index(t)?, index(k)?);
                (
                    Place::Condition { state, transition, condition },
                    Some(Record::ConditionData),
                    format!("state/{state}/transition/{transition}/condition/{condition}"),
                )
            }
            ["animation", i] => {
                let animation = index(i)?;
                (Place::Animation { animation }, Some(Record::Animation), format!("animation/{animation}"))
            }
            ["structc", i] => {
                let index = index(i)?;
                (Place::StructC { index }, Some(Record::StructC), format!("structc/{index}"))
            }
            ["structd", i] => {
                let index = index(i)?;
                (Place::StructD { index }, None, format!("structd/{index}"))
            }
            ["structd", i, "da", j] => {
                let (index, da) = (index(i)?, index(j)?);
                (Place::StructDA { index, da }, Some(Record::StructDA), format!("structd/{index}/da/{da}"))
            }
            _ => return Err(ToolError::new(format!("'{path}' is not a BHV path. Use the indices from get_bhv_file."))),
        };
        let object =
            file.object(place).ok_or_else(|| ToolError::new(format!("No '{canonical}' in {}.", file.name())))?;
        Ok(Self { path: canonical, object, place, record })
    }
    pub fn values(&self) -> &'static [(&'static str, BhvValue)] {
        use BhvValue::*;
        match self.place {
            Place::File if self.record.is_none() => &[("Unk02", FileUnk02)],
            Place::State { .. } => &[("ID", StateId), ("Kind", StateKind)],
            Place::Transition { .. } => &[("TargetStateIndex", TransitionTarget)],
            Place::Condition { .. } => &[
                ("Type", ConditionType),
                ("Unk02", ConditionUnk02),
                ("Unk03", ConditionUnk03),
                ("Unk08", ConditionUnk08),
                ("Unk0B", ConditionUnk0B),
            ],
            Place::StructD { .. } => &[("Unk10", StructDUnk10)],
            _ => &[],
        }
    }
    pub fn label(&self, b: &Bhv, words: &Localization) -> String {
        match self.place {
            Place::File => self.path.clone(),
            Place::StructC { index } => format!("StructC {index}"),
            Place::StructD { index } => format!("StructD {index}"),
            Place::StructDA { index, da } => format!("StructD {index} DA {da}"),
            _ => self
                .record
                .map(|record| labels::location_label(b, record, self.place, words))
                .unwrap_or_else(|| self.path.clone()),
        }
    }
}

pub(super) fn name(f: &BhvField) -> &'static str {
    f.label_key.strip_prefix("BHV_Field_").unwrap_or(f.label_key)
}
