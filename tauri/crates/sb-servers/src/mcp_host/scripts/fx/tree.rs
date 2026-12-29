//! Addresses are indices in the displayed tree, never internal item IDs.
//! r/0/2#3 is the fourth action of the third child of the root's first
//! child. @i selects a config, and s1 names state one.
use super::*;

const MAX_NODES: usize = 300;

fn missing() -> ToolError {
    ToolError::new("This effect is missing an item. Read it again or check the Smithbox log.")
}

fn node(effect: &FxEffect, given: &str) -> ToolResult<(FxNode, String)> {
    let mut path = given.trim().split('/').filter(|s| !s.is_empty());
    if path.next() != Some("r") {
        return Err(ToolError::new(format!(
            "'{given}' is not a node address: they start with 'r' (the root), e.g. 'r/0/2'."
        )));
    }
    let mut node =
        effect.root().and_then(|id| effect.node(id)).ok_or_else(|| ToolError::new("The effect has no node tree."))?;
    let mut key = "r".to_owned();
    for part in path {
        let id = part.trim().parse::<usize>().ok().and_then(|n| node.children.get(n)).ok_or_else(|| {
            ToolError::new(format!("No node '{given}': a node on the way has {} children.", node.children.len()))
        })?;
        node = effect.node(*id).ok_or_else(missing)?;
        key.push('/');
        key.push_str(part);
    }
    Ok((node, key))
}

pub(super) fn action(effect: &FxEffect, address: &str) -> ToolResult<FxAction> {
    let text = address.trim();
    let (owner, index) = text.rsplit_once('#').ok_or_else(|| {
        ToolError::new("An action address is required, e.g. 'r/0/2#3' or 's1#0'. Use get_effect to see them.")
    })?;
    let index = index
        .trim()
        .parse::<usize>()
        .map_err(|_| ToolError::new(format!("'{text}' has no action index after '#'.")))?;
    let actions = if let Some(state) = owner.strip_prefix('s') {
        let index = state.trim().parse::<usize>().map_err(|_| ToolError::new(format!("'{owner}' is not a state.")))?;
        effect
            .states()
            .into_iter()
            .find(|s| s.index == index)
            .ok_or_else(|| ToolError::new(format!("The effect has no state {index}.")))?
            .actions
    } else if let Some((path, cfg)) = owner.split_once('@') {
        let (n, _) = node(effect, path)?;
        let configs = n.configs.ok_or_else(|| ToolError::new(format!("Node {path} has no configs.")))?;
        let index = cfg
            .trim()
            .parse::<usize>()
            .ok()
            .filter(|&n| n < configs.len())
            .ok_or_else(|| ToolError::new(format!("Node {path} has {} configs.", configs.len())))?;
        configs.into_iter().nth(index).ok_or_else(missing)?.actions
    } else {
        node(effect, owner)?.0.actions
    };
    let id = *actions.get(index).ok_or_else(|| ToolError::new(format!("'{owner}' has {} actions.", actions.len())))?;
    effect.action(id).ok_or_else(missing)
}

fn summaries(effect: &FxEffect, ids: &[ItemId], path: &str) -> ToolResult<Vec<Value>> {
    ids.iter().enumerate().map(|(i,&id)|{
        let a=effect.action(id).ok_or_else(missing)?;
        Ok(json!({"action":format!("{path}#{i}"),"type":a.type_id,"name":a.name,"slot":a.slot.filter(|s|!s.is_empty())}))
    }).collect()
}

fn describe(effect: &FxEffect, n: FxNode, path: &str, depth: usize) -> ToolResult<Value> {
    let configs = n
        .configs
        .unwrap_or_default()
        .into_iter()
        .enumerate()
        .map(|(ci, c)| {
            let actions = summaries(effect, &c.actions, &format!("{path}@{ci}"))?;
            Ok(json!({"config":ci,"kind":c.kind,"actions":actions}))
        })
        .collect::<ToolResult<Vec<_>>>()?;
    let actions = summaries(effect, &n.actions, path)?;
    Ok(json!({"node":path,"depth":depth,"kind":n.kind,"type":n.type_id,"starts":n.target_effect,
              "children":(!n.children.is_empty()).then_some(n.children.len()),"actions":(!actions.is_empty()).then_some(actions),
              "configs":(!configs.is_empty()).then_some(configs),"stateConfigs":n.state_config_map.filter(|m|!m.is_empty())}))
}

fn expression(e: &FxExpression) -> String {
    use FxExpressionKind::*;
    match (e.kind, e.operands.as_slice()) {
        (Compare, [a, b]) => format!("{} {} {}", expression(a), e.operator.unwrap_or_default(), expression(b)),
        (And | Or, parts) => {
            let sep = if e.kind == And { " and " } else { " or " };
            format!("({})", parts.iter().map(expression).collect::<Vec<_>>().join(sep))
        }
        (Not, [part]) => format!("not {}", expression(part)),
        (Constant, _) => e.value.map_or_else(|| "?".into(), |v| v.to_string()),
        (External, _) => format!("external[{}]", e.index),
        (kind, _) => e.value.map_or_else(|| format!("{kind:?}"), |v| format!("{kind:?} {v}")),
    }
}

fn states(effect: &FxEffect) -> ToolResult<Vec<Value>> {
    effect
        .states()
        .into_iter()
        .map(|state| {
            let actions = summaries(effect, &state.actions, &format!("s{}", state.index))?;
            let exits = state
                .transitions
                .iter()
                .map(|t| {
                    let to = if t.target_state < 0 { "end".into() } else { t.target_state.to_string() };
                    json!({"to":to,"condition":expression(&t.condition)})
                })
                .collect::<Vec<_>>();
            Ok(json!({"state":state.index,"exits":exits,"actions":(!actions.is_empty()).then_some(actions)}))
        })
        .collect()
}

pub(super) fn get_effect(c: &ToolCall) -> ToolResult<Value> {
    let target = Target::open(c)?;
    c.read_at(target.project,|p|{
        let (entry,effect)=target.get(p)?;
        let branch=c.trimmed("node");
        let mut stack=match branch{
            Some(key)=>{let (n,key)=node(effect,key)?;vec![(n.id,key,0usize)]}
            None=>effect.root().map(|id|vec![(id,"r".to_owned(),0)]).unwrap_or_default()
        };
        let mut visited=HashSet::new();
        let mut nodes=Vec::new();
        while let Some((id,key,depth))=stack.pop(){
            if !visited.insert(id){continue;}
            let n=effect.node(id).ok_or_else(missing)?;
            for (i,child) in n.children.iter().enumerate().rev(){
                stack.push((*child,if visited.len()<MAX_NODES{format!("{key}/{i}")}else{String::new()},depth+1));
            }
            if nodes.len()<MAX_NODES{nodes.push(describe(effect,n,&key,depth)?);}
        }
        let states=branch.is_none().then(||states(effect)).transpose()?;
        let total=visited.len();
        Ok(json!({"id":target.id,"name":(!entry.alias().is_empty()).then_some(entry.alias()),"format":effect.format(),
            "modified":p.documents().is_unsaved(target.doc).then_some(true),"states":states,"nodes":nodes,
            "note":(total>MAX_NODES).then(||format!("First {MAX_NODES} of {total} nodes; pass node to read a branch."))}))
    })
}

pub(super) fn get_effect_action(c: &ToolCall) -> ToolResult<Value> {
    let target = Target::open(c)?;
    let address = c.text("action").trim();
    let unknown = c.flag("includeUnknown") == Some(true);
    c.read_at(target.project,|p|{
        let (_,effect)=target.get(p)?;
        let a=action(effect,address)?;
        let all=effect.values(a.id).ok_or_else(missing)?;
        let values=all.iter().filter(|v|unknown||!v.is_unknown).map(values::describe).collect::<Vec<_>>();
        let calls=a.calls.iter().filter_map(|id|effect.action(*id)).map(|x|json!({"type":x.type_id,"name":x.name})).collect::<Vec<_>>();
        Ok(json!({"id":target.id,"action":address,"type":a.type_id,"name":a.name,"slot":a.slot,"description":a.description.filter(|s|!s.is_empty()),
            "typed":(!a.is_typed).then_some(false),"values":values,"unknownValues":(!unknown).then_some(all.len()-values.len()),"calls":(!calls.is_empty()).then_some(calls)}))
    })
}
