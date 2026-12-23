//! Keybinds.json and Mousebinds.json. The keys are numbers of Veldrid's `Key` and `MouseButton`, which name a place on the
//! keyboard, not a letter, as `KeyboardEvent.code` does.

use std::fmt;
use std::hash::Hash;

use indexmap::IndexMap;
use serde::{Deserialize, Serialize};
use ts_rs::TS;

use super::json::{from_node, to_node, Node, Object};
use super::{Category, KeybindId, Localization, MousebindId};

/// A key or mouse button with the modifiers it needs. Modifiers that are held without being asked for don't matter.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "PascalCase", default)]
pub struct Binding {
    /// 0 is no key; for the mouse, where 0 is the left button, that is 99.
    pub key: i32,
    pub ctrl: bool,
    pub shift: bool,
    pub alt: bool,
}

impl Binding {
    pub const fn new(key: i32, ctrl: bool, shift: bool, alt: bool) -> Self {
        Self { key, ctrl, shift, alt }
    }
}

/// `KeybindID` or `MousebindID`
pub trait Action: Copy + Eq + Hash + fmt::Debug + 'static {
    /// In the order of the file and the menu.
    const ALL: &'static [Self];

    /// The C# name, which the files use.
    fn name(self) -> &'static str;
    fn category(self) -> Category;
    /// The localization key of the name in the menu.
    fn title(self) -> &'static str;
    /// The localization key of the explanation.
    fn help(self) -> &'static str;
    /// Not used any more, so the menu doesn't show it.
    fn hidden(self) -> bool;
    fn defaults(self) -> &'static [Binding];
    /// What a key is called in the menus.
    fn key_name(key: i32) -> String;

    fn parse(name: &str) -> Option<Self> {
        Self::ALL.iter().copied().find(|action| action.name() == name)
    }
}

macro_rules! name_of {
    (KeybindId $key:ident) => {
        super::keybinds::key_name($key)
    };
    (MousebindId $key:ident) => {
        super::keybinds::button_name($key)
    };
}

macro_rules! actions {
    (
        $(#[$about:meta])* categories { $($category:ident $title:literal,)* }
        $($(#[$doc:meta])* $Id:ident {
            $($id:ident $of:ident $name:literal $help:literal $hidden:literal [$($binding:expr),*],)*
        })*
    ) => {
        $(#[$about])*
        #[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, serde::Serialize, ts_rs::TS)]
        pub enum Category {
            $($category,)*
        }

        impl Category {
            /// The localization key of its name.
            pub fn title(self) -> &'static str {
                match self {
                    $(Self::$category => $title,)*
                }
            }
        }

        $(
            $(#[$doc])*
            #[allow(non_camel_case_types)]
            #[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, serde::Serialize, ts_rs::TS)]
            pub enum $Id {
                $($id,)*
            }

            impl super::keybinds::Action for $Id {
                const ALL: &'static [Self] = &[$(Self::$id,)*];

                fn name(self) -> &'static str {
                    match self {
                        $(Self::$id => stringify!($id),)*
                    }
                }

                fn category(self) -> Category {
                    match self {
                        $(Self::$id => Category::$of,)*
                    }
                }

                fn title(self) -> &'static str {
                    match self {
                        $(Self::$id => $name,)*
                    }
                }

                fn help(self) -> &'static str {
                    match self {
                        $(Self::$id => $help,)*
                    }
                }

                fn hidden(self) -> bool {
                    match self {
                        $(Self::$id => $hidden,)*
                    }
                }

                fn defaults(self) -> &'static [Binding] {
                    match self {
                        $(Self::$id => const { &[$($binding),*] },)*
                    }
                }

                fn key_name(key: i32) -> String {
                    super::keybinds::name_of!($Id key)
                }
            }
        )*
    };
}
pub(super) use {actions, name_of};

/// The user's bindings of every action.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Keybinds {
    pub keys: Bindings<KeybindId>,
    pub mouse: Bindings<MousebindId>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Bindings<A: Action>(IndexMap<A, Vec<Binding>>);

impl<A: Action> Default for Bindings<A> {
    fn default() -> Self {
        Self(A::ALL.iter().map(|action| (*action, action.defaults().to_vec())).collect())
    }
}

impl<A: Action> Bindings<A> {
    /// Any of them runs the action. There can be none.
    pub fn get(&self, action: A) -> &[Binding] {
        self.0.get(&action).map_or(&[], Vec::as_slice)
    }

    pub fn set(&mut self, action: A, bindings: Vec<Binding>) {
        self.0.insert(action, bindings);
    }

    pub fn reset(&mut self, action: A) {
        self.set(action, action.defaults().to_vec());
    }

    /// The first binding for a menu or tooltip, such as `Ctrl+S` (`InputManager.GetHint`).
    pub fn hint(&self, action: A, localization: &Localization) -> String {
        self.get(action).first().map(|binding| binding_text::<A>(*binding, localization)).unwrap_or_default()
    }

    pub(super) fn to_object(&self) -> Object {
        let entries = self.0.iter().map(|(action, bindings)| {
            let node = to_node(bindings).unwrap_or(Node::List(Vec::new()));
            (action.name().to_owned(), node)
        });
        Object::from_iter([(ENTRIES.to_owned(), Node::Object(entries.collect()))])
    }

    /// Reads a file over the defaults, one action at a time. Returns also the names that are unknown or can't be read.
    pub(super) fn from_object(object: &Object) -> (Self, Vec<String>) {
        let mut bindings = Self::default();
        let mut skipped = Vec::new();
        if let Some(Node::Object(entries)) = object.get(ENTRIES) {
            for (name, node) in entries {
                match (A::parse(name), from_node::<Option<Vec<Binding>>>(node)) {
                    (Some(action), Ok(Some(list))) => bindings.set(action, list),
                    (Some(_), Ok(None)) => {}
                    _ => skipped.push(name.clone()),
                }
            }
        }
        (bindings, skipped)
    }
}

const ENTRIES: &str = "Entries";

pub(super) fn binding_text<A: Action>(binding: Binding, localization: &Localization) -> String {
    let mut text = String::new();
    for (held, key) in [
        (binding.ctrl, "KEY_Modifier_Ctrl_Plus"),
        (binding.shift, "KEY_Modifier_Shift_Plus"),
        (binding.alt, "KEY_Modifier_Alt_Plus"),
    ] {
        if held {
            text.push_str(localization.get(key));
        }
    }
    text + &A::key_name(binding.key)
}

/// Veldrid's `Key` in order, with the `KeyboardEvent.code` of the same key ("" if browsers have none).
const KEYS: [(&str, &str); 132] = [
    ("Unknown", ""),
    ("ShiftLeft", "ShiftLeft"),
    ("ShiftRight", "ShiftRight"),
    ("ControlLeft", "ControlLeft"),
    ("RControl", "ControlRight"),
    ("LAlt", "AltLeft"),
    ("RAlt", "AltRight"),
    ("LWin", "MetaLeft"),
    ("WinRight", "MetaRight"),
    ("Menu", "ContextMenu"),
    ("F1", "F1"),
    ("F2", "F2"),
    ("F3", "F3"),
    ("F4", "F4"),
    ("F5", "F5"),
    ("F6", "F6"),
    ("F7", "F7"),
    ("F8", "F8"),
    ("F9", "F9"),
    ("F10", "F10"),
    ("F11", "F11"),
    ("F12", "F12"),
    ("F13", "F13"),
    ("F14", "F14"),
    ("F15", "F15"),
    ("F16", "F16"),
    ("F17", "F17"),
    ("F18", "F18"),
    ("F19", "F19"),
    ("F20", "F20"),
    ("F21", "F21"),
    ("F22", "F22"),
    ("F23", "F23"),
    ("F24", "F24"),
    ("F25", ""),
    ("F26", ""),
    ("F27", ""),
    ("F28", ""),
    ("F29", ""),
    ("F30", ""),
    ("F31", ""),
    ("F32", ""),
    ("F33", ""),
    ("F34", ""),
    ("F35", ""),
    ("Up", "ArrowUp"),
    ("Down", "ArrowDown"),
    ("Left", "ArrowLeft"),
    ("Right", "ArrowRight"),
    ("Enter", "Enter"),
    ("Escape", "Escape"),
    ("Space", "Space"),
    ("Tab", "Tab"),
    ("BackSpace", "Backspace"),
    ("Insert", "Insert"),
    ("Delete", "Delete"),
    ("PageUp", "PageUp"),
    ("PageDown", "PageDown"),
    ("Home", "Home"),
    ("End", "End"),
    ("CapsLock", "CapsLock"),
    ("ScrollLock", "ScrollLock"),
    ("PrintScreen", "PrintScreen"),
    ("Pause", "Pause"),
    ("NumLock", "NumLock"),
    ("Clear", "NumpadClear"),
    ("Sleep", "Sleep"),
    ("Keypad0", "Numpad0"),
    ("Keypad1", "Numpad1"),
    ("Keypad2", "Numpad2"),
    ("Keypad3", "Numpad3"),
    ("Keypad4", "Numpad4"),
    ("Keypad5", "Numpad5"),
    ("Keypad6", "Numpad6"),
    ("Keypad7", "Numpad7"),
    ("Keypad8", "Numpad8"),
    ("Keypad9", "Numpad9"),
    ("KeypadDivide", "NumpadDivide"),
    ("KeypadMultiply", "NumpadMultiply"),
    ("KeypadSubtract", "NumpadSubtract"),
    ("KeypadPlus", "NumpadAdd"),
    ("KeypadPeriod", "NumpadDecimal"),
    ("KeypadEnter", "NumpadEnter"),
    ("A", "KeyA"),
    ("B", "KeyB"),
    ("C", "KeyC"),
    ("D", "KeyD"),
    ("E", "KeyE"),
    ("F", "KeyF"),
    ("G", "KeyG"),
    ("H", "KeyH"),
    ("I", "KeyI"),
    ("J", "KeyJ"),
    ("K", "KeyK"),
    ("L", "KeyL"),
    ("M", "KeyM"),
    ("N", "KeyN"),
    ("O", "KeyO"),
    ("P", "KeyP"),
    ("Q", "KeyQ"),
    ("R", "KeyR"),
    ("S", "KeyS"),
    ("T", "KeyT"),
    ("U", "KeyU"),
    ("V", "KeyV"),
    ("W", "KeyW"),
    ("X", "KeyX"),
    ("Y", "KeyY"),
    ("Z", "KeyZ"),
    ("Number0", "Digit0"),
    ("Number1", "Digit1"),
    ("Number2", "Digit2"),
    ("Number3", "Digit3"),
    ("Number4", "Digit4"),
    ("Number5", "Digit5"),
    ("Number6", "Digit6"),
    ("Number7", "Digit7"),
    ("Number8", "Digit8"),
    ("Number9", "Digit9"),
    ("Grave", "Backquote"),
    ("Minus", "Minus"),
    ("Plus", "Equal"),
    ("BracketLeft", "BracketLeft"),
    ("BracketRight", "BracketRight"),
    ("Semicolon", "Semicolon"),
    ("Quote", "Quote"),
    ("Comma", "Comma"),
    ("Period", "Period"),
    ("Slash", "Slash"),
    ("BackSlash", "Backslash"),
    ("NonUSBackSlash", "IntlBackslash"),
    ("LastKey", ""),
];

fn key(number: i32) -> Option<(&'static str, &'static str)> {
    usize::try_from(number).ok().and_then(|number| KEYS.get(number)).copied()
}

/// `Key.ToString()`
pub fn key_name(number: i32) -> String {
    key(number).map_or_else(|| number.to_string(), |(name, _)| name.to_owned())
}

/// The `KeyboardEvent.code` of a key, or `None` when browsers don't report it.
pub fn key_code(number: i32) -> Option<&'static str> {
    key(number).map(|(_, code)| code).filter(|code| !code.is_empty())
}

/// The number of the key with this `KeyboardEvent.code`.
pub fn key_from_code(code: &str) -> Option<i32> {
    let number = KEYS.iter().position(|(_, of_key)| !code.is_empty() && *of_key == code)?;
    i32::try_from(number).ok()
}

/// `MouseButton.ToString()`. The numbers up to 4 are those of `MouseEvent.button`.
pub fn button_name(number: i32) -> String {
    match number {
        0 => "Left".to_owned(),
        1 => "Middle".to_owned(),
        2 => "Right".to_owned(),
        3..=11 => format!("Button{}", number - 2),
        12 => "LastButton".to_owned(),
        99 => "None".to_owned(),
        _ => number.to_string(),
    }
}
