//! The expressions of an ESD: the test of a condition and the arguments of commands, as bytecode for a stack machine.

/// Ends every expression.
pub const END: u8 = 0xA1;

/// `1`: a transition that is always taken.
pub const ALWAYS: [u8; 2] = [0x41, END];

/// `0`: a transition that is never taken, the safe start for a new one.
pub const NEVER: [u8; 2] = [0x40, END];

/// Whether the machine that the state called is done.
pub const CALL_DONE: [u8; 4] = [0xB9, 0xBA, 0x96, END];

/// How deep an expression can be nested. The game's own reach a few dozen levels; without a limit, the bytes of a
/// damaged file could overflow the program's stack.
pub const MAX_DEPTH: usize = 500;

/// One node of an expression. It keeps what its bytes were, so encoding gives the same ones.
#[derive(Debug, Clone, PartialEq)]
pub enum Expr {
    /// One byte holds -64 to 63; `is_long` is the form with four bytes, which can hold those too.
    Int {
        value: i32,
        is_long: bool,
    },
    Float(f32),
    Double(f64),
    Text(String),
    /// The function, which is nearly always an [`Int`](Self::Int), then up to 6 arguments.
    Call(Vec<Expr>),
    Binary {
        op: u8,
        sides: Box<[Expr; 2]>,
    },
    /// Works on the value below it, or is a mark that doesn't change it.
    Unary {
        op: u8,
        value: Box<Expr>,
    },
    /// Puts a value on the stack: a register, or the state of a call.
    Leaf(u8),
}

/// A value to put in place of a literal.
#[derive(Debug, Clone, PartialEq)]
pub enum Literal {
    Int(i64),
    Real(f64),
    Text(String),
}

/// Ends the code of a part. The same call has it in one file and not in another.
pub const SEPARATOR: u8 = 0xA6;
/// Stops there when the value is false.
pub const STOP_IF_FALSE: u8 = 0xB7;
/// Reads an argument of the machine; the value below it is its place.
pub const MACHINE_ARG: u8 = 0xB8;
pub const CALL_STATUS: u8 = 0xB9;
pub const CALL_STATUS_DONE: u8 = 0xBA;
/// The first of the 8 ops that keep a value in a register.
pub const STORE: u8 = 0xA7;
/// The first of the 8 ops that read one.
pub const LOAD: u8 = 0xAF;

pub fn is_binary(op: u8) -> bool {
    matches!(op, 0x8C | 0x8E..=0x96 | 0x98 | 0x99)
}

/// 0x8D is a negation by ESDLang's table. No file of a game has it.
pub fn is_unary(op: u8) -> bool {
    matches!(op, 0x8D | 0x9A | SEPARATOR | STORE..=0xAE | STOP_IF_FALSE | MACHINE_ARG)
}

pub fn is_leaf(op: u8) -> bool {
    matches!(op, LOAD..=0xB6 | CALL_STATUS | CALL_STATUS_DONE)
}

pub fn binary_name(op: u8) -> &'static str {
    match op {
        0x8C => "+",
        0x8E => "-",
        0x8F => "*",
        0x90 => "/",
        0x91 => "<=",
        0x92 => ">=",
        0x93 => "<",
        0x94 => ">",
        0x95 => "==",
        0x96 => "!=",
        0x98 => "&&",
        0x99 => "||",
        _ => "?",
    }
}

impl Expr {
    /// In its shortest form.
    pub fn int(value: i32) -> Self {
        Self::Int { value, is_long: !(-64..=63).contains(&value) }
    }

    pub fn binary(op: u8, left: Self, right: Self) -> Self {
        Self::Binary { op, sides: Box::new([left, right]) }
    }

    pub fn unary(op: u8, value: Self) -> Self {
        Self::Unary { op, value: Box::new(value) }
    }

    /// The value that a new argument of a documented type gets: `0`, `0.0f` or `""`.
    pub fn default_of(arg_type: &str) -> Self {
        match arg_type {
            "float" => Self::Float(0.0),
            "string" => Self::Text(String::new()),
            _ => Self::int(0),
        }
    }

    /// `None` unless the bytes are exactly one value and the end.
    pub fn decode(code: &[u8]) -> Option<Self> {
        // With the depth of each
        let mut stack: Vec<(Self, usize)> = Vec::new();
        let mut rest = code;
        loop {
            let (&op, after) = rest.split_first()?;
            rest = after;
            if op == END {
                let (root, _) = stack.pop()?;
                return (stack.is_empty() && rest.is_empty()).then_some(root);
            }
            let mut take = |count: usize| {
                let (taken, after) = rest.split_at_checked(count)?;
                rest = after;
                Some(taken)
            };
            let operands = match op {
                0x84..=0x8A => usize::from(op - 0x84) + 1,
                _ if is_binary(op) => 2,
                _ if is_unary(op) => 1,
                _ => 0,
            };
            let operands = stack.split_off(stack.len().checked_sub(operands)?);
            let depth = 1 + operands.iter().map(|(_, depth)| *depth).max().unwrap_or(0);
            if depth > MAX_DEPTH {
                return None;
            }
            let mut operands: Vec<_> = operands.into_iter().map(|(operand, _)| operand).collect();
            let node = match op {
                ..0x80 => Self::Int { value: i32::from(op) - 64, is_long: false },
                0x80 => Self::Float(f32::from_le_bytes(take(4)?.try_into().ok()?)),
                0x81 => Self::Double(f64::from_le_bytes(take(8)?.try_into().ok()?)),
                0x82 => Self::Int { value: i32::from_le_bytes(take(4)?.try_into().ok()?), is_long: true },
                0x84..=0x8A => Self::Call(operands),
                0xA5 => {
                    let units = after.as_chunks().0.iter().map(|unit| u16::from_le_bytes(*unit));
                    let units: Vec<_> = units.take_while(|unit| *unit != 0).collect();
                    take(units.len() * 2 + 2)?;
                    Self::Text(String::from_utf16_lossy(&units))
                }
                _ if is_binary(op) => Self::Binary { op, sides: Box::new(operands.try_into().ok()?) },
                _ if is_unary(op) => Self::unary(op, operands.pop()?),
                _ if is_leaf(op) => Self::Leaf(op),
                _ => return None,
            };
            stack.push((node, depth));
        }
    }

    pub fn encode(&self) -> Vec<u8> {
        let mut code = Vec::new();
        self.write(&mut code);
        code.push(END);
        code
    }

    /// Without the end.
    pub(super) fn write(&self, code: &mut Vec<u8>) {
        match self {
            Self::Int { value, is_long: false } => code.push((value + 64) as u8),
            Self::Int { value, is_long: true } => {
                code.push(0x82);
                code.extend(value.to_le_bytes());
            }
            Self::Float(value) => {
                code.push(0x80);
                code.extend(value.to_le_bytes());
            }
            Self::Double(value) => {
                code.push(0x81);
                code.extend(value.to_le_bytes());
            }
            Self::Text(text) => {
                code.push(0xA5);
                code.extend(text.encode_utf16().chain([0]).flat_map(u16::to_le_bytes));
            }
            Self::Call(parts) => {
                parts.iter().for_each(|part| part.write(code));
                code.push(0x83 + parts.len() as u8);
            }
            Self::Binary { op, sides } => {
                sides.iter().for_each(|side| side.write(code));
                code.push(*op);
            }
            Self::Unary { op, value } => {
                value.write(code);
                code.push(*op);
            }
            Self::Leaf(op) => code.push(*op),
        }
    }

    /// The function of a call is the first.
    pub fn children(&self) -> &[Self] {
        match self {
            Self::Call(parts) => parts,
            Self::Binary { sides, .. } => &sides[..],
            Self::Unary { value, .. } => std::slice::from_ref(value),
            _ => &[],
        }
    }

    pub fn children_mut(&mut self) -> &mut [Self] {
        match self {
            Self::Call(parts) => parts,
            Self::Binary { sides, .. } => &mut sides[..],
            Self::Unary { value, .. } => std::slice::from_mut(value),
            _ => &mut [],
        }
    }

    pub fn is_literal(&self) -> bool {
        matches!(self, Self::Int { .. } | Self::Float(_) | Self::Double(_) | Self::Text(_))
    }

    /// The ID of the function that this calls. `None` for one that is computed.
    pub fn function_id(&self) -> Option<i32> {
        match self {
            Self::Call(parts) => match parts.first() {
                Some(Self::Int { value, .. }) => Some(*value),
                _ => None,
            },
            _ => None,
        }
    }

    /// The arguments of a call.
    pub fn call_args(&self) -> &[Self] {
        match self {
            Self::Call(parts) => parts.get(1..).unwrap_or_default(),
            _ => &[],
        }
    }

    /// The node below the marks that don't change the value.
    pub fn strip(&self) -> &Self {
        let mut node = self;
        while let Self::Unary { op: SEPARATOR | STOP_IF_FALSE, value } = node {
            node = value;
        }
        node
    }

    /// The value of a whole number, also below marks.
    pub fn constant(&self) -> Option<i64> {
        match self.strip() {
            Self::Int { value, .. } => Some((*value).into()),
            _ => None,
        }
    }

    /// Every call, the outer ones first.
    pub fn calls(&self) -> Vec<&Self> {
        let mut found = Vec::new();
        let mut open = vec![self];
        while let Some(node) = open.pop() {
            if matches!(node, Self::Call(_)) {
                found.push(node);
            }
            open.extend(node.children().iter().rev());
        }
        found
    }

    /// The node at a path: the index of a child, of a child of that, and so on.
    pub fn at(&self, path: &[usize]) -> Option<&Self> {
        path.iter().try_fold(self, |node, index| node.children().get(*index))
    }

    pub fn at_mut(&mut self, path: &[usize]) -> Option<&mut Self> {
        path.iter().try_fold(self, |node, index| node.children_mut().get_mut(*index))
    }

    /// The literals that can be edited, with their paths. Not the function of a call or the place of a machine's
    /// argument: those say what is called or read.
    pub fn literals(&self) -> impl Iterator<Item = (&Self, Vec<usize>)> {
        let mut open = vec![(self, Vec::new())];
        // One by one: together, the paths can be 2000 times as large as the code
        std::iter::from_fn(move || {
            while let Some((node, path)) = open.pop() {
                let first = match node {
                    Self::Unary { op: MACHINE_ARG, .. } => continue,
                    Self::Call(_) => 1,
                    _ => 0,
                };
                for (index, child) in node.children().iter().enumerate().skip(first).rev() {
                    open.push((child, [&path[..], &[index]].concat()));
                }
                if node.is_literal() {
                    return Some((node, path));
                }
            }
            None
        })
    }

    /// Without the names of the catalogue: `f15(10002855) != 1`. Separators are left out.
    pub fn text(&self) -> String {
        match self {
            Self::Int { value, .. } => value.to_string(),
            Self::Float(value) => format!("{}f", up_to_3_decimals((*value).into())),
            Self::Double(value) => up_to_3_decimals(*value),
            Self::Text(text) => format!("\"{text}\""),
            Self::Leaf(CALL_STATUS) => "CallStatus".to_owned(),
            Self::Leaf(CALL_STATUS_DONE) => "CallDone".to_owned(),
            Self::Leaf(op) => format!("r{}", op.wrapping_sub(LOAD)),
            Self::Call(parts) => {
                let args: Vec<_> = self.call_args().iter().map(Self::text).collect();
                let name = match (self.function_id(), parts.first()) {
                    (Some(id), _) => format!("f{id}"),
                    (None, Some(function)) => format!("call[{}]", function.text()),
                    (None, None) => "?".to_owned(),
                };
                format!("{name}({})", args.join(", "))
            }
            Self::Binary { op, sides } => {
                let side = |side: &Self| match side.strip() {
                    Self::Binary { .. } => format!("({})", side.text()),
                    _ => side.text(),
                };
                format!("{} {} {}", side(&sides[0]), binary_name(*op), side(&sides[1]))
            }
            Self::Unary { op, value } => {
                let value = value.text();
                match *op {
                    SEPARATOR | STOP_IF_FALSE => value,
                    STORE..=0xAE => format!("(r{} = {value})", op - STORE),
                    MACHINE_ARG => format!("arg[{value}]"),
                    _ => format!("op{op:02X}({value})"),
                }
            }
        }
    }
}

/// The expression with another value for the literal at a path. `None` when there is no literal of that kind, or the number
/// is out of range or the text has a character that would end it.
pub fn set_literal(code: &[u8], path: &[usize], value: Literal) -> Option<Vec<u8>> {
    let mut root = Expr::decode(code)?;
    let node = root.at_mut(path)?;
    *node = match (&*node, value) {
        (Expr::Int { is_long, .. }, Literal::Int(value)) => {
            let value = i32::try_from(value).ok()?;
            // Not made shorter: the edit changes only the value
            Expr::Int { value, is_long: *is_long || !(-64..=63).contains(&value) }
        }
        (Expr::Float(_), Literal::Real(value)) => Expr::Float(value as f32),
        (Expr::Double(_), Literal::Real(value)) => Expr::Double(value),
        (Expr::Text(_), Literal::Text(text)) if !text.contains('\0') => Expr::Text(text),
        _ => return None,
    };
    Some(root.encode())
}

/// `ToString("0.###")` of C#, which first rounds to 15 digits.
fn up_to_3_decimals(value: f64) -> String {
    if value.is_nan() {
        return "NaN".to_owned();
    }
    let sign = if value.is_sign_negative() { "-" } else { "" };
    if value.is_infinite() {
        return format!("{sign}Infinity");
    }
    let text = format!("{:.14e}", value.abs());
    let (mantissa, exponent) = text.split_once('e').unwrap_or((&text, "0"));
    let mut digits: Vec<u8> = mantissa.bytes().filter(u8::is_ascii_digit).map(|digit| digit - b'0').collect();
    // How many digits are before the point
    let mut whole = exponent.parse::<i32>().unwrap_or(0) + 1;
    let kept = usize::try_from(whole + 3).unwrap_or(0);
    if whole + 3 < 0 {
        digits.clear();
    } else if kept < digits.len() {
        let rounds_up = digits[kept] >= 5;
        digits.truncate(kept);
        if rounds_up {
            while digits.last() == Some(&9) {
                digits.pop();
            }
            match digits.last_mut() {
                Some(last) => *last += 1,
                None => {
                    digits.push(1);
                    whole += 1;
                }
            }
        }
    }
    while digits.last() == Some(&0) {
        digits.pop();
    }
    let digit = |index: i32| {
        usize::try_from(index).ok().and_then(|index| digits.get(index)).map_or('0', |d| (d + b'0') as char)
    };
    let before: String = if digits.is_empty() || whole <= 0 { "0".to_owned() } else { (0..whole).map(digit).collect() };
    let decimals = (digits.len() as i32 - whole).clamp(0, 3);
    if digits.is_empty() || decimals == 0 {
        return format!("{sign}{before}");
    }
    let after: String = (0..decimals).map(|index| digit(whole + index)).collect();
    format!("{sign}{before}.{after}")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn round_trip(code: &[u8]) -> Expr {
        let expr = Expr::decode(code).expect("it decodes");
        assert_eq!(expr.encode(), code);
        expr
    }

    #[test]
    fn code_keeps_its_bytes() {
        assert_eq!(round_trip(&ALWAYS), Expr::int(1));
        assert_eq!(round_trip(&NEVER), Expr::int(0));
        assert_eq!(round_trip(&CALL_DONE).text(), "CallStatus != CallDone");
        // f15(5, 1000000) == 1 with a separator, and a number that didn't need four bytes
        let code = [0x4F, 0x45, 0x82, 0x40, 0x42, 0x0F, 0, 0x86, 0xA6, 0x82, 1, 0, 0, 0, 0x95, 0xB7, 0xA1];
        let expr = round_trip(&code);
        assert_eq!(expr.text(), "f15(5, 1000000) == 1");
        assert_eq!(expr.calls().len(), 1);
        assert_eq!(expr.calls()[0].function_id(), Some(15));
        let paths: Vec<_> = expr.literals().map(|(_, path)| path).collect();
        assert_eq!(paths, [vec![0, 0, 0, 1], vec![0, 0, 0, 2], vec![0, 1]]);
        let text = [0xA5, b'a', 0, 0xE4, 0, 0, 0, 0xA1];
        assert_eq!(round_trip(&text), Expr::Text("aä".to_owned()));
    }

    #[test]
    fn damaged_code_is_refused() {
        for code in
            [&[][..], &[0x41], &[0xA1], &[0x41, 0x41, 0xA1], &[0x41, 0xA1, 0], &[0x95, 0xA1], &[0x41, 0x85, 0xA1]]
        {
            assert_eq!(Expr::decode(code), None, "{code:x?}");
        }
        for code in [&[0x80, 0, 0, 0][..], &[0xA5, 0x41, 0, 0], &[0xA5, 0, 0], &[0xA5], &[0x97, 0xA1], &[0xFF, 0xA1]] {
            assert_eq!(Expr::decode(code), None, "{code:x?}");
        }
        let nested = |depth: usize| [&[0x41][..], &vec![SEPARATOR; depth - 1], &[END]].concat();
        round_trip(&nested(MAX_DEPTH));
        assert_eq!(Expr::decode(&nested(MAX_DEPTH + 1)), None);
    }

    #[test]
    fn a_literal_keeps_its_form_when_it_can() {
        assert_eq!(set_literal(&[0x41, END], &[], Literal::Int(63)), Some(vec![0x7F, END]));
        assert_eq!(set_literal(&[0x41, END], &[], Literal::Int(64)), Some(vec![0x82, 64, 0, 0, 0, END]));
        assert_eq!(set_literal(&[0x82, 64, 0, 0, 0, END], &[], Literal::Int(1)), Some(vec![0x82, 1, 0, 0, 0, END]));
        assert_eq!(set_literal(&[0x41, END], &[], Literal::Int(1 << 40)), None);
        assert_eq!(set_literal(&[0x41, END], &[], Literal::Real(1.0)), None);
        assert_eq!(set_literal(&[0x41, END], &[0], Literal::Int(1)), None);
    }

    #[test]
    fn numbers_have_up_to_3_decimals() {
        let cases = [
            (0.0, "0"),
            (-0.0, "-0"),
            (1.0, "1"),
            (0.5, "0.5"),
            (0.0005, "0.001"),
            (0.00049, "0"),
            (-0.0001, "-0"),
            (0.00001, "0"),
            (1.2345, "1.235"),
            (0.9996, "1"),
            (9.9999, "10"),
            (99.95, "99.95"),
            (123456.7891, "123456.789"),
            (1e20, "100000000000000000000"),
            (0.1f32.into(), "0.1"),
            (0.0123, "0.012"),
            (f64::NEG_INFINITY, "-Infinity"),
        ];
        for (value, text) in cases {
            assert_eq!(up_to_3_decimals(value), text, "{value}");
        }
    }
}
