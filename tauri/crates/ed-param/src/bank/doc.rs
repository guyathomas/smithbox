use std::collections::HashMap;
use std::sync::{Arc, OnceLock};

use sb_containers::DcxType;
use sb_contract::{AppError, DocId, Result};
use sb_edit::IdBlocks;
use sb_params::{Column, DetachedRow, Layout, Param, ParamDef, Value};

/// A param of a [`Bank`](super::Bank), with an id for each row. Cheap to clone: a copy is what a save or a comparison works
/// with outside of any lock.
#[derive(Debug, Clone)]
pub struct ParamDoc {
    /// Those of the project are open documents (`sb_edit`). Those of the game and of other projects never are.
    pub id: DocId,
    /// As the files have it: `NpcParam`.
    pub name: String,
    param: Arc<Param>,
    /// The id of each row, in their order.
    rows: Arc<Vec<u32>>,
    changes: u64,
    /// The rows sorted by id, with their index.
    by_uid: OnceLock<Arc<Vec<(u32, u32)>>>,
    /// The indices of the rows, sorted by the ID they have in the game. Of equal ones the first row is first.
    by_id: OnceLock<Arc<Vec<(i32, u32)>>>,
    pub(super) origin: Origin,
}

/// Where a param was read.
#[derive(Debug, Clone)]
pub(super) struct Origin {
    /// Index in [`Bank::files`](super::Bank).
    pub file: usize,
    /// The type that the file has, when it isn't the one that is used. It is written back.
    pub file_type: Option<Option<String>>,
    /// Of a file with one param.
    pub compression: DcxType,
}

fn gone() -> AppError {
    AppError::not_found("The row isn't there any more")
}

impl ParamDoc {
    pub(super) fn new(name: String, param: Param, origin: Origin) -> Self {
        Self {
            id: DocId(0),
            name,
            param: Arc::new(param),
            rows: Arc::default(),
            changes: 0,
            by_uid: OnceLock::new(),
            by_id: OnceLock::new(),
            origin,
        }
    }

    pub(super) fn set_ids(&mut self, id: DocId, rows: std::ops::Range<u32>) {
        self.id = id;
        self.rows = Arc::new(rows.collect());
    }

    /// The document with another content, for one that replaces its file. A row keeps the id of the one with its ID, the
    /// second with that ID the id of the second one, and so on. The others get new ones, which are given too.
    pub(super) fn with_param(
        &self,
        param: Arc<Param>,
        new_ids: impl FnOnce(u32) -> std::ops::Range<u32>,
    ) -> (Self, std::ops::Range<u32>) {
        let mut counts: HashMap<i32, usize> = HashMap::new();
        let known = param.rows().iter().map(|row| {
            let nth = counts.entry(row.id).and_modify(|count| *count += 1).or_insert(0);
            self.rows_with_id(row.id).nth(*nth).map(|index| self.rows[index])
        });
        let known: Vec<_> = known.collect();
        let added = new_ids(known.iter().filter(|id| id.is_none()).count() as u32);
        let mut free = added.clone();
        let rows = known.into_iter().filter_map(|id| id.or_else(|| free.next())).collect();
        let doc = Self {
            param,
            rows: Arc::new(rows),
            changes: self.changes + 1,
            by_uid: OnceLock::new(),
            by_id: OnceLock::new(),
            name: self.name.clone(),
            origin: self.origin.clone(),
            ..*self
        };
        (doc, added)
    }

    /// Its `param_type` is the type to look the paramdef, META and so on up with. The file can have another.
    pub fn param(&self) -> &Param {
        &self.param
    }

    pub(crate) fn shared(&self) -> &Arc<Param> {
        &self.param
    }

    pub(super) fn param_mut(&mut self) -> &mut Param {
        Arc::make_mut(&mut self.param)
    }

    /// The ids of the rows, in their order.
    pub fn rows(&self) -> &[u32] {
        &self.rows
    }

    /// The id of the row at an index.
    ///
    /// # Panics
    /// When there is no such row.
    pub fn row_uid(&self, index: usize) -> u32 {
        self.rows[index]
    }

    /// Where a row is now. `None` when it was removed, or is one of another param.
    pub fn index(&self, row: u32) -> Option<usize> {
        let sorted = self.by_uid.get_or_init(|| {
            let mut sorted: Vec<_> = self.rows.iter().zip(0..).map(|(uid, index)| (*uid, index)).collect();
            sorted.sort_unstable();
            Arc::new(sorted)
        });
        sorted.binary_search_by_key(&row, |(uid, _)| *uid).ok().map(|i| sorted[i].1 as usize)
    }

    fn indices(&self, id: i32) -> &[(i32, u32)] {
        let sorted = self.by_id.get_or_init(|| {
            let mut sorted: Vec<_> = self.param.rows().iter().zip(0..).map(|(row, index)| (row.id, index)).collect();
            sorted.sort_unstable();
            Arc::new(sorted)
        });
        let start = sorted.partition_point(|(other, _)| *other < id);
        let count = sorted[start..].iter().take_while(|(other, _)| *other == id).count();
        &sorted[start..start + count]
    }

    /// The indices of the rows with an ID, which can be several.
    pub fn rows_with_id(&self, id: i32) -> impl ExactSizeIterator<Item = usize> + '_ {
        self.indices(id).iter().map(|(_, index)| *index as usize)
    }

    /// Which of the rows with its ID a row is, from 0. With the ID it is the name of a row in files (names, CSV, patches).
    ///
    /// # Panics
    /// When there is no such row.
    pub fn occurrence(&self, index: usize) -> usize {
        self.rows_with_id(self.param.rows()[index].id).take_while(|other| *other < index).count()
    }

    /// Goes up with every change.
    pub fn changes(&self) -> u64 {
        self.changes
    }

    fn changed(&mut self, order: bool, ids: bool) {
        self.changes += 1;
        if order {
            self.by_uid = OnceLock::new();
        }
        if order || ids {
            self.by_id = OnceLock::new();
        }
    }
}

/// Changes a param. For actions only: nothing here is undoable by itself, and the unsaved mark is that of the action.
/// A call that fails has changed nothing.
pub struct DocEdit<'a> {
    pub(super) doc: &'a mut ParamDoc,
    pub(super) blocks: &'a mut IdBlocks<DocId>,
}

impl DocEdit<'_> {
    pub fn doc(&self) -> &ParamDoc {
        self.doc
    }

    fn index(&self, row: u32) -> Result<usize> {
        self.doc.index(row).ok_or_else(gone)
    }

    /// Sets a field and gives the old value. The value has to be of the field's type (`Column::parse_value`,
    /// `Value::convert`).
    pub fn set(&mut self, row: u32, column: &Column, value: &Value) -> Result<Value> {
        let index = self.index(row)?;
        let old = self.doc.param.value(index, column)?;
        self.doc.param_mut().set_value(index, column, value)?;
        self.doc.changed(false, false);
        Ok(old)
    }

    /// Sets all fields at once and gives the old bytes.
    pub fn set_data(&mut self, row: u32, data: &[u8]) -> Result<Vec<u8>> {
        let index = self.index(row)?;
        let old = self.doc.param.row_data(index)?.to_vec();
        self.doc.param_mut().set_row_data(index, data)?;
        self.doc.changed(false, false);
        Ok(old)
    }

    pub fn set_id(&mut self, row: u32, id: i32) -> Result<i32> {
        let index = self.index(row)?;
        let row = self.doc.param_mut().row_mut(index).ok_or_else(gone)?;
        let old = std::mem::replace(&mut row.id, id);
        self.doc.changed(false, true);
        Ok(old)
    }

    pub fn set_name(&mut self, row: u32, name: Option<String>) -> Result<Option<String>> {
        let index = self.index(row)?;
        let row = self.doc.param_mut().row_mut(index).ok_or_else(gone)?;
        let old = std::mem::replace(&mut row.name, name);
        self.doc.changed(false, false);
        Ok(old)
    }

    /// Puts rows in, each with the index it has **afterwards**, in rising order. This is what [`remove`](Self::remove)
    /// gives, so it undoes that. The ids are new ones of the project, or those that the rows had before they were removed.
    pub fn insert(&mut self, rows: Vec<(usize, u32, DetachedRow)>) -> Result<()> {
        if rows.is_empty() {
            return Ok(());
        }
        let (old, size) = (self.doc.rows.len(), self.doc.param.row_size().unwrap_or(0) as usize);
        let mut uids: Vec<_> = rows.iter().map(|(_, uid, _)| *uid).collect();
        uids.sort_unstable();
        let is_ordered = rows.is_sorted_by(|(a, ..), (b, ..)| a < b);
        if !is_ordered || rows.last().is_some_and(|(index, ..)| *index >= old + rows.len()) {
            return Err(AppError::internal("Rows were added at places that don't fit"));
        }
        if uids.windows(2).any(|pair| pair[0] == pair[1])
            || uids.iter().any(|uid| self.blocks.get(*uid).is_some_and(|doc| *doc != self.doc.id))
            || uids.iter().any(|uid| self.doc.index(*uid).is_some())
        {
            return Err(AppError::internal("A row that is added has the id of another"));
        }
        if let Some((_, _, row)) = rows.iter().find(|(.., row)| row.data.len() != size) {
            return Err(AppError::invalid(format!(
                "A row of {} has {} bytes instead of {size}",
                self.doc.name,
                row.data.len()
            )));
        }

        let mut order = Vec::with_capacity(old + rows.len());
        let mut new_uids = Vec::with_capacity(old + rows.len());
        let mut kept = 0..old;
        for (added, (index, uid, _)) in rows.iter().enumerate() {
            while order.len() < *index {
                let next = kept.next().unwrap_or_default();
                order.push(next);
                new_uids.push(self.doc.rows[next]);
            }
            order.push(old + added);
            new_uids.push(*uid);
        }
        new_uids.extend(kept.clone().map(|index| self.doc.rows[index]));
        order.extend(kept);

        // Everything that could fail was checked
        let param = self.doc.param_mut();
        for (.., row) in rows {
            param.add_row(row)?;
        }
        param.set_row_order(&order)?;
        self.doc.rows = Arc::new(new_uids);
        for uid in uids {
            if self.blocks.get(uid).is_none() {
                self.blocks.insert(uid..uid + 1, self.doc.id);
            }
        }
        self.doc.changed(true, true);
        Ok(())
    }

    /// Takes rows out and gives them with the index they had, for [`insert`](Self::insert). Their ids stay theirs.
    pub fn remove(&mut self, rows: &[u32]) -> Result<Vec<(usize, u32, DetachedRow)>> {
        let mut indices = rows.iter().map(|row| self.index(*row)).collect::<Result<Vec<_>>>()?;
        indices.sort_unstable();
        indices.dedup();
        let removed = indices
            .iter()
            .map(|index| Ok((*index, self.doc.rows[*index], self.doc.param.copy_row(*index)?)))
            .collect::<Result<Vec<_>>>()?;
        if removed.is_empty() {
            return Ok(removed);
        }
        let mut gone = indices.iter().copied().peekable();
        let kept: Vec<_> = (0..self.doc.rows.len()).filter(|index| gone.next_if_eq(index).is_none()).collect();
        self.doc.param_mut().set_row_order(&kept)?;
        self.doc.rows = Arc::new(kept.iter().map(|index| self.doc.rows[*index]).collect());
        self.doc.changed(true, true);
        Ok(removed)
    }

    /// Puts the rows in this order, which has to have each of them once, and gives the old one.
    pub fn reorder(&mut self, rows: &[u32]) -> Result<Vec<u32>> {
        let order = rows.iter().map(|row| self.index(*row)).collect::<Result<Vec<_>>>()?;
        if order.len() != self.doc.rows.len() {
            return Err(AppError::internal("An order of rows leaves some out"));
        }
        // Fails when one is there twice, before it changes anything
        self.doc.param_mut().set_row_order(&order)?;
        let old = std::mem::replace(&mut self.doc.rows, Arc::new(rows.to_vec()));
        self.doc.changed(true, true);
        Ok(old.to_vec())
    }
}

/// The settings of Dark Souls III that have no rows (`StructParam.cs`). Bytes behind the last field are kept, unlike in C#.
#[derive(Debug, Clone)]
pub struct StayParam {
    /// An open document, when it is the project's.
    pub id: DocId,
    /// The one object in it, as a row is one of a param.
    pub uid: u32,
    /// Without the extension.
    pub name: String,
    def: Arc<ParamDef>,
    columns: Vec<Column>,
    data: Vec<u8>,
}

impl StayParam {
    pub(super) fn read(name: String, data: &[u8], def: &Arc<ParamDef>) -> Result<Self> {
        let layout = Layout::of(def, u64::MAX)?;
        if data.len() < layout.row_size as usize {
            return Err(AppError::invalid(format!("It has {} bytes instead of {}", data.len(), layout.row_size)));
        }
        let (id, columns) = (DocId(0), layout.columns);
        Ok(Self { id, uid: 0, name, def: def.clone(), columns, data: data.to_vec() })
    }

    pub fn def(&self) -> &Arc<ParamDef> {
        &self.def
    }

    pub fn columns(&self) -> &[Column] {
        &self.columns
    }

    pub fn value(&self, column: &Column) -> Result<Value> {
        Ok(column.read(&self.data, false)?)
    }

    /// The file.
    pub fn data(&self) -> &[u8] {
        &self.data
    }

    pub(super) fn set(&mut self, column: &Column, value: &Value) -> Result<Value> {
        let old = self.value(column)?;
        column.write(&mut self.data, false, value)?;
        Ok(old)
    }
}

impl ParamDoc {
    /// A single param outside a bank, for building a merged regulation in isolation.
    /// Its row IDs are local to this copy and are never passed to a project.
    pub(crate) fn detached(name: &str, param: Param) -> Result<Self> {
        let end = u32::try_from(param.rows().len()).map_err(|_| AppError::invalid("Too many rows"))?;
        let origin = Origin { file: 0, file_type: None, compression: DcxType::None };
        let mut doc = Self::new(name.to_owned(), param, origin);
        doc.set_ids(DocId(0), 0..end);
        Ok(doc)
    }
}
