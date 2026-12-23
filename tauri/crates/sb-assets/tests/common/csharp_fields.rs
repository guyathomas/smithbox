//! Compares descriptors with the properties that C# finds by reflection (`ModelFieldsFixtures.cs`).
// Also used by sb-mapfiles

use sb_fields::{Access, Attribute, FieldType, TypeRef, Value};
use serde_json::Value as Json;
use std::collections::BTreeSet;

pub struct CSharp {
    json: Json,
    /// `Type.Property` that are left out on purpose.
    left_out: &'static [&'static str],
    /// C# types that are lists or arrays here.
    lists: &'static [(&'static str, &'static str)],
    differences: Vec<String>,
    compared: BTreeSet<String>,
}

impl CSharp {
    pub fn new(json: &str, left_out: &'static [&'static str], lists: &'static [(&'static str, &'static str)]) -> Self {
        let compared = lists.iter().map(|(csharp, _)| csharp.to_string()).collect();
        Self { json: serde_json::from_str(json).unwrap(), left_out, lists, differences: Vec::new(), compared }
    }

    /// Compares a type and all that its public fields hold.
    pub fn compare(&mut self, ty: &FieldType) {
        match ty.required() {
            FieldType::Object(desc) => self.compare_object(desc),
            FieldType::AnyOf(name, variants) => {
                assert_eq!(self.json["Types"][name.as_ref()]["IsAbstract"], true, "{name}");
                self.compared.insert(name.to_string());
                variants.iter().for_each(|desc| self.compare_object(desc));
            }
            FieldType::List(item) | FieldType::Array(item, _) => self.compare(item),
            FieldType::Enum(desc) if self.compared.insert(desc.name.to_string()) => {
                let expected = &self.json["Enums"][desc.name.as_ref()]["Options"];
                let options = desc.options.iter();
                let actual: Json =
                    options.map(|option| serde_json::json!({ "Name": option.name, "Value": option.value })).collect();
                if *expected != actual {
                    self.differences.push(format!("{}: {expected} in C#, {actual} here", desc.name));
                }
            }
            _ => (),
        }
    }

    fn compare_object(&mut self, desc: &TypeRef) {
        if !self.compared.insert(desc.name.to_string()) {
            return;
        }
        let expected = &self.json["Types"][desc.name.as_ref()];
        assert!(expected.is_object(), "C# has no {}", desc.name);
        let mut differences = Vec::new();
        if expected["Base"].as_str() != desc.variant_of.as_deref() {
            differences.push(format!("{}: a {} in C#", desc.name, expected["Base"]));
        }

        let mut fields = Vec::new();
        for field in expected["Fields"].as_array().unwrap() {
            let [name, ty, default] = ["Name", "Type", "Default"].map(|key| field[key].as_str().unwrap_or_default());
            if !self.left_out.contains(&format!("{}.{name}", desc.name).as_str()) {
                fields.push(self.line(name, ty, field["CanSet"] == true, default));
            }
        }
        let mut actual: Vec<String> = desc
            .visible()
            .map(|(_, field)| {
                let default = match (&field.ty, &field.default) {
                    (FieldType::List(_), Value::Array(items)) => items.len().to_string(),
                    (FieldType::List(_), Value::Bytes(items)) => items.len().to_string(),
                    (FieldType::Object(_), _) => String::new(),
                    (_, value) => value.to_string(),
                };
                let flags = Attribute { name: "Flags".into(), args: [].as_slice().into() };
                let flags = if field.attributes.contains(&flags) { " (flags)" } else { "" };
                let access = if field.access == Access::ReadWrite { "" } else { ", not set" };
                format!("{}: {}{flags} = {default}{access}", field.name, field.ty)
            })
            .collect();
        // A list with properties of its own
        if let Some(item) = expected["Items"].as_str() {
            fields.push(self.line("Items", &format!("List<{item}>"), true, ""));
            fields.sort();
            actual.sort();
        }
        if fields != actual {
            differences.push(format!("{}:\n  C# {fields:#?}\n  here {actual:#?}", desc.name));
        }
        self.differences.append(&mut differences);

        desc.visible().for_each(|(_, field)| self.compare(&field.ty));
    }

    /// A C# property as the descriptor of the same field gives it.
    fn line(&self, name: &str, ty: &str, can_set: bool, default: &str) -> String {
        // The length of byte arrays can change
        let ty = if ty == "byte[0]" { "List<byte>" } else { ty };
        let flags = if self.json["Enums"][ty]["Flags"] == true { " (flags)" } else { "" };
        let ty = self.lists.iter().fold(ty.to_string(), |ty, (csharp, here)| ty.replace(csharp, here));
        let default = match default {
            // No list at all is an empty one here
            "" if ty.starts_with("List") => "0".to_string(),
            large if large.contains("E+") => {
                let numbers = large.split(", ").map(|number| number.parse::<f32>().unwrap().to_string());
                numbers.collect::<Vec<_>>().join(", ")
            }
            default => default.to_string(),
        };
        let access = if can_set { "" } else { ", not set" };
        format!("{name}: {ty}{flags} = {default}{access}")
    }

    /// Fails if something differs, or if C# has types that weren't compared.
    pub fn finish(self) {
        assert!(self.differences.is_empty(), "{}", self.differences.join("\n"));
        for kind in ["Types", "Enums"] {
            let names = self.json[kind].as_object().unwrap().keys();
            let missing: Vec<_> = names.filter(|name| !self.compared.contains(*name)).collect();
            assert!(missing.is_empty(), "{kind} that are only in C#: {missing:?}");
        }
    }
}
