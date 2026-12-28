use super::*;
use parameters::parameters;

fn single(x: f32) -> Value {
    serde_json::from_str(&sb_params::format_f32(x)).unwrap_or(Value::Null)
}

fn link<T>(link: Link, items: &[T], id: impl Fn(&T) -> u32) -> Option<usize> {
    match link {
        Link::Index(i) => i.try_into().ok(),
        Link::To(uid) => items.iter().position(|s| id(s) == uid),
    }
}

pub(super) fn list_cutscenes(c: &ToolCall) -> ToolResult<Value> {
    let filter = c.trimmed("filter").unwrap_or_default().to_lowercase();
    let offset = c.integer("offset");
    c.read(|p| {
        view(p)?;
        let model = p.parts.get::<ProjectModel>()?;
        let matching = bank(p)?.cutscenes().filter(|s| s.name.to_lowercase().contains(&filter)).collect::<Vec<_>>();
        let files = matching
            .iter()
            .skip(offset.max(0) as usize)
            .take(c.limit("limit", 1000))
            .map(|s| {
                let status = if s.is_new() { "added".to_owned() } else { format!("{:?}", model.files.status(&s.path)) };
                json!({"name":s.name,"path":(!s.is_new()).then_some(s.path.as_str()),"loaded":s.content().is_some(),
                "modified":p.documents().is_unsaved(s.doc).then_some(true),"status":status})
            })
            .collect::<Vec<_>>();
        Ok(json!({"total":matching.len(),"offset":offset,"files":files}))
    })
}

fn resource(p: &Project, data: &Content, meta: &Meta, index: usize, parent: bool) -> Value {
    let r = &data.resources[index];
    let path = r.data.path.as_ref().filter(|s| !s.is_empty());
    json!({"index":index,"name":r.data.name,"type":type_name(p,r.kind()),"path":path,
     "parent":parent.then(||link(r.parent,&data.resources,|r|r.id)),
     "parameters":parameters(meta,&r.data.parameters,false)})
}

pub(super) fn get_cutscene(c: &ToolCall) -> ToolResult<Value> {
    let file = File::open(c)?;
    file.read(c,|p,data,meta|{
      if c.trimmed("cut").is_none(){
         let resources=(0..data.resources.len()).map(|i|resource(p,data,meta,i,true)).collect::<Vec<_>>();
         let cuts=data.cuts.iter().enumerate().map(|(i,cut)|json!({
            "index":i,"name":cut.name,"frames":cut.duration,"events":cut.timelines.iter().map(|t|t.events.len()).sum::<usize>()
         })).collect::<Vec<_>>();
         return Ok(json!({"name":file.name,"framerate":single(data.header.framerate),
           "version":format!("{:?}",data.header.version),"resources":resources,"cuts":cuts}))
      }
      let place=file.cut(c,data)?;
      let cut=&data.cuts[place];
      let filter=c.trimmed("resourceFilter").unwrap_or_default().to_lowercase();
      let mut items=Vec::new();
      let mut total=0;
      for (i,line) in cut.timelines.iter().enumerate(){
         for e in &line.events{
            let name=resource_name(data,e);
            if !name.to_lowercase().contains(&filter){continue}
            total+=1;
            if total>400{continue}
            let event=&e.data;
            items.push(json!({"id":event.id,"timeline":i,"parentTimeline":link(line.parent,&cut.timelines,|t|t.id),
                "resource":name,"resourceType":data.resource_of(e).map(|r|type_name(p,r.kind())),
                "start":event.start_frame,"duration":event.duration,"parameters":parameters(meta,&event.parameters,false),
                "transforms":(!event.transforms.is_empty()).then_some(event.transforms.len())}));
         }
      }
      Ok(json!({"name":file.name,"cut":place,"cutName":cut.name,"frames":cut.duration,"totalEvents":total,"events":items,
         "note":(total>400).then_some("First 400 events; pass resourceFilter to narrow.")}))
   })
}

pub(super) fn get_cutscene_event(c: &ToolCall) -> ToolResult<Value> {
    let file = File::open(c)?;
    file.read(c,|p,data,meta|{
      let place=file.cut(c,data)?;
      let cut=&data.cuts[place];
      let (timeline,found)=event(cut,c.integer("eventId"))?;
      let e=&found.data;
      let resource=link(found.resource,&data.resources,|r|r.id).filter(|&i|i<data.resources.len()).map(|i|resource(p,data,meta,i,false));
      let xyz=|v:sb_io::Vector3|vector(&[v.x,v.y,v.z]);
      let transforms=e.transforms.iter().map(|t|json!({"frame":single(t.frame),"translation":xyz(t.translation),
           "rotation":xyz(t.rotation),"scale":xyz(t.scale)})).collect::<Vec<_>>();
      Ok(json!({"name":file.name,"cut":place,"id":e.id,"timeline":timeline,"start":e.start_frame,"duration":e.duration,
        "unk14":e.unk14,"unk18":e.unk18,"unk1C":e.unk1c,"unk20":e.unk20,"parameters":parameters(meta,&e.parameters,true),
        "timelineParameters":parameters(meta,&cut.timelines[timeline].parameters,true),"transforms":transforms,"resource":resource}))
   })
}

pub(super) fn select_cutscene(c: &ToolCall) -> ToolResult<Value> {
    let file = File::open(c)?;
    c.navigate(|p| {
        let scene = file.scene(p)?;
        let data = bank(p)?.content(scene.doc)?;
        let place = if c.trimmed("cut").is_some() { file.cut(c, data)? } else { 0 };
        let cut = data.cuts.get(place).ok_or_else(|| ToolError::new(format!("{} has no cuts.", file.name)))?;
        let selected = format!("{} / {}", file.name, cut.name);
        let number = c.given_integer("eventId");
        let selected_event = number.map(|n| event(cut, n).map(|(_, e)| e.id)).transpose()?;
        CutsceneViews::show(p, view(p)?, scene.doc, place, selected_event)?;
        Ok(json!({"selected":selected,"eventId":number,"note":"Shown in the Cutscene Editor."}))
    })
}
