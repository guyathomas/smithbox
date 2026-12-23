//! llex.c: splits the source into tokens. Characters are the bytes of the source, and only ASCII ones are letters,
//! white space or control characters: the DLL never leaves the "C" locale.

use super::object::{chunkid, str2d};
use super::{CompileError, Result, TString, MAX_INT};

/// A token, with its value if it has one (`SemInfo`).
#[derive(Debug, Clone, PartialEq)]
pub(super) enum Token {
    /// A token of a single character, which can also be one that means nothing to Lua.
    Char(u8),
    // Reserved words
    And,
    Break,
    Do,
    Else,
    ElseIf,
    End,
    False,
    For,
    Function,
    If,
    In,
    Local,
    Nil,
    Not,
    Or,
    Repeat,
    Return,
    Then,
    True,
    Until,
    While,
    // Other tokens
    Name(TString),
    Concat,
    Dots,
    Eq,
    Ge,
    Le,
    Ne,
    Number(f64),
    String(TString),
    Eos,
}

const RESERVED: [(&[u8], Token); 21] = [
    (b"and", Token::And),
    (b"break", Token::Break),
    (b"do", Token::Do),
    (b"else", Token::Else),
    (b"elseif", Token::ElseIf),
    (b"end", Token::End),
    (b"false", Token::False),
    (b"for", Token::For),
    (b"function", Token::Function),
    (b"if", Token::If),
    (b"in", Token::In),
    (b"local", Token::Local),
    (b"nil", Token::Nil),
    (b"not", Token::Not),
    (b"or", Token::Or),
    (b"repeat", Token::Repeat),
    (b"return", Token::Return),
    (b"then", Token::Then),
    (b"true", Token::True),
    (b"until", Token::Until),
    (b"while", Token::While),
];

/// How messages show a token (`luaX_token2str`).
pub(super) fn token2str(token: &Token) -> Vec<u8> {
    let text: &[u8] = match token {
        Token::Char(c) => &[*c],
        Token::Name(_) => b"*name",
        Token::Concat => b"..",
        Token::Dots => b"...",
        Token::Eq => b"==",
        Token::Ge => b">=",
        Token::Le => b"<=",
        Token::Ne => b"~=",
        Token::Number(_) => b"*number",
        Token::String(_) => b"*string",
        Token::Eos => b"<eof>",
        word => RESERVED.iter().find(|(_, t)| t == word).map_or(b"", |(name, _)| name),
    };
    text.to_vec()
}

/// C's isspace, which knows one character more than `is_ascii_whitespace`: the vertical tab.
fn is_space(c: u8) -> bool {
    c == 0x0B || c.is_ascii_whitespace()
}

pub(super) struct LexState<'a> {
    /// The current character, `None` at the end of the source (`EOZ`).
    current: Option<u8>,
    /// The source after it.
    z: &'a [u8],
    /// The line of the current character.
    pub linenumber: i32,
    /// The line of the last token that was taken.
    pub lastline: i32,
    /// The current token.
    pub t: Token,
    pub lookahead: Option<Token>,
    /// The text of the last string or number as read so far, for messages. A string has its escapes replaced.
    buff: Vec<u8>,
    /// The chunk's name.
    source: &'a [u8],
}

impl<'a> LexState<'a> {
    pub fn new(z: &'a [u8], source: &'a [u8]) -> Self {
        let mut ls = Self {
            current: None,
            z,
            linenumber: 1,
            lastline: 1,
            t: Token::Eos,
            lookahead: None,
            buff: Vec::new(),
            source,
        };
        ls.next();
        // Skips the first line, but leaves its end
        if ls.current == Some(b'#') {
            ls.skip_line();
        }
        ls
    }

    fn next(&mut self) {
        self.current = self.z.split_off_first().copied();
    }

    fn skip_line(&mut self) {
        while !matches!(self.current, None | Some(b'\n')) {
            self.next();
        }
    }

    fn save_and_next(&mut self) {
        self.buff.extend(self.current);
        self.next();
    }

    pub fn checklimit(&self, val: i32, limit: i32, msg: &str) -> Result<()> {
        if val > limit {
            return Err(self.syntaxerror(format!("too many {msg} (limit={limit})")));
        }
        Ok(())
    }

    fn error(&self, s: &[u8], token: &[u8]) -> Box<CompileError> {
        let place = format!(":{}: ", self.linenumber);
        CompileError::new([&chunkid(self.source), place.as_bytes(), s, b" near `", token, b"'"].concat())
    }

    /// An error at the current token.
    pub fn syntaxerror(&self, msg: impl AsRef<[u8]>) -> Box<CompileError> {
        match &self.t {
            Token::Name(name) => self.error(msg.as_ref(), name),
            Token::String(_) | Token::Number(_) => self.lexerror(msg.as_ref()),
            token => self.error(msg.as_ref(), &token2str(token)),
        }
    }

    /// An error in the text that was read last, which stops at a zero: a C string to Lua.
    fn lexerror(&self, s: &[u8]) -> Box<CompileError> {
        self.error(s, super::c_string(&self.buff))
    }

    fn eof_error(&self, s: &[u8]) -> Box<CompileError> {
        self.error(s, &token2str(&Token::Eos))
    }

    fn inclinenumber(&mut self) -> Result<()> {
        self.next(); // Skips the '\n'
        self.linenumber += 1;
        self.checklimit(self.linenumber, MAX_INT, "lines in a chunk")
    }

    fn readname(&mut self) {
        self.buff.clear();
        while self.current.is_some_and(|c| c.is_ascii_alphanumeric() || c == b'_') {
            self.save_and_next();
        }
    }

    fn read_digits(&mut self) {
        while self.current.is_some_and(|c| c.is_ascii_digit()) {
            self.save_and_next();
        }
    }

    /// `comma` when the point was read already.
    fn read_numeral(&mut self, comma: bool) -> Result<Token> {
        self.buff.clear();
        if comma {
            self.buff.push(b'.');
        }
        self.read_digits();
        if self.current == Some(b'.') {
            self.save_and_next();
            if self.current == Some(b'.') {
                self.save_and_next();
                return Err(self.lexerror(b"ambiguous syntax (decimal point x string concatenation)"));
            }
        }
        self.read_digits();
        if let Some(b'e' | b'E') = self.current {
            self.save_and_next();
            if let Some(b'+' | b'-') = self.current {
                self.save_and_next();
            }
            self.read_digits();
        }
        match str2d(&self.buff) {
            Some(r) => Ok(Token::Number(r)),
            None => Err(self.lexerror(b"malformed number")),
        }
    }

    /// Reads a long string or comment from its second '[' into the buffer, brackets included.
    fn read_long_string(&mut self, comment: bool) -> Result<()> {
        let mut cont = 0usize;
        self.buff.clear();
        self.buff.push(b'[');
        self.save_and_next();
        if self.current == Some(b'\n') {
            self.inclinenumber()?;
        }
        loop {
            match self.current {
                None if comment => return Err(self.eof_error(b"unfinished long comment")),
                None => return Err(self.eof_error(b"unfinished long string")),
                Some(b'[') => {
                    self.save_and_next();
                    if self.current == Some(b'[') {
                        cont += 1;
                        self.save_and_next();
                    }
                }
                Some(b']') => {
                    self.save_and_next();
                    if self.current == Some(b']') {
                        if cont == 0 {
                            break;
                        }
                        cont -= 1;
                        self.save_and_next();
                    }
                }
                Some(b'\n') => {
                    self.buff.push(b'\n');
                    self.inclinenumber()?;
                    if comment {
                        self.buff.clear(); // Nothing needs it
                    }
                }
                _ => self.save_and_next(),
            }
        }
        self.save_and_next(); // Skips the second ']'
        Ok(())
    }

    /// The string in the buffer, without its delimiters.
    fn string(&self, delimiter: usize) -> Token {
        let end = self.buff.len().saturating_sub(delimiter);
        Token::String(self.buff.get(delimiter..end).unwrap_or_default().into())
    }

    fn read_string(&mut self, del: u8) -> Result<Token> {
        self.buff.clear();
        self.save_and_next();
        while self.current != Some(del) {
            match self.current {
                None => return Err(self.eof_error(b"unfinished string")),
                Some(b'\n') => return Err(self.lexerror(b"unfinished string")),
                Some(b'\\') => {
                    self.next(); // Doesn't save the '\'
                    let escaped = match self.current {
                        Some(b'a') => 0x07,
                        Some(b'b') => 0x08,
                        Some(b'f') => 0x0C,
                        Some(b'n') => b'\n',
                        Some(b'r') => b'\r',
                        Some(b't') => b'\t',
                        Some(b'v') => 0x0B,
                        Some(b'\n') => {
                            self.buff.push(b'\n');
                            self.inclinenumber()?;
                            continue;
                        }
                        // The next round ends with the error
                        None => continue,
                        Some(c) if !c.is_ascii_digit() => c, // Such as \\, \", \' and \?
                        Some(_) => {
                            self.read_decimal_escape()?;
                            continue;
                        }
                    };
                    self.buff.push(escaped);
                    self.next();
                }
                _ => self.save_and_next(),
            }
        }
        self.save_and_next(); // Skips the delimiter
        Ok(self.string(1))
    }

    /// The up to three digits of a "\ddd".
    fn read_decimal_escape(&mut self) -> Result<()> {
        let mut c = 0;
        for _ in 0..3 {
            let Some(digit @ b'0'..=b'9') = self.current else { break };
            c = 10 * c + u32::from(digit - b'0');
            self.next();
        }
        match u8::try_from(c) {
            Ok(c) => self.buff.push(c),
            Err(_) => return Err(self.lexerror(b"escape sequence too large")),
        }
        Ok(())
    }

    /// The token `long` if '=' follows the current character, else that character.
    fn operator(&mut self, c: u8, long: Token) -> Token {
        self.next();
        if self.current != Some(b'=') {
            return Token::Char(c);
        }
        self.next();
        long
    }

    pub fn lex(&mut self) -> Result<Token> {
        loop {
            let Some(c) = self.current else { return Ok(Token::Eos) };
            match c {
                b'\n' => self.inclinenumber()?,
                b'-' => {
                    self.next();
                    if self.current != Some(b'-') {
                        return Ok(Token::Char(b'-'));
                    }
                    // Else is a comment
                    self.next();
                    let mut long = false;
                    if self.current == Some(b'[') {
                        self.next();
                        long = self.current == Some(b'[');
                    }
                    if long {
                        self.read_long_string(true)?;
                    } else {
                        self.skip_line();
                    }
                }
                b'[' => {
                    self.next();
                    if self.current != Some(b'[') {
                        return Ok(Token::Char(b'['));
                    }
                    self.read_long_string(false)?;
                    return Ok(self.string(2));
                }
                b'=' => return Ok(self.operator(c, Token::Eq)),
                b'<' => return Ok(self.operator(c, Token::Le)),
                b'>' => return Ok(self.operator(c, Token::Ge)),
                b'~' => return Ok(self.operator(c, Token::Ne)),
                b'"' | b'\'' => return self.read_string(c),
                b'.' => {
                    self.next();
                    match self.current {
                        Some(b'.') => {
                            self.next();
                            if self.current != Some(b'.') {
                                return Ok(Token::Concat);
                            }
                            self.next();
                            return Ok(Token::Dots);
                        }
                        Some(b'0'..=b'9') => return self.read_numeral(true),
                        _ => return Ok(Token::Char(b'.')),
                    }
                }
                _ if is_space(c) => self.next(),
                b'0'..=b'9' => return self.read_numeral(false),
                _ if c.is_ascii_alphabetic() || c == b'_' => {
                    self.readname();
                    let reserved = RESERVED.iter().find(|(name, _)| *name == self.buff);
                    return Ok(match reserved {
                        Some((_, token)) => token.clone(),
                        None => Token::Name(self.buff.as_slice().into()),
                    });
                }
                _ if c.is_ascii_control() => {
                    return Err(self.error(b"invalid control char", format!("char({c})").as_bytes()));
                }
                _ => {
                    self.next();
                    return Ok(Token::Char(c)); // Single characters such as + and /
                }
            }
        }
    }
}
