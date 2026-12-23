undef $/; $_ = <STDIN>;
s{    Space,\n\}\n}{    Space,
\}

impl CharClass {
    pub(super) fn is_letter(self) -> bool {
        matches!(self, Self::Letter | Self::Uppercase | Self::Lowercase)
    }

    pub(super) fn is_letter_or_digit(self) -> bool {
        self.is_letter() || self == Self::Digit
    }
}
} or die;
s{enum CharClass}{pub(super) enum CharClass} or die;
s{fn class\(unit}{/// The class of a UTF-16 unit; `Other` for half a character.\npub(super) fn class(unit} or die;
s{/// `char.IsLetter`\n.*?(/// `char.ToUpperInvariant`)}{/// `char.IsLetter`
pub fn is_letter(c: char) -> bool {
    class_of(c).is_letter()
}

/// `char.IsDigit`, and `\\d` in a regular expression: the decimal digits of any script, such as '１'
pub fn is_digit(c: char) -> bool {
    class_of(c) == CharClass::Digit
}

/// `char.IsLetterOrDigit`
pub fn is_letter_or_digit(c: char) -> bool {
    class_of(c).is_letter_or_digit()
}

/// `char.IsWhiteSpace`
pub fn is_white_space(c: char) -> bool {
    class_of(c) == CharClass::Space
}

/// `char.IsUpper`
pub fn is_upper(c: char) -> bool {
    class_of(c) == CharClass::Uppercase
}

/// `char.IsLower`
pub fn is_lower(c: char) -> bool {
    class_of(c) == CharClass::Lowercase
}

$1}s or die;
s{upper case. Rust's own}{upper case. Code that\n//! looks at names in a script must use these: Rust's own} or die;
print;
