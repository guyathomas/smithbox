//! Stage a merged script in the same operation list as a hand edit. Unchanged events and
//! instructions retain their identities so references, views and undo continue to work.
use std::collections::HashMap;

use sb_contract::Result;
use sb_core::merge::alignment::align;
use sb_scripts::emevd::Emevd;

use super::{EventEdit, EventSource, LineSource, Op};

impl EventEdit<'_> {
    pub(crate) fn merge_file(&mut self, file: u32, result: Emevd) -> Result<()> {
        let content = self.data.file(file)?.read()?;
        let head = content.head();
        if head.linked_file_offsets != result.linked_file_offsets || head.string_data != result.string_data {
            self.note(
                file,
                &[file],
                false,
                Op::Properties { file, links: result.linked_file_offsets, strings: result.string_data },
            );
        }
        let mut present = HashMap::<i64, Vec<_>>::new();
        for current in content.events().iter().rev() {
            present.entry(current.event().id).or_default().push(current);
        }
        let mut events = Vec::with_capacity(result.events.len());
        for event in result.events {
            let Some(doc) = present.get_mut(&event.id).and_then(Vec::pop) else {
                events.push(EventSource::New(event));
                continue;
            };
            let uid = doc.uid;
            let old = doc.event();
            events.push(EventSource::Old(uid));
            if old.rest_behavior != event.rest_behavior {
                self.set_rest_behavior(uid, event.rest_behavior)?;
            }
            if old.empty_parameters_offset != event.empty_parameters_offset {
                self.note(file, &[uid], false, Op::EmptyOffset { event: uid, offset: event.empty_parameters_offset });
            }
            if old.instructions == event.instructions && old.parameters == event.parameters {
                continue;
            }
            let kept = align(event.instructions.len(), old.instructions.len(), |i, j| {
                event.instructions[i] == old.instructions[j]
            });
            let lines = event
                .instructions
                .into_iter()
                .enumerate()
                .map(|(i, line)| match kept.as_ref().and_then(|map| map[i]) {
                    Some(index) => LineSource::Old(doc.lines()[index]),
                    None => LineSource::New(line),
                })
                .collect();
            self.set_lines(uid, lines, event.parameters)?;
        }
        self.set_events(file, events)?;
        Ok(())
    }
}
