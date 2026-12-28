use super::*;
use sb_fields::Object;
use sb_io::Vector3;

pub(super) struct PartList {
    pub kind: ObjectKind,
    pub name: &'static str,
}

impl PartList {
    pub(super) fn parse(text: &str) -> ToolResult<Self> {
        let (kind, name) = match text.trim().to_ascii_lowercase().as_str() {
            "dummy" | "dummies" | "dummypoly" => (ObjectKind::Dummy, "dummies"),
            "node" | "nodes" | "bone" | "bones" => (ObjectKind::Node, "nodes"),
            "material" | "materials" => (ObjectKind::Material, "materials"),
            "mesh" | "meshes" => (ObjectKind::Mesh, "meshes"),
            _ => {
                return Err(ToolError::new(format!(
                    "Unknown part '{text}'. Use 'dummies', 'nodes', 'materials' or 'meshes'."
                )))
            }
        };
        Ok(Self { kind, name })
    }
    pub(super) fn unavailable(&self, name: &str, total: usize) -> ToolError {
        ToolError::new(format!("{name} has {total} {}.", self.name))
    }
    fn item<'a>(&self, f: &'a Flver2, i: usize) -> Option<&'a dyn Object> {
        Some(match self.kind {
            ObjectKind::Dummy => f.dummies.get(i)? as &dyn Object,
            ObjectKind::Node => f.nodes.get(i)?,
            ObjectKind::Material => f.materials.get(i)?,
            ObjectKind::Mesh => f.meshes.get(i)?,
            _ => return None,
        })
    }
    fn count(&self, f: &Flver2) -> usize {
        match self.kind {
            ObjectKind::Dummy => f.dummies.len(),
            ObjectKind::Node => f.nodes.len(),
            ObjectKind::Material => f.materials.len(),
            ObjectKind::Mesh => f.meshes.len(),
            _ => 0,
        }
    }
    fn items(&self, f: &Flver2, limit: usize) -> Vec<Value> {
        let vector = |v: Vector3| source::vector(&[v.x, v.y, v.z]);
        (0..limit.min(self.count(f))).map(|i|{
            match self.kind{
                ObjectKind::Dummy=>{
                    let d=&f.dummies[i];
                    json!({"index":i,"referenceId":d.reference_id,"position":vector(d.position),"parentNode":d.parent_bone_index,"attachNode":d.attach_bone_index})
                }
                ObjectKind::Node=>{
                    let n=&f.nodes[i];
                    json!({"index":i,"name":n.name,"parent":n.parent_index,"translation":vector(n.translation)})
                }
                ObjectKind::Material=>{
                    let m=&f.materials[i];
                    let textures=m.textures.iter().filter(|tex|!tex.path.is_empty()).map(|tex|format!("{}: {}",tex.param_name,tex.path)).collect::<Vec<_>>();
                    json!({"index":i,"name":m.name,"mtd":m.mtd,"textures":textures})
                }
                ObjectKind::Mesh=>{
                    let mesh=&f.meshes[i];
                    let material=f.materials.get(mesh.material_index as usize).map(|m|&m.name);
                    json!({"index":i,"material":mesh.material_index,"materialName":material,"node":mesh.node_index,"vertices":mesh.vertices.len(),"faceSets":mesh.face_sets.len()})
                }
                _=>Value::Null,
            }
        }).collect()
    }
}

pub(super) fn get_model(c: &ToolCall) -> ToolResult<Value> {
    let model = Target::read(c)?;
    let f = model.read_flver(c)?;
    if let Some(name) = c.trimmed("part") {
        let part = PartList::parse(name)?;
        let total = part.count(&f);
        if let Some(index) = c.given_integer("index") {
            let object = part.item(&f, index as usize).ok_or_else(|| part.unavailable(&model.name, total))?;
            return Ok(
                json!({"file":model.file_name,"model":model.name,"part":part.name,"index":index,"properties":fields::model_properties(object)}),
            );
        }
        return Ok(
            json!({"file":model.file_name,"model":model.name,"part":part.name,"total":total,"items":part.items(&f,1000)}),
        );
    }
    let (loaded, modified) = c.read_at(model.file.project, |p| model.file.state(p, &model.name))?;
    let counts = json!({"dummies":f.dummies.len(),"nodes":f.nodes.len(),"materials":f.materials.len(),"meshes":f.meshes.len(),"vertices":f.meshes.iter().map(|m|m.vertices.len()).sum::<usize>()});
    let items = |name| PartList::parse(name).map(|part| part.items(&f, 200));
    let nodes = (f.nodes.len() <= 64).then(|| items("nodes")).transpose()?;
    let note = nodes.is_none().then_some("Pass part 'nodes' to list the nodes.");
    Ok(json!({"file":model.file_name,"model":model.name,"loaded":loaded,"modified":modified,"counts":counts,
        "materials":items("materials")?,"meshes":items("meshes")?,"dummies":items("dummies")?,"nodes":nodes,"note":note}))
}
