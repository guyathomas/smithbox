//! Use the editor actions on C# fixtures. Compare every row in order, including both rows with ID 100.
use super::*;
use ed_param::edit_core::{DeleteRows, FieldEdit, InsertRows, NewNames, ParamField, Place, ReorderRows, SetFields};

type RowsByParam = BTreeMap<String, Vec<DetachedRow>>;

fn rows(world: &World) -> RowsByParam {
    world.read(|_, banks| {
        banks
            .primary
            .docs()
            .map(|doc| {
                let rows = (0..doc.rows().len()).map(|i| doc.param().copy_row(i).unwrap()).collect();
                (doc.name.clone(), rows)
            })
            .collect()
    })
}

fn save_and_reopen(world: &World, expected: &RowsByParam, stays: &BTreeMap<String, String>) {
    let result = world.save();
    assert!(!result.saved.is_empty() && result.failed.is_empty(), "{result:?}");
    world.load().unwrap();
    assert_eq!(&rows(world), expected);
    assert_eq!(&world.read(|_, banks| loaded(banks).stays), stays);
}

fn exercise(name: &str, param: &str, value: Value, encoded: &[u8]) {
    let case = fixture(name);
    let world = World::of(&case);
    world.load().unwrap();
    let mut expected = rows(&world);
    let row = &mut expected.get_mut(param).unwrap()[2];
    assert_eq!(row.id, 200);
    assert_ne!(&row.data[..encoded.len()], encoded);
    row.data[..encoded.len()].copy_from_slice(encoded);
    world.edit(|project| {
        let doc = project.parts.get::<ParamBanks>()?.primary.get(param).unwrap();
        let field = ParamField::Column(doc.param().columns()[0]);
        let set = SetFields::new(project, vec![FieldEdit { row: doc.row_uid(2), field, value }])?.unwrap();
        project.execute(HISTORY, Box::new(set)).map(drop)
    });
    save_and_reopen(&world, &expected, &case.loaded.stays);

    let before = expected.clone();
    let items = expected.get_mut(param).unwrap();
    let new = world.read(|_, banks| {
        let doc = banks.primary.get(param).unwrap();
        doc.param().new_row(150, Some("new".to_owned()))
    });
    assert_eq!(new.data, vec![0; items[0].data.len()]);
    let duplicate = items[1].clone();
    world.edit(|project| {
        let id = project.parts.get::<ParamBanks>()?.primary.get(param).unwrap().id;
        let insert = InsertRows::new(id, vec![duplicate.clone(), new.clone()], Place::At(2), NewNames::Keep);
        project.execute(HISTORY, Box::new(insert))?;
        let doc = project.parts.get::<ParamBanks>()?.primary.get(param).unwrap();
        let remove = DeleteRows::new(project, id, vec![doc.row_uid(5)], None);
        project.execute(HISTORY, Box::new(remove))?;
        let doc = project.parts.get::<ParamBanks>()?.primary.get(param).unwrap();
        let move_row = ReorderRows::moved(project, doc, &[doc.row_uid(5)], 1).unwrap();
        project.execute(HISTORY, Box::new(move_row)).map(drop)
    });
    items.splice(2..2, [duplicate, new]);
    assert_eq!(items.remove(5).id, 300);
    let last = items.pop().unwrap();
    assert_eq!(last.id, 500);
    items.insert(1, last);
    assert_eq!(rows(&world), expected);
    for _ in 0..3 {
        world.edit(|project| project.undo(HISTORY));
    }
    assert_eq!(rows(&world), before);
    for _ in 0..3 {
        world.edit(|project| project.redo(HISTORY));
    }
    save_and_reopen(&world, &expected, &case.loaded.stays);
}

#[test]
fn ds3() {
    exercise("ds3", "BulletCreateLimitParam", Value::U8(37), &[37]);
}

#[test]
fn er() {
    exercise("er", "SeActivationRangeParam", Value::F32(13.25), &13.25_f32.to_le_bytes());
}

#[test]
fn ds2() {
    exercise("ds2_encrypted", "MapStateActParam", Value::F32(13.25), &13.25_f32.to_le_bytes());
}
