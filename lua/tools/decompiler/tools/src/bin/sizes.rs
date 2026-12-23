use sb_lua::luadec_core::{cfg::BasicBlock, ir::*};
fn main() {
    println!("Expression {} Kind {} Call {} BinOp {} List {} Constant {}", size_of::<Expression>(), size_of::<ExpressionKind>(), size_of::<FunctionCall>(), size_of::<BinOp>(), size_of::<InitializerList>(), size_of::<Constant>());
    println!("Instruction {} Kind {} Assignment {} BasicBlock {}", size_of::<Instruction>(), size_of::<InstructionKind>(), size_of::<Assignment>(), size_of::<BasicBlock>());
}
