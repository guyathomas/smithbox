//! Compares descriptors with the properties that C# finds by reflection (`ModelFieldsFixtures.cs` and, with attributes,
//! `MapFieldsFixtures.cs`).
// Also used by sb-mapfiles and sb-nav

use sb_fields::{Access, Attribute, EnumDesc, EnumRepr, FieldDesc, FieldType, TypeRef, Value};
use serde_json::Value as Json;
use std::collections::BTreeSet;

/// The default of a property that is another one in each new object.
const UNIQUE: &str = "(unique)";

pub struct CSharp {
    json: Json,
    /// `Type.Property` that are left out on purpose.
    left_out: &'static [&'static str],
    differences: Vec<String>,
    compared: BTreeSet<String>,
}

impl CSharp {
    pub fn new(json: &str, left_out: &'static [&'static str]) -> Self {
        let json = serde_json::from_str(json).unwrap();
        Self { json, left_out, differences: Vec::new(), compared: BTreeSet::new() }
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
            FieldType::Enum(desc) => self.compare_enum(desc),
            _ => (),
        }
    }

    fn compare_enum(&mut self, desc: &EnumDesc) {
        if self.compared.insert(desc.name.to_string()) {
            let expected = &self.json["Enums"][desc.name.as_ref()];
            let options = desc.options.iter();
            let options: Json =
                options.map(|option| serde_json::json!({ "Name": option.name, "Value": option.value })).collect();
            let repr = match desc.repr {
                EnumRepr::I8 => "sbyte",
                EnumRepr::U8 => "byte",
                EnumRepr::I16 => "short",
                EnumRepr::U16 => "ushort",
                EnumRepr::I32 => "int",
                EnumRepr::U32 => "uint",
                EnumRepr::I64 => "long",
            };
            if expected["Options"] != options || expected["Type"] != repr {
                self.differences.push(format!("{}: {expected} in C#, {repr} {options} here", desc.name));
            }
        }
    }

    fn compare_object(&mut self, desc: &TypeRef) {
        if !self.compared.insert(desc.name.to_string()) {
            return;
        }
        let expected = self.json["Types"][desc.name.as_ref()].clone();
        assert!(expected.is_object(), "C# has no {}", desc.name);
        if expected["Base"].as_str() != desc.variant_of.as_deref() {
            self.differences.push(format!("{}: a {} in C#", desc.name, expected["Base"]));
        }

        // A list with properties of its own
        let is_list = !expected["Items"].is_null();
        let mut items = desc.visible().map(|(_, field)| field).filter(|field| is_list && field.name == "Items");
        let item = items.next().map(|field| field.ty.to_string());
        if item != expected["Items"].as_str().map(|item| format!("List<{item}>")) {
            self.differences.push(format!("{}: has {} in C#, {item:?} here", desc.name, expected["Items"]));
        }

        let known = expected["Fields"].clone();
        let expected = self.properties(&desc.name, &expected);
        let fields = desc.visible().map(|(_, field)| field).filter(|field| !(is_list && field.name == "Items"));
        let known = known.as_array().unwrap();
        let find = |name: &str| known.iter().find(|field| field["Name"] == name).unwrap_or(&Json::Null);
        let actual: Vec<_> = fields.map(|field| line(field, find(&field.name))).collect();
        if expected != actual {
            self.differences.push(format!("{}:\n  C# {expected:#?}\n  here {actual:#?}", desc.name));
        }
        desc.visible().for_each(|(_, field)| self.compare(&field.ty));
    }

    /// The C# properties of a type as [`line`] gives the same fields here.
    fn properties(&mut self, name: &str, ty: &Json) -> Vec<String> {
        let mut lines = Vec::new();
        for field in ty["Fields"].as_array().unwrap() {
            let path = format!("{name}.{}", field["Name"].as_str().unwrap());
            if self.left_out.contains(&path.as_str()) {
                self.compared.insert(path);
            } else {
                lines.push(self.property(field));
            }
        }
        lines
    }

    fn property(&mut self, field: &Json) -> String {
        let [name, ty, default, set] =
            ["Name", "Type", "Default", "Set"].map(|key| field[key].as_str().unwrap_or_default());
        // The length of an array that starts empty, or not at all, can change
        let items = ty.strip_suffix("[0]").or(ty.strip_suffix("[]"));
        let ty = &items.map_or(ty.to_string(), |items| format!("List<{items}>"));
        let flags = if self.json["Enums"][ty]["Flags"] == true { " (flags)" } else { "" };
        let ty = self.without_lists(ty);
        let is_null = field["IsNull"] == true;
        let default = match default {
            // No list at all is an empty one here, and no text an empty one
            "" if ty.starts_with("List") => "0".to_string(),
            "" if is_null && ty != "string" => "null".to_string(),
            large if large.contains("E+") => {
                let numbers = large.split(", ").map(|number| number.parse::<f32>().unwrap().to_string());
                numbers.collect::<Vec<_>>().join(", ")
            }
            default => default.to_string(),
        };
        let attributes = match field["Attributes"].as_array() {
            Some(attributes) => {
                attributes.iter().map(|attribute| format!(" [{}]", attribute.as_str().unwrap())).collect()
            }
            None => String::new(),
        };
        format!("{name}: {ty}{flags} = {default}, {set}{attributes}")
    }

    /// Types that are a list and no more, such as `BufferLayout`, are just that here.
    fn without_lists(&mut self, ty: &str) -> String {
        let mut ty = ty.to_string();
        for (name, desc) in self.json["Types"].as_object().unwrap() {
            let mut properties = desc["Fields"].as_array().unwrap().iter();
            let path = |field: &Json| format!("{name}.{}", field["Name"].as_str().unwrap());
            if let (Some(item), true) =
                (desc["Items"].as_str(), properties.all(|field| self.left_out.contains(&path(field).as_str())))
            {
                if ty.contains(name) {
                    self.compared.insert(name.clone());
                    self.compared.extend(desc["Fields"].as_array().unwrap().iter().map(path));
                    ty = ty.replace(name, &format!("List<{item}>"));
                }
            }
        }
        ty
    }

    /// The types that are no abstract ones and that nothing can make a new one of without knowing more.
    pub fn not_created(&self) -> Vec<&str> {
        let types = self.json["Types"].as_object().unwrap().iter();
        types
            .filter(|(_, desc)| desc["CanCreate"] == false && desc["IsAbstract"] == false)
            .map(|(name, _)| name.as_str())
            .collect()
    }

    /// Fails if something differs, or if C# has types that weren't compared.
    pub fn finish(self) {
        assert!(self.differences.is_empty(), "{}", self.differences.join("\n"));
        for kind in ["Types", "Enums"] {
            let names = self.json[kind].as_object().unwrap().keys();
            let missing: Vec<_> = names.filter(|name| !self.compared.contains(*name)).collect();
            assert!(missing.is_empty(), "{kind} that are only in C#: {missing:?}");
        }
        let unknown: Vec<_> = self.left_out.iter().filter(|path| !self.compared.contains(**path)).collect();
        assert!(unknown.is_empty(), "C# has no {unknown:?}");
    }
}

/// A field with its type, its value in a new object, who can set it and its attributes, as far as they are known of C#.
fn line(field: &FieldDesc, known: &Json) -> String {
    let default = match (field.ty.required(), &field.default) {
        _ if known["Default"] == UNIQUE => UNIQUE.to_string(),
        (FieldType::List(_), Value::Null) => "0".to_string(),
        (FieldType::String, Value::Null) => String::new(),
        (FieldType::List(_), Value::Array(items)) => items.len().to_string(),
        (FieldType::List(_), Value::Bytes(items)) => items.len().to_string(),
        (_, Value::Null) => "null".to_string(),
        (FieldType::Object(_), _) => String::new(),
        (_, value) => value.to_string(),
    };
    let flags = if field.attributes.iter().any(|attribute| attribute.name == "Flags") { " (flags)" } else { "" };
    let set = match field.access {
        Access::ReadWrite => "Public",
        Access::PrivateSet => "Private",
        Access::ReadOnly | Access::Hidden => "None",
    };
    let attributes = match known["Attributes"].is_array() {
        true => field.attributes.iter().map(|attribute| format!(" [{}]", attribute_text(attribute))).collect(),
        false => String::new(),
    };
    format!("{}: {}{flags} = {default}, {set}{attributes}", field.name, field.ty.required())
}

fn attribute_text(attribute: &Attribute) -> String {
    let arguments: Vec<_> = attribute.args.iter().map(|(name, value)| format!("{name} = {value}")).collect();
    format!("{}({})", attribute.name, arguments.join(", "))
}
