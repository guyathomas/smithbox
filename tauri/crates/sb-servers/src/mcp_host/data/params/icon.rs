use super::*;
use ed_param::{assets::ParamAssets, references::icon_prefixes_of};
use ed_texture::icons::find::IconOf;

/// Select a field as the Param Editor does, even if field decorations are
/// currently hidden. DS2 uses the group's name instead of prefixes.
pub(crate) fn icon(p: &Project, c: &ToolCall) -> ToolResult<(Option<IconOf>, Value)> {
    let doc = required(p, c)?;
    let id = c.integer("id");
    let row = row(doc, id, 0)?;
    let columns = Columns::new(p, doc)?;
    let fields = doc
        .param()
        .columns()
        .iter()
        .copied()
        .filter_map(|col| {
            let icon = columns.meta(col)?.icon_config.as_ref()?;
            Some((col, &columns.field(col).ok()?.internal_name, icon))
        })
        .collect::<Vec<_>>();
    let Some(first) = fields.first() else { return Err(ToolError::new(format!("{} has no icon fields.", kind(doc)))) };
    let &(column, name, group) = match c.trimmed("field") {
        None => first,
        Some(wanted) => fields.iter().find(|(_, name, _)| name.eq_ignore_ascii_case(wanted)).ok_or_else(|| {
            let names = fields.iter().map(|(_, name, _)| name.as_str()).collect::<Vec<_>>().join(", ");
            ToolError::new(format!("'{wanted}' is not an icon field of {}. Icon fields: {names}", kind(doc)))
        })?,
    };
    let value = cell_text(&ParamField::Column(column).value(doc.param(), row)?);
    let group_info = p.parts.get::<ParamAssets>()?.icon_configurations.get(group);
    let prefixes = group_info.into_iter().flat_map(|g| icon_prefixes_of(g, doc, row)).map(str::to_owned).collect();
    let of = value.parse().ok().map(|id| IconOf { group: group.clone(), prefixes, id });
    Ok((of, json!({"param":kind(doc),"id":id,"field":name,"value":value})))
}
