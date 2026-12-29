use super::*;
use sb_contract::VanillaStatus;
use sb_settings::{localization::Argument, Localization};

pub(super) fn checks(c: &ToolCall) -> ToolResult<Checked> {
    c.read(|p| {
        Part.require(p)?;
        let bank = p.parts.get::<MaterialBank>()?;
        let files = if let Some(file) = c.trimmed("file") {
            let found = resolve(p, c, file)?;
            vec![(found.binder, found.file)]
        } else {
            bank.binders()
                .iter()
                .flat_map(|b| b.files().iter().filter(|f| f.is_modified()).map(move |f| (b, f)))
                .collect()
        };
        let words = p.shared.get::<Localization>();
        let mut checked = Checked::default();
        for (binder, file) in files {
            let name = short_name(&file.key);
            checked.files.push(name.to_owned());
            for finding in ed_material::analysis::findings(p, binder, file)? {
                let args = finding.args.iter().map(|a| a as &dyn Argument).collect::<Vec<_>>();
                checked.issues.push(Issue {
                    severity: if finding.severity == Severity::Error {
                        crate::mcp_host::IssueSeverity::Error
                    } else {
                        crate::mcp_host::IssueSeverity::Warning
                    },
                    file: Some(name.to_owned()),
                    location: (!finding.target.is_empty()).then_some(finding.target),
                    kind: finding.code.to_owned(),
                    message: words.format(&format!("MAT_Check_{}", finding.code), &args),
                });
            }
        }
        Ok(checked)
    })
}
pub(super) fn compare(c: &ToolCall) -> ToolResult<Value> {
    c.read(|p| {
        let f = resolve(p, c, c.text("file"))?;
        let original = p.parts.get::<VanillaMaterials>()?;
        Ok(json!({"editor":"materials","file":f.name,"binder":f.binder.name,
            "status":status(original.status(f.binder,f.file))}))
    })
}
pub(super) fn revert(c: &ToolCall) -> ToolResult<Value> {
    change(c, |p| {
        let f = resolve(p, c, c.text("file"))?;
        let original = p.parts.get::<VanillaMaterials>()?;
        if original.find(f.binder, f.file).is_none() {
            return Err(ToolError::new("The game has no such material; nothing to revert to."));
        }
        if original.status(f.binder, f.file) == VanillaStatus::Unchanged {
            return Ok(json!({"reverted":false,"message":"Already as the game has it."}));
        }
        let result = json!({"reverted":true,"file":f.name,"binder":f.binder.name});
        if let Some(action) = editing::revert(p, f.file.id)? {
            p.execute(Part.history(p, c)?, Box::new(action)).map_err(refused)?;
        }
        Ok(result)
    })
}
