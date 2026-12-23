//! ASCII FBX (6.x and 7.x), read into the same nodes as binary FBX.
//!
//! A node is `Name: value, value, ... { nodes }`, where arrays of version 7 are `*count { a: v,v,v }`. Values have no
//! types here, so they get those a binary file would have: whole numbers are `Int32`, or `Int64` if they don't fit,
//! other numbers `Double`, words of one letter `Bool` and longer ones strings. An object's name is `"Class::Name"`
//! and becomes `"Name\0\x01Class"`, as in binary files.

mod lexer;

use crate::document::{FbxDocument, MAX_DEPTH};
use crate::node::{FbxNode, FbxProperty, FbxValue};
use lexer::{Lexer, Token};
use sb_io::Result;

/// The version of a file that doesn't say.
const UNKNOWN_VERSION: i32 = 7100;

/// The NaN of .NET, which Rust gives the other sign.
const NAN: f64 = f64::from_bits(0xFFF8_0000_0000_0000);

pub fn read(data: &[u8]) -> Result<FbxDocument> {
    let text = String::from_utf8_lossy(data);
    let mut parser = Parser::new(&text)?;
    let nodes = parser.parse_nodes(0)?;

    let mut document = FbxDocument { nodes, ..FbxDocument::default() };
    let version = document.find("FBXHeaderExtension").and_then(|h| h.child_value("FBXVersion")?.as_i64());
    document.version = version.map_or(parser.lexer.comment_version.unwrap_or(UNKNOWN_VERSION), |v| v as i32);
    Ok(document)
}

struct Parser<'a> {
    lexer: Lexer<'a>,
    token: Token<'a>,
}

impl<'a> Parser<'a> {
    fn new(text: &'a str) -> Result<Self> {
        let mut lexer = Lexer::new(text);
        let token = lexer.next()?;
        Ok(Self { lexer, token })
    }

    fn advance(&mut self) -> Result<()> {
        self.token = self.lexer.next()?;
        Ok(())
    }

    /// The nodes up to the closing brace or, at depth 0, the end of the file.
    fn parse_nodes(&mut self, depth: usize) -> Result<Vec<FbxNode>> {
        let mut nodes = Vec::new();
        loop {
            let name = match self.token {
                Token::Name(name) => name,
                Token::End if depth == 0 => return Ok(nodes),
                Token::End => return Err(self.lexer.error("the file ends inside a { } block")),
                Token::Close if depth == 0 => return Err(self.lexer.error("'}' without a matching '{'")),
                Token::Close => {
                    self.advance()?;
                    return Ok(nodes);
                }
                ref other => return Err(self.lexer.error(format!("expected the name of a node, found {other}"))),
            };
            if depth == MAX_DEPTH {
                return Err(self.lexer.error(format!("nodes are nested more than {MAX_DEPTH} deep")));
            }
            self.advance()?;
            nodes.push(self.parse_node(name, depth)?);
        }
    }

    fn parse_node(&mut self, name: &str, depth: usize) -> Result<FbxNode> {
        let mut node = FbxNode::new(name);
        node.properties = self.parse_values()?;
        if self.token == Token::Open {
            self.advance()?;
            node.children = self.parse_nodes(depth + 1)?;
            node.empty_body = node.children.is_empty() && !node.properties.is_empty();
        }
        Ok(node)
    }

    fn parse_values(&mut self) -> Result<Vec<FbxProperty>> {
        // Some files of version 6 have a comma before the first value
        if self.token == Token::Comma {
            self.advance()?;
        }
        let mut values = Vec::new();
        while let Some(value) = self.parse_value()? {
            values.push(value);
            if self.token != Token::Comma {
                break;
            }
            self.advance()?;
        }
        Ok(values)
    }

    fn parse_value(&mut self) -> Result<Option<FbxProperty>> {
        let value = match &self.token {
            Token::Text(text) => FbxValue::String(binary_object_name(text)),
            Token::Word(word) => match word.as_bytes() {
                &[letter] => FbxValue::Bool(letter),
                _ => FbxValue::String((*word).to_owned()),
            },
            Token::Number(text) => match parse_whole(text) {
                Some(number) => i32::try_from(number).map_or(FbxValue::Int64(number), FbxValue::Int32),
                None => FbxValue::Double(self.parse_double(text)?),
            },
            &Token::Count(count) => return self.parse_array(count).map(|array| Some(array.into())),
            _ => return Ok(None),
        };
        self.advance()?;
        Ok(Some(value.into()))
    }

    /// The rest of `*count { a: v,v,v }`.
    fn parse_array(&mut self, count: &str) -> Result<FbxValue> {
        let count: i32 = count.parse().map_err(|_| self.lexer.error(format!("bad array count {count}")))?;
        self.advance()?;
        if self.token != Token::Open {
            return Err(self.lexer.error("expected '{' after an array count"));
        }
        self.advance()?;
        let array = match self.token {
            Token::Name("a") => {
                self.advance()?;
                self.parse_elements()?
            }
            Token::Name(other) => return Err(self.lexer.error(format!("expected 'a:' in an array, found '{other}:'"))),
            _ => FbxValue::Int32Array(Vec::new()),
        };
        if self.token != Token::Close {
            return Err(self.lexer.error(format!("expected '}}' at the end of an array, found {}", self.token)));
        }
        self.advance()?;

        let found = match &array {
            FbxValue::DoubleArray(values) => values.len(),
            FbxValue::Int64Array(values) => values.len(),
            FbxValue::Int32Array(values) => values.len(),
            _ => 0,
        };
        if found != count as usize {
            return Err(self.lexer.error(format!("an array says it has {count} values, but has {found}")));
        }
        Ok(array)
    }

    /// The numbers of an array, all as integers unless one of them isn't.
    fn parse_elements(&mut self) -> Result<FbxValue> {
        let mut integers = Vec::new();
        let mut doubles: Option<Vec<f64>> = None;
        while let Token::Number(text) = self.token {
            match (&mut doubles, parse_whole(text)) {
                (None, Some(number)) => integers.push(number),
                (None, None) => {
                    let mut numbers: Vec<f64> = integers.iter().map(|&v| v as f64).collect();
                    numbers.push(self.parse_double(text)?);
                    doubles = Some(numbers);
                }
                (Some(numbers), _) => numbers.push(self.parse_double(text)?),
            }
            self.advance()?;
            if self.token != Token::Comma {
                break;
            }
            self.advance()?;
        }
        if let Some(doubles) = doubles {
            return Ok(FbxValue::DoubleArray(doubles));
        }
        let small: Result<Vec<i32>, _> = integers.iter().map(|&v| i32::try_from(v)).collect();
        Ok(small.map_or(FbxValue::Int64Array(integers), FbxValue::Int32Array))
    }

    fn parse_double(&self, text: &str) -> Result<f64> {
        if let Ok(number) = text.parse::<f64>() {
            return Ok(if number.is_nan() { NAN } else { number });
        }
        // What Microsoft's C++ library writes: 1.#INF, -1.#INF, -1.#IND, 1.#QNAN
        let upper = text.to_ascii_uppercase();
        if upper.contains("INF") {
            Ok(if text.starts_with('-') { f64::NEG_INFINITY } else { f64::INFINITY })
        } else if upper.contains("IND") || upper.contains("NAN") {
            Ok(NAN)
        } else {
            Err(self.lexer.error(format!("bad number '{text}'")))
        }
    }
}

/// A number without a point and an exponent, if it fits 64 bits.
fn parse_whole(text: &str) -> Option<i64> {
    text.parse().ok()
}

/// `Model::Hips` becomes `Hips\0\x01Model`. Text that doesn't start with a class stays as it is.
fn binary_object_name(text: &str) -> String {
    match text.split_once("::") {
        Some((class, name)) if is_class(class) => format!("{name}{}{class}", crate::node::NAME_CLASS_SEPARATOR),
        _ => text.to_owned(),
    }
}

fn is_class(text: &str) -> bool {
    !text.is_empty() && text.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_')
}
