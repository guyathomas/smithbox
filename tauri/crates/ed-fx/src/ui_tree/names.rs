//! What the parts of an effect are called (`FxNames.cs`).

use sb_fxmodel::fx_model::{
    FxAction, FxActionRole, FxConfig, FxConfigKind, FxEffect, FxExpression, FxExpressionKind, FxItemKind, FxNode,
    FxNodeKind, FxTransition,
};
use sb_project::vfs::Text;

use crate::core::general;

pub(super) struct Names(pub Text);

impl Names {
    pub fn get(&self, key: &str) -> String {
        (self.0)(key, &[])
    }

    pub fn with(&self, key: &str, arguments: &[&str]) -> String {
        (self.0)(key, arguments)
    }

    fn numbered(&self, key: &str, number: i32) -> String {
        self.with(key, &[&number.to_string()])
    }

    pub fn node(&self, node: &FxNode) -> String {
        match node.kind {
            FxNodeKind::Root => self.get("FX_Node_Root"),
            FxNodeKind::Proxy => self.get("FX_Node_Proxy"),
            FxNodeKind::LevelsOfDetail => self.get("FX_Node_LevelsOfDetail"),
            FxNodeKind::Basic => self.get("FX_Node_Basic"),
            FxNodeKind::NodeEmitter => self.get("FX_Node_NodeEmitter"),
            FxNodeKind::Roots => self.get("FX_Node_Fxr1_Roots"),
            FxNodeKind::Container => self.numbered("FX_Node_Fxr2_Container", node.type_id),
            FxNodeKind::Unknown => self.numbered("FX_Node_Unknown", node.type_id),
        }
    }

    pub fn config(&self, config: &FxConfig) -> String {
        match config.kind {
            FxConfigKind::LevelsOfDetail => self.get("FX_Config_LevelsOfDetail"),
            FxConfigKind::Basic => self.get("FX_Config_Basic"),
            FxConfigKind::NodeEmitter => self.get("FX_Config_NodeEmitter"),
            FxConfigKind::Unknown => self.numbered("FX_Config_Unknown", config.type_id),
        }
    }

    /// `Appearance: BillboardEx`, or `Action 600 (raw)` where the schema doesn't fit.
    pub fn action(&self, action: &FxAction) -> String {
        let number = action.type_id.to_string();
        let own = action.name.as_deref().unwrap_or(&number);
        match action.role {
            FxActionRole::EffectParams(list) => {
                return self.with("FX_Action_Effect_Params", &[&list.to_string()]);
            }
            FxActionRole::ActionData => return self.with("FX_Action_Fxr1_ActionData", &[own, &number]),
            FxActionRole::Modifier => return self.with("FX_Action_Fxr1_Modifier", &[own, &number]),
            FxActionRole::Action => {}
        }
        if let Some(target) = action.target_effect {
            return self.numbered("FX_Action_Effect_Call", target);
        }
        let Some(name) = &action.name else { return self.numbered("FX_Action_Unknown", action.type_id) };
        let name = action.slot.as_ref().map_or_else(|| name.clone(), |slot| format!("{slot}: {name}"));
        if action.is_typed {
            name
        } else {
            self.with("FX_Action_Raw", &[&name])
        }
    }

    /// Where an exit leads.
    pub fn target(&self, state: i32) -> String {
        if state < 0 {
            self.get("FX_Condition_End")
        } else {
            self.numbered("FX_Condition_State", state)
        }
    }

    /// `State Time <= 3 → end`
    pub fn exit(&self, exit: &FxTransition) -> String {
        format!("{} → {}", self.expression(&exit.condition), self.target(exit.target_state))
    }

    pub fn expression(&self, part: &FxExpression) -> String {
        let grouped = |part: &FxExpression| {
            let is_group =
                matches!(part.kind, FxExpressionKind::Compare | FxExpressionKind::And | FxExpressionKind::Or);
            if is_group {
                format!("({})", self.expression(part))
            } else {
                self.expression(part)
            }
        };
        let joined = |by: &str| part.operands.iter().map(grouped).collect::<Vec<_>>().join(by);
        let argument = |key: &str| {
            let unknown = general(part.value.unwrap_or(0.0), 15);
            self.with(key, &[&part.index.to_string(), &unknown])
        };
        match (part.kind, part.operands.as_slice()) {
            (FxExpressionKind::Compare, [left, right]) => {
                let operator = part.operator.unwrap_or("?");
                format!("{} {operator} {}", self.expression(left), self.expression(right))
            }
            (FxExpressionKind::And, _) => joined(" && "),
            (FxExpressionKind::Or, _) => joined(" || "),
            (FxExpressionKind::Not, [inner]) => format!("!{}", grouped(inner)),
            (FxExpressionKind::Constant, _) => part.value.map_or_else(|| "?".to_owned(), |value| general(value, 6)),
            (FxExpressionKind::External, _) => self.numbered("FX_Operand_External", part.index),
            (FxExpressionKind::StateTime, _) => self.get("FX_Operand_StateTime"),
            (FxExpressionKind::Unknown, _) if part.index == -2 => self.get("FX_Operand_UnkMinus2"),
            (FxExpressionKind::CurrentTick, _) => self.get("FX_Operand_CurrentTick"),
            (FxExpressionKind::TotalTick, _) => self.get("FX_Operand_TotalTick"),
            (FxExpressionKind::ArgumentA, _) => argument("FX_Operand_ArgumentA"),
            (FxExpressionKind::ArgumentB, _) => argument("FX_Operand_ArgumentB"),
            (FxExpressionKind::ChildExists, _) => self.get("FX_Operand_ChildExists"),
            (FxExpressionKind::ParentExists, _) => self.get("FX_Operand_ParentExists"),
            (FxExpressionKind::DistanceFromCamera, _) => self.get("FX_Operand_DistanceFromCamera"),
            (FxExpressionKind::EmittersStopped, _) => self.get("FX_Operand_EmittersStopped"),
            _ => self.numbered("FX_Operand_Unknown", part.index),
        }
    }

    /// Any part, by its kind.
    pub fn item(&self, effect: &FxEffect, item: sb_fxmodel::fx_model::ItemId) -> Option<String> {
        Some(match effect.kind_of(item)? {
            FxItemKind::Node => self.node(&effect.node(item)?),
            FxItemKind::Config => self.config(&effect.config(item)?),
            FxItemKind::Action => self.action(&effect.action(item)?),
            FxItemKind::State => self.with("FX_EffectTree_State", &[&effect.state(item)?.index.to_string()]),
            FxItemKind::Exit => self.exit(&effect.exit(item)?),
        })
    }
}
