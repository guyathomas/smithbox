use super::*;
use Scalar::*;

#[derive(Clone, Copy)]
pub(super) enum Element<'a> {
    Param(&'a ParamDoc, Option<usize>),
    Text(fmg::Text<'a>, Option<usize>),
    Map(&'a str, Option<(&'static str, &'a dyn MapEntry)>),
}

impl Element<'_> {
    /// Objects may return a list under one key (e.g. EntityGroupIDs).
    /// Nulls, object references, vectors and unsupported values are omitted.
    pub(super) fn property(&self, key: &str) -> Vec<Scalar> {
        match *self {
            Self::Param(doc, _) if key == "Param" => vec![StringValue(doc.name.clone())],
            Self::Param(doc, Some(index)) => {
                let param = doc.param();
                let row = &param.rows()[index];
                match key {
                    "ID" => vec![S32Value(row.id)],
                    "Name" => row.name.clone().map(StringValue).into_iter().collect(),
                    _ => param.column(key).and_then(|col| param.value(index, col).ok()).map(cell).unwrap_or_default(),
                }
            }
            Self::Text(text, Some(index)) if matches!(key, "Text" | "ID") => {
                let row = &text.doc.entries()[index];
                if key == "ID" {
                    vec![S32Value(row.id)]
                } else {
                    row.text.clone().map(StringValue).into_iter().collect()
                }
            }
            Self::Text(text, _) => text.property(key).into_iter().collect(),
            Self::Map(name, _) if key == "Map" => vec![StringValue(name.into())],
            Self::Map(_, Some((namespace, entry))) => match key {
                "Type" => vec![StringValue(entry.kind().name.to_owned())],
                "Namespace" => vec![StringValue(namespace.to_owned())],
                "Name" => vec![StringValue(entry.name().to_owned())],
                _ => {
                    let fields = entry.object_type();
                    let Some((i, _)) = fields.visible().find(|(_, d)| *d.name == *key) else { return vec![] };
                    entry.get_at(i).map(field).unwrap_or_default()
                }
            },
            _ => vec![],
        }
    }
}

fn cell(value: sb_params::Value) -> Vec<Scalar> {
    use sb_params::Value::*;
    vec![match value {
        I8(v) => S8Value(v.into()),
        U8(v) => U8Value(v.into()),
        I16(v) => S16Value(v.into()),
        U16(v) => U16Value(v.into()),
        I32(v) => S32Value(v),
        U32(v) => U32Value(v),
        F32(v) => F32Value(v),
        F64(v) => F64Value(v),
        Text(v) => StringValue(v),
        Bytes(values) => return values.into_iter().map(|v| U8Value(v.into())).collect(),
    }]
}
fn field(value: sb_fields::Value) -> Vec<Scalar> {
    use sb_fields::Value::*;
    vec![match value {
        Bool(v) => BoolValue(v),
        I8(v) => S8Value(v.into()),
        U8(v) => U8Value(v.into()),
        I16(v) => S16Value(v.into()),
        U16(v) => U16Value(v.into()),
        I32(v) => S32Value(v),
        U32(v) => U32Value(v),
        I64(v) => S64Value(v),
        U64(v) => U64Value(v),
        F32(v) => F32Value(v),
        F64(v) => F64Value(v),
        String(v) => StringValue(v),
        Bytes(values) => return values.into_iter().map(|v| U8Value(v.into())).collect(),
        Array(values) => return values.into_iter().flat_map(field).collect(),
        _ => return vec![],
    }]
}

/// Search assigns occurrence indices in file order, including earlier
/// duplicates filtered out by the query. Batch lookup uses the document's
/// ID index so duplicate IDs round-trip to the original row.
fn rows(
    keys: impl Iterator<Item = i32>,
    key: Option<&PrimaryKey>,
    find: impl FnOnce(i32, usize) -> Option<usize>,
    mut visit: impl FnMut(i32, i32, usize) -> Result<bool, Status>,
) -> Result<bool, Status> {
    if let Some(key) = key {
        if key.namespace != 0 || key.index < 0 {
            return Ok(false);
        }
        let Some(Id::IntId(id)) = &key.id else { return Ok(false) };
        let Ok(id) = i32::try_from(*id) else { return Ok(false) };
        let Some(i) = find(id, key.index as usize) else { return Ok(false) };
        return visit(id, key.index, i);
    }
    let mut counts = HashMap::new();
    for (i, id) in keys.enumerate() {
        let index = counts.entry(id).or_insert(0);
        if visit(id, *index, i)? {
            return Ok(true);
        }
        *index += 1;
    }
    Ok(false)
}

impl File<'_> {
    pub(super) fn visit(
        &self,
        key: Option<&PrimaryKey>,
        mut visit: impl FnMut(Id, KeyNamespace, i32, Element<'_>) -> Result<bool, Status>,
    ) -> Result<bool, Status> {
        let ns = KeyNamespace::Unspecified;
        match self {
            Self::Param(doc) => rows(
                doc.param().rows().iter().map(|r| r.id),
                key,
                |id, index| doc.rows_with_id(id).nth(index),
                |id, index, i| visit(Id::IntId(id.into()), ns, index, Element::Param(doc, Some(i))),
            ),
            Self::Text(text) => rows(
                text.doc.entries().iter().map(|r| r.id),
                key,
                |id, index| text.doc.with_id(id).nth(index),
                |id, index, i| visit(Id::IntId(id.into()), ns, index, Element::Text(*text, Some(i))),
            ),
            Self::Map(_, None) => Ok(false),
            Self::Map(name, Some(map)) => {
                for &id in map.objects() {
                    let Ok(entity) = map.entity(id) else { continue };
                    let Some((namespace, label)) = namespace(entity.kind()) else { continue };
                    let Some(entry) = entity.entry() else { continue };
                    if let Some(key) = key {
                        if key.namespace() != namespace
                            || !matches!(&key.id,Some(Id::StrId(wanted)) if wanted==entry.name())
                        {
                            continue;
                        }
                    }
                    if visit(
                        Id::StrId(entry.name().to_owned()),
                        namespace,
                        0,
                        Element::Map(name, Some((label, entry))),
                    )? {
                        return Ok(true);
                    }
                }
                Ok(false)
            }
        }
    }
}
