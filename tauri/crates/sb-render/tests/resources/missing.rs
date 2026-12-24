//! The search for missing textures from beginning to end. Where it looks is compared with the C# in `src/resources/tests.rs`.

use std::sync::Mutex;

use super::*;

/// The textures of a character are in a file with this path
fn character_textures(project: &Project, id: &str) -> VfsPath {
    relative_path(&project.project, &format!("chr/{id}/tex")).unwrap()
}

/// A binder with one TPF
fn texture_binder(names: &[&str], size: i32) -> Vec<u8> {
    binder([("a.tpf", tpf(names.iter().map(|name| texture(name, size))))])
}

#[test]
fn the_names_of_textures_say_whose_file_they_are_in() {
    let Some(project) = open(ProjectType::ER) else { return };
    let holder = character_textures(&project, "c2029");
    project.put(holder.relative(), texture_binder(&["c2029_body", "c2029_head"], 8));
    let [body, head] = ["c2029_body", "c2029_other"].map(|name| project.pool().find::<TextureResource>(name));
    finish(&project.resources.load_missing_textures());
    assert!(body.is_loaded() && !head.is_loaded());
    assert_eq!(body.source().unwrap().container, Container::from(&holder));
    assert!(!project.pool().is_loaded::<TextureResource>("c2029_head", AccessLevel::Drawing), "nobody asked for it");
    // It is found again when it has gone and someone needs it once more
    project.pool().unload_container(&holder);
    until("it is unloaded", || !body.is_loaded());
    finish(&project.resources.load_missing_textures());
    assert!(body.is_loaded());
}

/// Asks for the first texture, and when it comes for the next
fn ask_in_turn(pool: Pool, mut names: std::vec::IntoIter<String>, kept: Arc<Mutex<Vec<Listener>>>) {
    let Some(name) = names.next() else { return };
    let (pool_after, kept_after) = (pool.clone(), kept.clone());
    let mut names = Some(names);
    let listener = pool.find::<TextureResource>(&name).listen(AccessLevel::Drawing, move |change| {
        if let (Change::Loaded(_), Some(names)) = (change, names.take()) {
            ask_in_turn(pool_after.clone(), names, kept_after.clone());
        }
    });
    kept.lock().unwrap().push(listener);
}

/// A texture that comes can make others ask for theirs, so each round finds more
#[test]
fn it_goes_on_while_there_is_more_and_ends_after_four_rounds() {
    let Some(project) = open(ProjectType::ER) else { return };
    let names: Vec<_> = (0..7).map(|number| format!("c300{number}_a")).collect();
    for name in &names {
        project.put(character_textures(&project, &name[..5]).relative(), texture_binder(&[name], 8));
    }
    let kept = Arc::default();
    ask_in_turn(project.pool().clone(), names.clone().into_iter(), Arc::clone(&kept));
    for expected in [4, 7, 7] {
        finish(&project.resources.load_missing_textures());
        let is_loaded = |name: &&String| project.pool().is_loaded::<TextureResource>(name, AccessLevel::Drawing);
        assert_eq!(names.iter().filter(is_loaded).count(), expected);
    }
    let listeners = std::mem::take(&mut *kept.lock().unwrap());
    drop(listeners);
}

#[test]
fn requests_that_wait_are_one_load() {
    let Some(project) = open(ProjectType::ER) else { return };
    let holder = character_textures(&project, "c2029");
    project.put(holder.relative(), texture_binder(&["c2029_body"], 8));
    let slow = project.put_binder("a.chrbnd", &[("one.flver", "wait")]);
    let load = project.pool().load_container(&slow, &all());
    let body = project.pool().find::<TextureResource>("c2029_body");
    let requests = [project.resources.load_missing_textures(), project.resources.load_missing_textures()];
    // It waits for the other load to end
    assert!(load.is_finished() || !requests[0].is_finished());
    for request in &requests {
        finish(request);
        assert!(load.is_finished() && body.is_loaded());
    }
}

/// The game has the binders of effects loaded all the time, so their textures win over those of a model
#[test]
fn textures_of_effects_replace_those_of_a_model() {
    let Some(project) = open(ProjectType::DS1R) else { return };
    let older = |files: Vec<(&str, Vec<u8>)>| {
        let files = (0..)
            .zip(files)
            .map(|(id, (name, bytes))| BinderFile::new(FileFlags::FLAG1, id, Some(name.to_owned()), bytes));
        write_file(&sb_containers::Bnd3 { files: files.collect(), ..Default::default() }, DcxType::None).unwrap()
    };
    let own =
        project.put("chr/c2811.chrbnd.dcx", older(vec![("a.tpf", tpf([texture("s03011", 8), texture("c2811", 8)]))]));
    let effects = project.put(
        "sfx/FRPG_SfxBnd_c4100.ffxbnd.dcx",
        older(vec![("b.tpf", tpf([texture("s03010", 8), texture("s03011", 16)]))]),
    );
    finish(&project.pool().load_container(&own, &all()));
    let stone = project.pool().find::<TextureResource>("s03011");
    let _use = stone.acquire();
    for _ in 0..2 {
        finish(&project.resources.load_missing_textures());
        assert_eq!(stone.source().unwrap().container, Container::from(&effects));
        assert!(!project.pool().is_loaded::<TextureResource>("s03010", AccessLevel::Drawing));
    }
}
