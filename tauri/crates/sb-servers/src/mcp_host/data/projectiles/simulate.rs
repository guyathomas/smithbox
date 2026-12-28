use super::*;
use flight::number;
use sb_io::Vector3;
use sb_params::format_f32;
use sb_settings::Settings;
use std::collections::HashSet;

const ORIENTATIONS: &[&str] = &["Forward", "Down", "Up"];
const MOTIONS: &[&str] = &["Still", "Strafe", "Advance", "Circle"];
const SURFACES: &[&str] = &["Map", "Character", "Water"];

fn choice(c: &ToolCall, key: &str, current: i32, names: &[&str]) -> ToolResult<i32> {
    let Some(text) = c.trimmed(key) else { return Ok(current) };
    names
        .iter()
        .position(|name| name.eq_ignore_ascii_case(text))
        .or_else(|| text.parse::<usize>().ok().filter(|&n| n < names.len()))
        .map(|n| n as i32)
        .ok_or_else(|| ToolError::new(format!("{key} must be one of: {}.", names.join(", ").to_lowercase())))
}
fn name(names: &[&str], index: i32) -> String {
    names.get(index as usize).map_or_else(|| index.to_string(), |s| (*s).to_owned())
}
fn amount(c: &ToolCall, key: &str, current: f32) -> ToolResult<f32> {
    let value = c.number(key).map_or(current, |n| n as f32);
    if value.is_finite() {
        Ok(value)
    } else {
        Err(ToolError::new(format!("{key} must be finite.")))
    }
}

fn setup(c: &ToolCall, p: &Project) -> ToolResult<SimulationSettings> {
    let mut s = SimulationSettings::of(&p.shared.get::<Settings>().projectile_editor);
    s.launch_height = amount(c, "launchHeight", s.launch_height)?;
    s.orientation.0 = choice(c, "orientation", s.orientation.0, ORIENTATIONS)?;
    s.ground_collision = c.flag("groundCollision").unwrap_or(s.ground_collision);
    s.simulate_wall = c.flag("wall").unwrap_or(s.simulate_wall);
    s.wall_distance = amount(c, "wallDistance", s.wall_distance)?;
    s.simulate_target = c.flag("target").unwrap_or(s.simulate_target);
    if let Some(position) = c.given("targetPosition") {
        let [x, y, z] = components(position)
            .filter(|v: &[f32; 3]| v.iter().all(|f| f.is_finite()))
            .ok_or_else(|| ToolError::new("targetPosition must be 'x, y, z'."))?;
        s.target_position = Vector3::new(x, y, z);
    }
    s.motion.0 = choice(c, "targetMotion", s.motion.0, MOTIONS)?;
    s.target_speed = amount(c, "targetSpeed", s.target_speed)?;
    s.surface.0 = choice(c, "surface", s.surface.0, SURFACES)?;
    s.seed = c.given_integer("seed").unwrap_or(s.seed);
    s.distance_scale = amount(c, "distanceScale", s.distance_scale)?;
    Ok(s)
}

fn rounded(x: f32) -> f32 {
    if x.abs() < 1e8 {
        (x * 1000.).round_ties_even() / 1000.
    } else {
        x
    }
}
fn display(v: Vector3) -> String {
    vector(&[rounded(v.x), rounded(v.y), rounded(v.z)])
}
fn sample(track: &ProjectileTrack, step: f32) -> Vec<String> {
    let mut path = vec![];
    let Some(last) = track.samples.last() else { return path };
    let mut t = track.spawn_time;
    while t < track.end_time && path.len() < 120 {
        path.push(format!("{}s: {}", format_f32(rounded(t)), display(track.position_at(t))));
        t += step;
    }
    path.push(format!("{}s: {}", format_f32(rounded(track.end_time)), display(last.position)));
    path
}
fn details(index: usize, track: &ProjectileTrack, step: Option<f32>) -> Value {
    let distance = track.samples.windows(2).map(|pair| pair[0].position.distance(pair[1].position)).sum::<f32>();
    let mut radius = format_f32(rounded(track.radius));
    if track.radius != track.radius_max {
        radius.push_str(&format!(" to {}", format_f32(rounded(track.radius_max))))
    }
    json!({
        "index":index,"row":track.row_id,"name":track.name.as_deref().filter(|n|!n.is_empty()),
        "origin":format!("{:?}",track.origin),"parent":track.parent,"generation":track.generation,
        "spawn":number(rounded(track.spawn_time)),"end":number(rounded(track.end_time)),
        "ended":format!("{:?}",track.end),"chainWithheld":track.chain_withheld.then_some(true),
        "from":track.samples.first().map(|s|display(s.position)),"to":track.samples.last().map(|s|display(s.position)),
        "travelled":number(rounded(distance)),"radius":radius,"attack":track.attack.as_ref().map(|a|a.row_id),
        "path":step.map(|s|sample(track,s))
    })
}
fn damage(d: AttackDamage) -> Option<Value> {
    let part = |x: f32| (x != 0.).then(|| number(rounded(x)));
    (!d.is_zero()).then(|| {
        json!({
            "physical":part(d.physical),"magic":part(d.magic),"fire":part(d.fire),
            "lightning":part(d.lightning),"dark":part(d.dark),"stamina":part(d.stamina)
        })
    })
}
fn flags(bits: u32, names: &[(u32, &str)]) -> Option<String> {
    (bits != 0).then(|| {
        names.iter().filter_map(|&(mask, name)| (bits & mask != 0).then_some(name)).collect::<Vec<_>>().join(", ")
    })
}
const MAX: usize = 200;
pub(super) fn simulate_projectile(c: &ToolCall) -> ToolResult<Value> {
    c.read(|p|{
        let params=params(p)?;
        let doc=required(&params,c)?;
        let r=row(doc,c)?;
        check(doc,r)?;
        let (bullets,roots)=if sim::is_spell_param(doc){
            let bullets=params.bullets_of_spells().ok_or_else(||ToolError::new("The project has no bullet param for spells to cast."))?;
            let mut skip=c.value("disabledBullets").as_array().into_iter().flatten().filter_map(Value::as_i64).map(|i|i as i32).collect::<HashSet<_>>();
            let disabled=!skip.is_empty();
            let roots=sim::spell_bullets(r).into_iter().map(|b|b.id).filter(|&id|skip.insert(id)).collect::<Vec<_>>();
            if roots.is_empty(){
                let why=if disabled{" that aren't left out"}else{""};
                return Err(ToolError::new(format!("{} {} casts no bullets{why}.",doc.name,r.id())))
            }
            (bullets,roots)
        }else{(doc,vec![r.id()])};
        let s=setup(c,p)?;
        let result=params.simulate(bullets,&roots,&s);
        let step=c.number("sampleEvery").map(|s|(s as f32).max(0.1));
        let tracks=result.tracks.iter().take(MAX).enumerate().map(|(i,t)|details(i,t,step)).collect::<Vec<_>>();
        let hits=result.damage.iter().take(MAX).map(|hit|json!({"time":number(rounded(hit.time)),
            "track":hit.track,"attack":hit.attack.row_id,"flat":damage(hit.flat())})).collect::<Vec<_>>();
        let settings=json!({"launchHeight":number(s.launch_height),"orientation":name(ORIENTATIONS,s.orientation.0),
            "groundCollision":s.ground_collision,"wall":s.simulate_wall.then(||format!("{} m",format_f32(s.wall_distance))),
            "target":s.simulate_target.then(||format!("{}, {}",display(s.target_position),name(MOTIONS,s.motion.0))),
            "surface":name(SURFACES,s.surface.0),"seed":s.seed});
        let warnings=flags(result.warnings.0,&[(1,"ProjectileLimit"),(2,"TimeLimit"),(4,"MissingRow"),(8,"SelfReference"),(32,"AbsorbedCondition")]);
        let ignored=flags(result.ignored.0,&[(1,"Homing"),(2,"EmitPosition"),(4,"Following"),(8,"Arc")]);
        let cut=result.tracks.len()>MAX||result.damage.len()>MAX;
        Ok(json!({"param":doc.name,"row":r.id(),"name":r.name(),"duration":number(rounded(result.duration)),
            "projectiles":result.tracks.len(),"warnings":warnings,"notSimulated":ignored,
            "bounds":{"min":display(result.bounds_min),"max":display(result.bounds_max)},"settings":settings,
            "tracks":tracks,"hits":hits,"totalHits":result.damage.len(),
            "note":cut.then_some("Lists are cut at 200 projectiles and 200 hits.")}))
    })
}
