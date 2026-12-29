//! Most recent sixteen full-size images, shared across all clients of this
//! running Smithbox process. Neither the project nor settings persist them.
mod catalog;
mod compare;
use super::*;
use chrono::Local;
use parking_lot::Mutex;
use sb_io::encoding::to_lower_invariant;
use std::collections::VecDeque;

pub(super) use catalog::tools;

struct Named {
    name: String,
    key: String,
    pixels: Arc<SnapshotPixels>,
    time: String,
}

#[derive(Default)]
pub(super) struct Store(Mutex<VecDeque<Named>>);

impl Store {
    pub(super) fn insert(&self, name: &str, pixels: Arc<SnapshotPixels>) {
        let name = name.trim();
        let mut entries = self.0.lock();
        let key = to_lower_invariant(name);
        entries.retain(|e| e.key != key);
        entries.push_back(Named {
            name: name.to_owned(),
            key,
            pixels,
            time: Local::now().format("%H:%M:%S").to_string(),
        });
        if entries.len() > 16 {
            entries.pop_front();
        }
    }
    fn pair(&self, a: &str, b: &str) -> ToolResult<(Arc<SnapshotPixels>, Arc<SnapshotPixels>)> {
        let entries = self.0.lock();
        let get = |name: &str| {
            if name.trim().is_empty() {
                return Err(ToolError::new("A capture name is required."));
            }
            let key = to_lower_invariant(name.trim());
            entries.iter().find(|e| e.key == key).map(|e| e.pixels.clone()).ok_or_else(|| {
                let names = if entries.is_empty() {
                    "none".to_owned()
                } else {
                    entries.iter().map(|e| e.name.as_str()).collect::<Vec<_>>().join(", ")
                };
                ToolError::new(format!(
                    "No capture named '{name}'. Captures kept: {names}. Give 'name' to an image tool to keep one."
                ))
            })
        };
        Ok((get(a)?, get(b)?))
    }
}

fn list_captures(c: &ToolCall) -> ToolResult<Value> {
    let store = c.host().shared.get::<Store>();
    let captures = store
        .0
        .lock()
        .iter()
        .map(|e| {
            json!({
                "name":e.name,"width":e.pixels.width,"height":e.pixels.height,"time":e.time
            })
        })
        .collect::<Vec<_>>();
    Ok(json!({"captures":captures}))
}

fn compare_captures(c: &ToolCall) -> ToolResult<Reply> {
    let (a, b) = (c.text("a"), c.text("b"));
    let (left, right) = c.host().shared.get::<Store>().pair(a, b)?;
    if left.width != right.width || left.height != right.height {
        return Err(ToolError::new(format!(
            "The captures differ in size ({}x{} and {}x{}); capture both at the same width and height.",
            left.width, left.height, right.width, right.height
        )));
    }
    let threshold = c.integer("threshold").clamp(0, 255) as u8;
    let info = compare::stats(a, b, &left, &right, threshold);
    let sheet = compare::sheet(&left, &right, threshold, limit(c));
    Ok(Reply::picture(sheet.png()?, info))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn replacing_a_name_refreshes_age_and_does_not_mutate_readers() {
        let store = Store::default();
        let image = |n| Arc::new(SnapshotPixels { width: 1, height: 1, rgba: vec![n; 4] });
        for i in 0..16 {
            store.insert(&format!("item{i}"), image(i));
        }
        let previous = store.pair("item0", "item1").unwrap().0;
        store.insert(" ITEM0 ", image(21));
        store.insert("übung", image(21));
        store.insert("ÜBUNG", image(22));
        assert_eq!(store.0.lock().len(), 16);
        assert!(store.pair("item0", "item1").is_err());
        assert_eq!(store.pair(" item0", "Übung").unwrap().0.rgba, [21; 4]);
        assert_eq!(previous.rgba, [0; 4]);
    }
}
