use serde::Serialize;
use ts_rs::TS;

/// What an operation is for.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, TS)]
#[ts(rename = "MassEditOperationKind")]
pub enum OperationKind {
    /// The first word of a command: `clear`, `newvar`.
    Global,
    /// Rows: `copy`, `paste`.
    Row,
    /// The value of a field: `+`, `replace`.
    Field,
    /// The value of a variable.
    Variable,
    /// Gives an argument its value: `self`, `vanilla`, `average`.
    Argument,
}

/// An operation or a function for arguments, for completing what is typed and for help. The texts are localization keys.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OperationHelp {
    pub kind: OperationKind,
    pub name: &'static str,
    /// What each argument is.
    pub args: &'static [&'static str],
    pub text: &'static str,
    /// C# shows it only when there are params of other projects to compare with.
    pub for_others: bool,
}

/// Every operation, in the order of the C#. Those for fields are there again for variables.
pub fn help() -> Vec<OperationHelp> {
    let for_variables = FIELD.iter().map(|help| OperationHelp { kind: OperationKind::Variable, ..help.clone() });
    [GLOBAL, ROW, FIELD].into_iter().flatten().cloned().chain(for_variables).chain(ARGUMENT.iter().cloned()).collect()
}

pub(super) fn find(operations: &'static [OperationHelp], name: &str) -> Option<&'static OperationHelp> {
    operations.iter().find(|operation| operation.name == name)
}

const fn operation(
    kind: OperationKind,
    name: &'static str,
    args: &'static [&'static str],
    text: &'static str,
) -> OperationHelp {
    OperationHelp { kind, name, args, text, for_others: false }
}

const fn global(name: &'static str, args: &'static [&'static str], text: &'static str) -> OperationHelp {
    operation(OperationKind::Global, name, args, text)
}

const fn row(name: &'static str, args: &'static [&'static str], text: &'static str) -> OperationHelp {
    operation(OperationKind::Row, name, args, text)
}

const fn field(name: &'static str, args: &'static [&'static str], text: &'static str) -> OperationHelp {
    operation(OperationKind::Field, name, args, text)
}

const fn argument(name: &'static str, args: &'static [&'static str], text: &'static str) -> OperationHelp {
    operation(OperationKind::Argument, name, args, text)
}

const fn for_others(name: &'static str, args: &'static [&'static str], text: &'static str) -> OperationHelp {
    OperationHelp { kind: OperationKind::Argument, name, args, text, for_others: true }
}

pub(super) const GLOBAL: &[OperationHelp] = &[
    global("clear", &[], "PARAM_GlobalOp_Clear_TT"),
    global("newvar", &["PARAM_GlobalOp_NewVar_Hint_1", "PARAM_GlobalOp_NewVar_Hint_2"], "PARAM_GlobalOp_NewVar_TT"),
    global("clearvars", &[], "PARAM_GlobalOp_ClearVars_Hint"),
];

pub(super) const ROW: &[OperationHelp] = &[
    row("copy", &[], "PARAM_RowOp_Copy_TT"),
    row("copyN", &["PARAM_RowOp_CopyN_Hint_1"], "PARAM_RowOp_CopyN_TT"),
    row("paste", &[], "PARAM_RowOp_Paste_TT"),
];

pub(super) const FIELD: &[OperationHelp] = &[
    field("=", &["PARAM_CellOp_Equals_Hint_1"], "PARAM_CellOp_Equals_TT"),
    field("+", &["PARAM_CellOp_Addition_Hint_1"], "PARAM_CellOp_Addition_TT"),
    field("-", &["PARAM_CellOp_Subtract_Hint_1"], "PARAM_CellOp_Subtract_TT"),
    field("*", &["PARAM_CellOp_Multiply_Hint_1"], "PARAM_CellOp_Multiply_TT"),
    field("/", &["PARAM_CellOp_Divide_Hint_1"], "PARAM_CellOp_Divide_TT"),
    field("%", &["PARAM_CellOp_Modulo_Hint_1"], "PARAM_CellOp_Modulo_TT"),
    field("scale", &["PARAM_CellOp_Scale_Hint_1", "PARAM_CellOp_Scale_Hint_2"], "PARAM_CellOp_Scale_TT"),
    field("replace", &["PARAM_CellOp_Replace_Hint_1", "PARAM_CellOp_Replace_Hint_2"], "PARAM_CellOp_Replace_TT"),
    field("replacex", &["PARAM_CellOp_ReplaceEx_Hint_1", "PARAM_CellOp_ReplaceEx_Hint_2"], "PARAM_CellOp_ReplaceEx_TT"),
    field("max", &["PARAM_CellOp_Max_Hint_1"], "PARAM_CellOp_Max_TT"),
    field("min", &["PARAM_CellOp_Min_Hint_1"], "PARAM_CellOp_Min_TT"),
    field("round", &["PARAM_CellOp_Round_Hint_1"], "PARAM_CellOp_Round_TT"),
    field("ceil", &["PARAM_CellOp_Ceil_Hint_1"], "PARAM_CellOp_Ceil_TT"),
    field("floor", &["PARAM_CellOp_Floor_Hint_1"], "PARAM_CellOp_Floor_TT"),
    field("prepend", &["PARAM_CellOp_Prepend_Hint_1"], "PARAM_CellOp_Prepend_TT"),
];

pub(super) const ARGUMENT: &[OperationHelp] = &[
    argument("self", &[], "PARAM_OpArg_Self_TT"),
    argument("field", &["PARAM_OpArg_Field_Hint"], "PARAM_OpArg_Field_TT"),
    argument("vanilla", &[], "PARAM_OpArg_Vanilla_TT"),
    for_others("aux", &["PARAM_OpArg_Aux_Hint"], "PARAM_OpArg_Aux_TT"),
    argument("vanillafield", &["PARAM_OpArg_VanillaField_Hint"], "PARAM_OpArg_VanillaField_TT"),
    for_others("auxfield", &["PARAM_OpArg_AuxField_Hint_1", "PARAM_OpArg_AuxField_Hint_2"], "PARAM_OpArg_AuxField_TT"),
    argument(
        "paramlookup",
        &["PARAM_OpArg_ParamLookup_Hint_1", "PARAM_OpArg_ParamLookup_Hint_2", "PARAM_OpArg_ParamLookup_Hint_3"],
        "PARAM_OpArg_ParamLookup_TT",
    ),
    argument("average", &["PARAM_OpArg_Average_Hint_1", "PARAM_OpArg_Average_Hint_2"], "PARAM_OpArg_Average_TT"),
    argument("median", &["PARAM_OpArg_Median_Hint_1", "PARAM_OpArg_Median_Hint_2"], "PARAM_OpArg_Median_TT"),
    argument("mode", &["PARAM_OpArg_Mode_Hint_1", "PARAM_OpArg_Mode_Hint_2"], "PARAM_OpArg_Mode_TT"),
    argument("min", &["PARAM_OpArg_Min_Hint_1", "PARAM_OpArg_Min_Hint_2"], "PARAM_OpArg_Min_TT"),
    argument("max", &["PARAM_OpArg_Max_Hint_1", "PARAM_OpArg_Max_Hint_2"], "PARAM_OpArg_Max_TT"),
    argument("random", &["PARAM_OpArg_Random_Hint_1", "PARAM_OpArg_Random_Hint_2"], "PARAM_OpArg_Random_Hint_TT"),
    argument("randint", &["PARAM_OpArg_RandInt_Hint_1", "PARAM_OpArg_RandInt_Hint_2"], "PARAM_OpArg_RandInt_TT"),
    argument(
        "randFrom",
        &["PARAM_OpArg_RandFrom_Hint_1", "PARAM_OpArg_RandFrom_Hint_2", "PARAM_OpArg_RandFrom_Hint_3"],
        "PARAM_OpArg_RandFrom_TT",
    ),
    argument("paramIndex", &[], "PARAM_OpArg_ParamIndex_TT"),
    argument("rowIndex", &[], "PARAM_OpArg_RowIndex_TT"),
    argument("fieldIndex", &[], "PARAM_OpArg_FieldIndex_TT"),
];
