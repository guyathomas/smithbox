use crate::luadec_core::ir::{BlockRef, ExpressionKind, FunctionRef, Identifier, IdentifierSet, InstructionRef, Ir};
use crate::luadec_core::{Exception, Interval, Result};

#[derive(Debug, Clone, Default)]
struct IdentifierInfo {
    defining_instruction: Option<InstructionRef>,
    /// The block index. (Meant to be -1 for phi functions in the C#, but is 0 there.)
    defining_instruction_block: usize,
    defining_instruction_index: usize,
    use_count: i32,
    is_list_initializer_element: bool,
}

/// Finds out where each identifier is defined and how often it is used.
#[derive(Debug)]
pub struct IdentifierDefinitionUseAnalyzer {
    /// By register number and subscript
    identifier_infos: Vec<Vec<IdentifierInfo>>,
}

impl IdentifierDefinitionUseAnalyzer {
    pub fn run(ir: &Ir, function: FunctionRef) -> Result<Self> {
        let Some(counts) = &ir[function].renamed_register_counts else {
            return Err(Exception::new("Analysis requires SSA form"));
        };
        let mut analyzer = Self {
            identifier_infos: counts.iter().map(|&count| vec![IdentifierInfo::default(); count as usize]).collect(),
        };

        let mut defines_set = IdentifierSet::with_capacity(2);
        let mut uses_set = IdentifierSet::with_capacity(10);
        for (b, &block) in ir[function].block_list().iter().enumerate() {
            for &phi in ir[block].phi_functions.values() {
                defines_set.clear();
                phi.get_defined_registers(ir, &mut defines_set);
                for def in defines_set.iter() {
                    analyzer.info_mut(def)?.defining_instruction = Some(phi);
                }

                // The C# adds the uses to the definitions, so the function counts as a use of its own result
                phi.get_used_registers(ir, &mut defines_set);
                for used in defines_set.iter() {
                    analyzer.info_mut(used)?.use_count += 1;
                }
            }

            for (i, &instruction) in ir[block].instructions.iter().enumerate() {
                defines_set.clear();
                instruction.get_defined_registers(ir, &mut defines_set);
                for def in defines_set.iter() {
                    let info = analyzer.info_mut(def)?;
                    info.defining_instruction = Some(instruction);
                    info.defining_instruction_block = b;
                    info.defining_instruction_index = i;
                }

                uses_set.clear();
                instruction.get_used_registers(ir, &mut uses_set);
                for used in uses_set.iter() {
                    if !defines_set.contains(used) {
                        analyzer.info_mut(used)?.use_count += instruction.use_count(ir, used);
                    }
                }

                // The elements that follow an initializer list are found together
                if let Some((assignment, left)) = ir[instruction].as_single_assignment() {
                    if let (Some(list), Some(right)) = (left.as_identifier(ir), assignment.right) {
                        if matches!(&ir[right].kind, ExpressionKind::InitializerList(l) if l.expressions.is_empty()) {
                            analyzer.detect_list_initializer_elements(ir, block, i, list)?;
                        }
                    }
                }
            }
        }
        Ok(analyzer)
    }

    fn info_mut(&mut self, identifier: Identifier) -> Result<&mut IdentifierInfo> {
        self.identifier_infos
            .get_mut(identifier.reg_num() as usize)
            .and_then(|infos| infos.get_mut(identifier.reg_subscript_num() as usize))
            .ok_or_else(Exception::array_index)
    }

    fn info(&self, identifier: Identifier) -> Result<Option<&IdentifierInfo>> {
        if !identifier.is_renamed_register() {
            return Ok(None);
        }
        self.identifier_infos
            .get(identifier.reg_num() as usize)
            .and_then(|infos| infos.get(identifier.reg_subscript_num() as usize))
            .map(Some)
            .ok_or_else(Exception::array_index)
    }

    fn detect_list_initializer_elements(
        &mut self,
        ir: &Ir,
        block: BlockRef,
        instruction: usize,
        list_identifier: Identifier,
    ) -> Result<()> {
        let mut element_registers = Interval::default();

        // Match assignments to registers that occur in a linear sequence
        let instructions = &ir[block].instructions;
        let mut element_assignment_end = instruction + 1;
        while let Some(&next) = instructions.get(element_assignment_end) {
            let Some((_, left)) = ir[next].as_single_assignment() else { break };
            let Some(register) = left.as_register(ir) else { break };
            let register = register.reg_num() as i32;
            if element_registers.count() != 0 && register != element_registers.end() {
                break;
            }
            element_registers.add_to_range(register);
            element_assignment_end += 1;
        }

        // If we have assigned registers, make sure they are all added to the list in sequential order
        for index in 0..element_registers.count() {
            let Some(&next) = instructions.get(element_assignment_end + index as usize) else { return Ok(()) };
            let is_element = || {
                let (assignment, left) = ir[next].as_single_assignment()?;
                let ExpressionKind::TableAccess { table, table_index, .. } = ir[left].kind else { return None };
                let ExpressionKind::Constant(key) = ir[table_index].kind else { return None };
                let value = assignment.right?.as_register(ir)?;
                Some(
                    (key.number() - f64::from(index + 1)).abs() < 0.0001
                        && table.as_identifier(ir)? == list_identifier
                        && value.reg_num() as i32 == element_registers.begin() + index,
                )
            };
            if is_element() != Some(true) {
                return Ok(());
            }
        }

        for next in &instructions[instruction + 1..element_assignment_end] {
            let def = next.get_single_define(ir).ok_or_else(Exception::plain)?;
            self.info_mut(def)?.is_list_initializer_element = true;
        }
        Ok(())
    }

    pub fn defining_instruction(&self, identifier: Identifier) -> Result<Option<InstructionRef>> {
        Ok(self.info(identifier)?.and_then(|info| info.defining_instruction))
    }

    /// The index of the block with the definition, and the index in the block. None if the identifier isn't renamed.
    pub fn defining_position(&self, identifier: Identifier) -> Result<Option<(usize, usize)>> {
        let info = self.info(identifier)?;
        Ok(info.map(|info| (info.defining_instruction_block, info.defining_instruction_index)))
    }

    pub fn is_list_initializer_element(&self, identifier: Identifier) -> Result<bool> {
        Ok(self.info(identifier)?.is_some_and(|info| info.is_list_initializer_element))
    }

    pub fn use_count(&self, identifier: Identifier) -> Result<i32> {
        Ok(self.info(identifier)?.map_or(0, |info| info.use_count))
    }
}
