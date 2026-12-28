use super::*;
use bhv_ui::{animation_of, format_value, tae_animation, FieldsOf};

pub(super) fn list_bhv_files(c: &ToolCall) -> ToolResult<Value> {
    let filter = c.text("filter").trim().to_lowercase();
    c.read(|p|{
        let binders=bank(p)?.binders().iter().filter_map(|binder|{
            let all=binder.name.to_lowercase().contains(&filter);
            let files=binder.files().iter().filter(|f|all||f.name().to_lowercase().contains(&filter)).map(|f|{
                let b=f.bhv();
                json!({"name":f.name(),"entryId":f.entry_id(),"kind":b.kind(),"states":b.states.len(),"animations":b.animations.len(),
                       "unsaved":p.documents().is_unsaved(f.id).then_some(true)})
            }).collect::<Vec<_>>();
            (!files.is_empty()).then(||json!({"binder":binder.name,"files":files,"unreadable":(!binder.unreadable.is_empty()).then_some(&binder.unreadable)}))
        }).take(500).collect::<Vec<_>>();
        Ok(json!({"binders":binders}))
    })
}

fn display<'a>(
    p: &'a Project,
    words: &'a Localization,
    binder: &'a BhvBinder,
    file: &'a BhvFile,
) -> ToolResult<FieldsOf<'a>> {
    Ok(FieldsOf {
        project: p,
        words,
        enums: bank(p)?.enums(),
        bhv: file.bhv(),
        binder: &binder.name,
        file: file.name(),
    })
}

fn fields(view: &FieldsOf, record: Record, place: Place) -> Vec<Value> {
    let Some(data) = backend::data(view.bhv, record, place) else { return Vec::new() };
    backend::fields(view.bhv, record, place)
        .iter()
        .filter_map(|field| {
            let value = field.read(data)?;
            let meaning = view.meaning(field, value);
            Some(json!({"name":paths::name(field),"label":view.words.get(field.label_key),"offset":field.offset,
                    "type":format!("{:?}",field.r#type).to_lowercase(),"value":format_value(field,value),
                    "meaning":meaning.as_ref().map(|m|m.text()).filter(|s|!s.is_empty())}))
        })
        .collect()
}

pub(super) fn get_bhv_file(c: &ToolCall) -> ToolResult<Value> {
    let offset = c.integer("offset").max(0) as usize;
    let take = c.limit("limit", 2000);
    c.read(|p|{
        let (binder,file)=find(p,c)?;
        let b=file.bhv();
        let words=p.shared.get::<Localization>();
        let view=display(p,&words,binder,file)?;
        let states=b.states.iter().enumerate().skip(offset).take(take).map(|(i,s)|{
            let a=animation_of(s);
            let transitions=s.transitions.iter().map(|t|t.target_state_index).collect::<Vec<_>>();
            json!({"index":i,"id":s.id,"kind":s.kind,"animation":(a>=0).then(||labels::animation_label(b,a,&words)),"transitions":transitions})
        }).collect::<Vec<_>>();
        let animations=(0..b.animations.len()).take(take).map(|i|json!({"index":i,"taeAnimation":tae_animation(b,i as i32)})).collect::<Vec<_>>();
        Ok(json!({"binder":binder.name,"file":file.name(),"version":b.version,"kind":b.kind(),"unk02":b.unk02,
                  "unsaved":p.documents().is_unsaved(file.id).then_some(true),"preamble":fields(&view,Record::Preamble,Place::File),
                  "stateCount":b.states.len(),"states":states,"animationCount":b.animations.len(),"animations":animations,
                  "structC":b.struct_cs.len(),"structD":b.struct_ds.len(),"strings":b.strings.as_ref().map(Vec::len).filter(|&n|n>0)}))
    })
}

fn hex(data: &[u8]) -> String {
    use std::fmt::Write;
    let mut text = String::with_capacity(2 * data.len().min(256));
    for byte in data.iter().take(256) {
        let _ = write!(text, "{byte:02X}");
    }
    if data.len() > 256 {
        text.push('…');
    }
    text
}

fn transitions(view: &FieldsOf, state: usize) -> Vec<Value> {
    view.bhv.states[state].transitions.iter().enumerate().map(|(transition,t)|{
        let conditions=t.conditions.iter().enumerate().map(|(condition,x)|{
            let place=Place::Condition{state,transition,condition};
            json!({"index":condition,"type":x.r#type,"unk02":x.unk02,"unk03":x.unk03,"unk08":x.unk08,"unk0B":x.unk0b,
                  "data":fields(view,Record::ConditionData,place)})
        }).collect::<Vec<_>>();
        let place=Place::Transition{state,transition};
        json!({"index":transition,"target":labels::state_label(view.bhv,t.target_state_index,view.words),"targetIndex":t.target_state_index,
              "parameters":fields(view,Record::TransitionParams,place),"conditions":conditions})
    }).collect()
}

pub(super) fn get_bhv_part(c: &ToolCall) -> ToolResult<Value> {
    c.read(|p| {
        let (binder, file) = find(p, c)?;
        let b = file.bhv();
        let part = Location::new(file, c.text("path"))?;
        let words = p.shared.get::<Localization>();
        let view = display(p, &words, binder, file)?;
        let (used_by, extra, transitions) = match part.place {
            Place::State { state } => {
                let (n, slots) = backend::count_state_refs(b, state);
                (
                    json!({"transitions":n,"preambleSlots":slots}),
                    Some(hex(&b.states[state].data)),
                    Some(transitions(&view, state)),
                )
            }
            Place::Animation { animation } => {
                (json!({"states":backend::count_animation_refs(b,animation)}), None, None)
            }
            _ => (Value::Null, None, None),
        };
        let values = part
            .values()
            .iter()
            .filter_map(|(name, key)| Some((name.to_string(), json!(key.get(b, part.place)?))))
            .collect::<serde_json::Map<_, _>>();
        let data = part.record.and_then(|r| backend::data(b, r, part.place));
        Ok(json!({"binder":binder.name,"file":file.name(),"path":part.path,"location":part.label(b,&words),
                  "values":values,"fields":part.record.map(|r|fields(&view,r,part.place)),"extraData":extra,
                  "bytes":data.map(|x|hex(x)),"usedBy":used_by,"transitions":transitions}))
    })
}
