//! The files of `esd_core/structure`, which the C# made up.
#![allow(dead_code, reason = "each test program uses other parts")]

use ed_esd::esd_core::{ConditionId, EsdModel};
use sb_containers::DcxType;
use sb_scripts::esd::{self as format, Esd};
use serde_json::Value as Json;

pub fn counter(from: u32) -> impl FnMut() -> u32 {
    let mut last = from - 1;
    move || {
        last += 1;
        last
    }
}

pub fn int(json: &Json) -> i64 {
    json.as_i64().unwrap()
}

pub fn list<T>(json: &Json, read: impl FnMut(&Json) -> T) -> Vec<T> {
    json.as_array().unwrap().iter().map(read).collect()
}

pub fn unhex(text: &str) -> Vec<u8> {
    text.as_bytes().chunks(2).map(|pair| u8::from_str_radix(std::str::from_utf8(pair).unwrap(), 16).unwrap()).collect()
}

/// A file as the fixtures write it. Its conditions have the ids of [`numbered`].
pub fn read(json: &Json) -> EsdModel {
    let commands = |json: &Json| {
        list(json, |text| {
            let mut parts = text.as_str().unwrap().split(' ');
            let (bank, id) = parts.next().unwrap().split_once(':').unwrap();
            format::CommandCall::new(bank.parse().unwrap(), id.parse().unwrap(), parts.map(unhex).collect())
        })
    };
    let conditions = |json: &Json| list(json, |number| format::ConditionId(int(number) as usize));
    let mut esd = Esd::new(true, 3);
    esd.conditions = list(&json["conditions"], |condition| format::Condition {
        target_state: condition[0].as_i64(),
        evaluator: unhex(condition[1].as_str().unwrap()),
        pass_commands: commands(&condition[2]),
        subconditions: conditions(&condition[3]),
    });
    for machine in json["machines"].as_array().unwrap() {
        let states = list(&machine[1], |state| {
            let to = format::State {
                entry_commands: commands(&state[1]),
                while_commands: commands(&state[2]),
                exit_commands: commands(&state[3]),
                conditions: conditions(&state[4]),
            };
            (int(&state[0]), to)
        });
        esd.state_groups.insert(int(&machine[0]), states.into_iter().collect());
    }
    EsdModel::from_esd(&esd, DcxType::None, &mut counter(1))
}

pub fn numbered(model: &EsdModel) -> Vec<ConditionId> {
    model.all_conditions().map(|(id, _)| id).collect()
}
