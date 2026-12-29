use super::{
    board::Board,
    connect::{self, Scope},
    fields::{self, EditSet, Mode},
    Stamp,
};
use sb_contract::{DocId, Project, Result};
use serde::Serialize;
use std::collections::{HashMap, HashSet};
use ts_rs::TS;

#[derive(Serialize, TS)]
pub(super) struct Page {
    stamp: Stamp,
    maps: Vec<(DocId, String)>,
    sets: Vec<EditSet>,
    mode: Mode,
    loader: bool,
    shown: Vec<u32>,
    scope: Option<Scope>,
    drawn: Vec<u32>,
    ground: Vec<u32>,
    total: usize,
    hidden: usize,
    always: usize,
    selected: Vec<Selection>,
    edit: EditSet,
    columns: [Column; 2],
}

#[derive(Serialize, TS)]
struct Selection {
    name: String,
    owner: String,
    inherited: bool,
    users: usize,
    visible: bool,
    collision: bool,
    connect: bool,
    draw: Vec<u32>,
    display: Vec<u32>,
}
#[derive(Serialize, TS)]
struct Column {
    total: usize,
    bits: Vec<u32>,
}

fn add(counts: &mut [u32], words: &[u32]) {
    for (bits, &word) in counts.chunks_mut(32).zip(words) {
        for (i, count) in bits.iter_mut().enumerate() {
            *count += (word >> i) & 1;
        }
    }
}

pub(super) fn page(p: &Project, view: u32) -> Result<Page> {
    let state = super::state(p, view)?;
    let board = Board::read(p, &state, super::stamp(p, view, &state)?)?;
    let (mask, scope) = connect::resolve(&board, &state);
    let n = board.width * 32;
    let (mut drawn, mut ground) = (vec![0; n], vec![0; n]);
    let mut users = HashMap::<_, usize>::new();
    let (mut total, mut hidden, mut always) = (0, 0, 0);
    for i in board.items.values() {
        let Some(groups) = board.groups(i) else { continue };
        let Some(render) = board.render(i) else { continue };
        total += 1;
        *users.entry(i.owner).or_default() += 1;
        if !mask.shows(&groups) {
            hidden += 1;
        } else if render.draw.iter().all(|&w| w == 0) {
            always += 1;
        }
        add(&mut drawn, &render.draw);
        if i.collision() {
            add(&mut ground, render.ground());
        }
    }
    let mut unique = HashSet::new();
    let selected = board
        .selected()
        .filter_map(|i| {
            let owner = board.items.get(&i.owner)?;
            if state.edit == EditSet::Main && !unique.insert(i.owner) {
                return None;
            }
            let render = board.render(i);
            Some(Selection {
                name: i.name.clone(),
                owner: owner.name.clone(),
                inherited: i.id != i.owner,
                users: users.get(&i.owner).copied().unwrap_or(0),
                visible: board.groups(i).is_none_or(|g| mask.shows(&g)),
                collision: owner.collision(),
                connect: i.connects() && i.part.connect().is_some(),
                draw: render.map(|r| r.draw.clone()).unwrap_or_default(),
                display: render
                    .map(|r| if owner.collision() { r.ground().to_vec() } else { r.display.clone() })
                    .unwrap_or_default(),
            })
        })
        .collect();
    let sets = board.sets();
    let edit = if sets.contains(&state.edit) { state.edit } else { EditSet::Main };
    let mut columns = std::array::from_fn(|_| Column { total: 0, bits: vec![0; n] });
    for target in board.targets(edit) {
        for (col, field) in columns.iter_mut().zip(&target.pair) {
            if let Some(field) = field {
                col.total += 1;
                add(&mut col.bits, &field.words);
            }
        }
    }
    Ok(Page {
        stamp: board.stamp,
        maps: board.maps.into_iter().collect(),
        sets,
        mode: state.mode,
        loader: fields::loader_modes(board.game),
        shown: state.shown,
        scope,
        drawn,
        ground,
        total,
        hidden,
        always,
        selected,
        edit,
        columns,
    })
}
