use super::{Class, ClassTable};
use sb_io::{Error, Reader, Result, Writer};
use serde::{Deserialize, Serialize};
use std::fmt;

/// An expression a trigger waits for.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Evaluatable {
    pub class_version: Option<i32>,
    pub body: EvaluatableBody,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type")]
pub enum EvaluatableBody {
    Constant {
        value: i32,
    },
    /// Refers to an argument of the effect.
    Evaluatable2 {
        unk00: i32,
        arg_index: i32,
    },
    /// Refers to an argument of the effect.
    Evaluatable3 {
        unk00: i32,
        arg_index: i32,
    },
    CurrentTick,
    TotalTick,
    Binary {
        operator: BinaryOperator,
        left: Box<Evaluatable>,
        right: Box<Evaluatable>,
    },
    Not {
        operand: Box<Evaluatable>,
    },
    ChildExists,
    ParentExists,
    DistanceFromCamera,
    EmittersStopped,
}

/// The values are the opcodes in the file.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum BinaryOperator {
    And = 8,
    Or = 9,
    GE = 10,
    GT = 11,
    LE = 12,
    LT = 13,
    EQ = 14,
    NE = 15,
}

impl BinaryOperator {
    fn symbol(self) -> &'static str {
        match self {
            Self::And => "&&",
            Self::Or => "||",
            Self::GE => ">=",
            Self::GT => ">",
            Self::LE => "<=",
            Self::LT => "<",
            Self::EQ => "==",
            Self::NE => "!=",
        }
    }
}

impl From<EvaluatableBody> for Evaluatable {
    fn from(body: EvaluatableBody) -> Self {
        Self { class_version: None, body }
    }
}

impl EvaluatableBody {
    pub fn binary(operator: BinaryOperator, left: impl Into<Evaluatable>, right: impl Into<Evaluatable>) -> Self {
        Self::Binary { operator, left: Box::new(left.into()), right: Box::new(right.into()) }
    }

    pub fn not(operand: impl Into<Evaluatable>) -> Self {
        Self::Not { operand: Box::new(operand.into()) }
    }

    pub fn opcode(&self) -> i32 {
        match self {
            Self::Constant { .. } => 1,
            Self::Evaluatable2 { .. } => 2,
            Self::Evaluatable3 { .. } => 3,
            Self::CurrentTick => 4,
            Self::TotalTick => 5,
            Self::Binary { operator, .. } => *operator as i32,
            Self::Not { .. } => 20,
            Self::ChildExists => 21,
            Self::ParentExists => 22,
            Self::DistanceFromCamera => 23,
            Self::EmittersStopped => 24,
        }
    }
}

impl Evaluatable {
    pub(super) fn read(br: &mut Reader, classes: &mut ClassTable) -> Result<Self> {
        classes.nested(|classes| {
            classes.read_object(br, Class::Evaluatable, |br, classes, version| {
                Ok(Self { class_version: Some(version), body: EvaluatableBody::read(br, classes)? })
            })
        })
    }

    pub(super) fn add_classes(&self, classes: &mut ClassTable) -> Result<()> {
        classes.add(Class::Evaluatable);
        classes.nested(|classes| match &self.body {
            EvaluatableBody::Binary { left, right, .. } => {
                left.add_classes(classes)?;
                right.add_classes(classes)
            }
            EvaluatableBody::Not { operand } => operand.add_classes(classes),
            _ => Ok(()),
        })
    }

    pub(super) fn write(&self, bw: &mut Writer, classes: &ClassTable) -> Result<()> {
        classes.write_object(bw, Class::Evaluatable, self.class_version, |bw, _| self.body.write(bw, classes))
    }
}

impl EvaluatableBody {
    fn read(br: &mut Reader, classes: &mut ClassTable) -> Result<Self> {
        let opcode = br.read_i32()?;
        // The type of the value: 1 for operators, 3 for the rest
        br.assert_i32(&[if matches!(opcode, 8..=15 | 20) { 1 } else { 3 }])?;
        let operator = match opcode {
            1 => return Ok(Self::Constant { value: br.read_i32()? }),
            2 => return Ok(Self::Evaluatable2 { unk00: br.read_i32()?, arg_index: br.read_i32()? }),
            3 => return Ok(Self::Evaluatable3 { unk00: br.read_i32()?, arg_index: br.read_i32()? }),
            4 => return Ok(Self::CurrentTick),
            5 => return Ok(Self::TotalTick),
            8 => BinaryOperator::And,
            9 => BinaryOperator::Or,
            10 => BinaryOperator::GE,
            11 => BinaryOperator::GT,
            12 => BinaryOperator::LE,
            13 => BinaryOperator::LT,
            14 => BinaryOperator::EQ,
            15 => BinaryOperator::NE,
            20 => return Ok(Self::Not { operand: Box::new(Evaluatable::read(br, classes)?) }),
            21 => return Ok(Self::ChildExists),
            22 => return Ok(Self::ParentExists),
            23 => return Ok(Self::DistanceFromCamera),
            24 => return Ok(Self::EmittersStopped),
            _ => return Err(Error::invalid_data(format!("Unknown evaluatable opcode: {opcode}"))),
        };
        // The right side comes first
        let right = Evaluatable::read(br, classes)?;
        let left = Evaluatable::read(br, classes)?;
        Ok(Self::binary(operator, left, right))
    }

    fn write(&self, bw: &mut Writer, classes: &ClassTable) -> Result<()> {
        bw.write_i32(self.opcode());
        bw.write_i32(if matches!(self, Self::Binary { .. } | Self::Not { .. }) { 1 } else { 3 });
        match self {
            Self::Constant { value } => bw.write_i32(*value),
            Self::Evaluatable2 { unk00, arg_index } | Self::Evaluatable3 { unk00, arg_index } => {
                bw.write_i32s(&[*unk00, *arg_index]);
            }
            Self::Binary { left, right, .. } => {
                right.write(bw, classes)?;
                left.write(bw, classes)?;
            }
            Self::Not { operand } => operand.write(bw, classes)?,
            Self::CurrentTick
            | Self::TotalTick
            | Self::ChildExists
            | Self::ParentExists
            | Self::DistanceFromCamera
            | Self::EmittersStopped => {}
        }
        Ok(())
    }
}

impl fmt::Display for Evaluatable {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        self.body.fmt(f)
    }
}

impl fmt::Display for EvaluatableBody {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        match self {
            Self::Constant { value } => write!(f, "{value}"),
            Self::Evaluatable2 { unk00, arg_index } => write!(f, "{{2: {unk00}, {arg_index}}}"),
            Self::Evaluatable3 { unk00, arg_index } => write!(f, "{{3: {unk00}, {arg_index}}}"),
            Self::CurrentTick => f.write_str("CurrentTick"),
            Self::TotalTick => f.write_str("TotalTick"),
            Self::Binary { operator, left, right } => write!(f, "({left}) {} ({right})", operator.symbol()),
            Self::Not { operand } => write!(f, "!({operand})"),
            Self::ChildExists => f.write_str("ChildExists"),
            Self::ParentExists => f.write_str("ParentExists"),
            Self::DistanceFromCamera => f.write_str("DistanceFromCamera"),
            Self::EmittersStopped => f.write_str("EmittersStopped"),
        }
    }
}
