use serde::{Deserialize, Serialize};

use super::json::{from_node, parse_object, to_object, Object};
use super::{files, AppData};

/// Startup.json: what is needed before anything else is loaded.
#[allow(non_snake_case)]
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Startup {
    /// False until a language was chosen, by the user or from the language of the system.
    pub SetProgramLanguage: bool,
    /// The `name` of a [`Language`](super::Language).
    pub Program_Language: String,
    pub System_Enable_Soapstone_Server: bool,
    /// C#'s legacy server switch defaults to true, including on first launch.
    /// Only an explicit local opt-in may expose this editor's live documents.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub System_Allow_Soapstone_Clients: Option<bool>,
}

impl Default for Startup {
    fn default() -> Self {
        Self {
            SetProgramLanguage: false,
            Program_Language: "English".to_owned(),
            System_Enable_Soapstone_Server: true,
            System_Allow_Soapstone_Clients: None,
        }
    }
}

impl Startup {
    /// Only reads the file, for what comes before [`load_all`](super::load_all). Defaults when that isn't possible.
    pub fn load() -> Self {
        let text = files::read_text(&AppData::configuration().join(files::STARTUP)).ok().flatten();
        text.and_then(|text| parse_object(&text).ok()).map(|file| Self::from_object(&file)).unwrap_or_default()
    }

    /// A value of the wrong type keeps its default.
    pub(super) fn from_object(object: &Object) -> Self {
        fn read<T: serde::de::DeserializeOwned>(object: &Object, key: &str, value: &mut T) {
            if let Some(read) = object.get(key).and_then(|node| from_node(node).ok()) {
                *value = read;
            }
        }
        let mut startup = Self::default();
        read(object, "SetProgramLanguage", &mut startup.SetProgramLanguage);
        read(object, "Program_Language", &mut startup.Program_Language);
        read(object, "System_Enable_Soapstone_Server", &mut startup.System_Enable_Soapstone_Server);
        read(object, "System_Allow_Soapstone_Clients", &mut startup.System_Allow_Soapstone_Clients);
        startup
    }

    pub(super) fn to_object(&self) -> Object {
        to_object(self).expect("switches and a text are JSON")
    }
}
