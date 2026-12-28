//! The named surfaces used by the map and model collision tools and First Person.
//! This list follows the live primary bank. It must also work when param editing is off.
use ed_param::bank::ParamBanks;
use sb_contract::Registry;

pub fn register(r: &mut Registry) {
    r.query("havok/collision/surfaces", |project, (): ()| {
        let bank = project.parts.get::<ParamBanks>().ok();
        let hit = bank.and_then(|b| b.primary.get("HitMtrlParam"));
        Ok(hit.map(|doc| surfaces(doc.param().rows().iter().map(|row| (row.id, row.name.as_deref())))))
    });
}

// Higher rows combine a surface with a collision property. Preserve the order of
// the first 100 IDs, including unnamed entries.
fn surfaces<'a>(rows: impl Iterator<Item = (i32, Option<&'a str>)>) -> Vec<(u32, Option<String>)> {
    let mut seen = [false; 100];
    rows.filter_map(|(id, name)| {
        if !(0..100).contains(&id) || std::mem::replace(&mut seen[id as usize], true) {
            return None;
        }
        Some((id as u32, name.filter(|name| !name.trim().is_empty()).map(str::to_owned)))
    })
    .collect()
}

#[cfg(test)]
mod tests {
    #[test]
    fn bindings() {
        sb_contract::assert_bindings("ed-havok/collision-material", super::register);
    }

    #[test]
    fn reads_surface_rows_in_bank_order_and_only_uses_the_first_name() {
        let rows = [
            (29, Some("Stone")),
            (-1, None),
            (100, Some("Property")),
            (0, None),
            (29, Some("Other")),
            (99, Some("   ")),
        ];
        assert_eq!(super::surfaces(rows.into_iter()), [(29, Some("Stone".into())), (0, None), (99, None)]);
    }
}
