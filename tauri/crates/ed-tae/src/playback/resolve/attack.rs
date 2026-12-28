use super::{FieldRow, Kind, Resolver, Throw, Visual};

impl<'a> Resolver<'a> {
    pub(super) fn attack_row(&self, id: i32) -> Option<FieldRow<'a>> {
        self.params.row(if self.player { "AtkParam_Pc" } else { "AtkParam_Npc" }, id)
    }

    pub(super) fn attack(&self, kind: Kind, row: FieldRow, weapon: Option<usize>) -> Result<Visual, String> {
        let words = self.words;
        if row.int("refType") != 0 {
            return Err(words.format("TAE_EventDisplay_Not_An_Attack", &[&row.id()]));
        }
        let id = row.int("refId");
        let attack = self.attack_row(id).ok_or_else(|| words.format("TAE_EventDisplay_No_Attack_Row", &[&id]))?;
        let mut shapes = vec![];
        for i in 0..16 {
            let field = format!("hit{i}_Radius");
            if !attack.has(&field) {
                break;
            }
            let radius = attack.float(&field);
            let dummy = attack.int(&format!("hit{i}_DmyPoly1"));
            if !radius.is_finite() || radius <= 0. || dummy <= 0 {
                continue;
            }
            let end = attack.int(&format!("hit{i}_DmyPoly2"));
            shapes.push(self.shape(dummy, if end > 0 { end } else { -1 }, radius, weapon));
        }
        let status = words.format("TAE_EventDisplay_Attack", &[&row.id(), &id, &shapes.len()]);
        let mut visual = Visual::new(kind, shapes, status);
        if attack.int("throwFlag") == 2 {
            visual.kind = Kind::Throw;
            visual.ranges = self.ranges(attack.int("throwTypeId"));
            if visual.ranges.is_empty() {
                visual.status.push('\n');
                visual.status.push_str(&words.format("TAE_EventDisplay_Throw_No_Range", &[&self.name]));
            }
            for r in &visual.ranges {
                visual.status.push('\n');
                visual.status.push_str(
                    &words.format("TAE_EventDisplay_Throw_Range", &[&r.row, &r.distance, &r.half_angle, &r.facing]),
                );
            }
        }
        Ok(visual)
    }

    fn ranges(&self, offset: i32) -> Vec<Throw> {
        let Some(param) = self.params.tables.get("ThrowParam") else { return vec![] };
        let Some(character) =
            self.name.get(1..).filter(|s| s.len() == 4).and_then(|s| s.parse::<i32>().ok()).filter(|id| *id >= 0)
        else {
            return vec![];
        };
        for thrower in [character, character / 10 * 10] {
            let own = FieldRow::all(param.param())
                .filter(|row| row.id() > 0 && row.int("AtkChrId") == thrower && row.int("DefChrId") == 0);
            let mut picked =
                own.clone().filter(|r| r.has("throwTypeId") && r.int("throwTypeId") == offset).collect::<Vec<_>>();
            if picked.is_empty() {
                picked = own.clone().filter(|r| r.id() % 100 == offset % 100).collect()
            }
            if picked.is_empty() && offset == 0 {
                picked = own.collect()
            }
            let ranges: Vec<_> = picked.into_iter().filter_map(Throw::read).collect();
            if !ranges.is_empty() || character == 0 {
                return ranges;
            }
        }
        vec![]
    }
}

impl Throw {
    fn read(row: FieldRow) -> Option<Self> {
        let distance = row.float("Dist");
        let half_angle = row.float("diffAngMyToDef");
        let upper = row.float("upperYRange");
        let lower = row.float("lowerYRange");
        if distance <= 0. || ![distance, half_angle, upper, lower].into_iter().all(f32::is_finite) {
            return None;
        }
        let base_dummy = if row.has("judgeRangeBasePosDmyId1") { row.int("judgeRangeBasePosDmyId1") } else { -1 };
        let facing = format!("{:.0}..{:.0}", row.float("DiffAngMin"), row.float("DiffAngMax"));
        Some(Self { row: row.id(), distance, half_angle, upper, lower, base_dummy, facing })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::playback::resolve::Params;
    use ed_preview::composition::{Appearance, CharacterPart, Hand};
    use sb_contract::ProjectType;
    use sb_settings::Localization;

    #[test]
    fn player_dummy_groups_override_source_hand_and_preserve_body_sentinels() {
        let mut right = CharacterPart::worn("wp_a_0100");
        right.hand = Some(Hand::Right);
        let mut left = right.clone();
        left.hand = Some(Hand::Left);
        let appearance = Appearance { parts: vec![left, right], ..Appearance::default() };
        let words = Localization::default();
        let params = Params::default();
        let resolve = |name| Resolver::new(&words, &params, ProjectType::ER, name, &appearance);
        let player = resolve("c0000");
        let shape = player.shape(10030, 10031, 0.2, Some(0));
        assert_eq!((shape.dummy, shape.end, shape.weapon), (30, 31, Some(1)));
        assert_eq!(player.shape(20100, -1, 0.2, None).weapon, Some(0));
        assert_eq!(player.shape(1300, -1, 0.2, Some(0)).weapon, Some(0));
        assert_eq!(player.shape(-1, -1, 0.2, Some(0)).weapon, None);
        let npc = resolve("c6210").shape(10030, -1, 0.2, Some(1));
        assert_eq!((npc.dummy, npc.end, npc.weapon), (10030, -1, None));
    }
}
