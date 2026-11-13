//! Creature list edits and the order-independent memorization partition.
use super::*;
use crate::store::Op;
use tables::{MEM_COUNT, MEM_START};

fn partition(message: &str) -> Diagnostic {
    Diagnostic::error(
        Code::MemorizationPartition,
        Some(section_path(SectionId::SpellMemInfo)),
        message.into(),
    )
}

impl Doc {
    pub(super) fn normalized_count(&self, owner: usize) -> Option<usize> {
        let ranges = self.mem_ranges().ok()?;
        let &(start, count) = ranges.get(owner)?;
        let total = self.count(Section::MemorizedSpells)?;
        let available = (start.min(total)..(start + count).min(total))
            .filter(|&index| {
                !ranges
                    .iter()
                    .enumerate()
                    .any(|(i, &(s, n))| i != owner && index >= s && index < s + n)
            })
            .count();
        (available < count).then_some(available)
    }

    fn records_mut(&mut self, section: Section) -> Result<&mut Vec<Vec<u8>>, Diagnostic> {
        match &mut self.sections[section.index()] {
            Records::Readable { records, .. } => Ok(records),
            Records::Unreadable => Err(unreadable(section.id())),
        }
    }

    fn mem_ranges(&self) -> Result<Vec<(usize, usize)>, Diagnostic> {
        let start = SPELL_MEM_INFO
            .field(MEM_START)
            .ok_or_else(|| partition("missing start field"))?;
        let count = SPELL_MEM_INFO
            .field(MEM_COUNT)
            .ok_or_else(|| partition("missing count field"))?;
        self.records(Section::SpellMemInfo)?
            .iter()
            .map(|row| {
                Ok((
                    uint(row, 0, start).ok_or_else(|| partition("unreadable start"))?,
                    uint(row, 0, count).ok_or_else(|| partition("unreadable count"))?,
                ))
            })
            .collect()
    }

    fn set_range(&mut self, owner: usize, start: usize, count: usize) -> Result<(), Diagnostic> {
        let row = self.record_mut(Place::Record(Section::SpellMemInfo, owner))?;
        put(
            row,
            SPELL_MEM_INFO
                .field(MEM_START)
                .ok_or_else(|| partition("missing start field"))?,
            as_i64(start),
        )?;
        put(
            row,
            SPELL_MEM_INFO
                .field(MEM_COUNT)
                .ok_or_else(|| partition("missing count field"))?,
            as_i64(count),
        )
    }

    pub(super) fn check_memorization(&self) -> Result<(), Diagnostic> {
        let (Ok(ranges), Ok(records)) = (self.mem_ranges(), self.records(Section::MemorizedSpells)) else {
            return Ok(());
        };
        let mut occupied = vec![false; records.len()];
        for (owner, (start, count)) in ranges.into_iter().enumerate() {
            let end = start
                .checked_add(count)
                .ok_or_else(|| partition("memorization range overflow"))?;
            if end > records.len() {
                return Err(partition(&format!(
                    "memorization entry {owner} range {start}..{end} exceeds {} spells",
                    records.len()
                )));
            }
            for used in &mut occupied[start..end] {
                if *used {
                    return Err(partition("memorization ranges overlap"));
                }
                *used = true;
            }
        }
        if occupied.contains(&false) {
            return Err(partition("memorized spells have no owning entry"));
        }
        Ok(())
    }

    fn owner(&self, index: usize) -> Result<usize, Diagnostic> {
        self.mem_ranges()?
            .iter()
            .position(|&(start, count)| index >= start && index < start + count)
            .ok_or_else(|| partition("memorized spell has no owning entry"))
    }

    fn shift_ranges(&mut self, at: usize, delta: i64, owner: Option<usize>) -> Result<(), Diagnostic> {
        let total = self.records(Section::MemorizedSpells)?.len();
        for (i, (start, count)) in self.mem_ranges()?.into_iter().enumerate() {
            if owner == Some(i) {
                let count =
                    usize::try_from(as_i64(count) + delta).map_err(|_| partition("negative memorization count"))?;
                self.set_range(i, start, count)?;
            } else {
                let shifted = as_i64(start) + if start >= at { delta } else { 0 };
                let shifted = if count == 0 {
                    shifted.clamp(0, as_i64(total))
                } else {
                    shifted
                };
                let shifted = usize::try_from(shifted).map_err(|_| partition("negative memorization start"))?;
                self.set_range(i, shifted, count)?;
            }
        }
        Ok(())
    }

    fn insert_child(&mut self, owner: usize, within: Option<usize>, row: Vec<u8>) -> Result<usize, Diagnostic> {
        let ranges = self.mem_ranges()?;
        let &(mut start, count) = ranges
            .get(owner)
            .ok_or_else(|| no_record(SectionId::SpellMemInfo, owner, ranges.len()))?;
        let within = within.unwrap_or(count);
        if within > count {
            return Err(partition("child insertion lies outside the owner's range"));
        }
        if count == 0 && ranges.iter().any(|&(s, n)| start > s && start < s + n) {
            start = self.records(Section::MemorizedSpells)?.len();
            self.set_range(owner, start, 0)?;
        }
        let at = start + within;
        let records = self.records_mut(Section::MemorizedSpells)?;
        if at > records.len() {
            return Err(partition("child insertion lies outside the spell list"));
        }
        records.insert(at, row);
        self.shift_ranges(at, 1, Some(owner))?;
        self.check_memorization()?;
        Ok(at)
    }

    pub(super) fn apply(&mut self, op: &Op) -> Result<Option<usize>, Diagnostic> {
        self.require_editable()?;
        match *op {
            Op::AddChild {
                owner_section: 2,
                owner_index,
                section: 3,
            } => {
                return self
                    .insert_child(owner_index, None, vec![0; MEMORIZED_SPELL.size])
                    .map(Some);
            }
            Op::InsertChild {
                owner_section: 2,
                owner_index,
                section: 3,
                at,
            } => {
                return self
                    .insert_child(owner_index, Some(at), vec![0; MEMORIZED_SPELL.size])
                    .map(Some);
            }
            Op::AddChild { .. } | Op::InsertChild { .. } => {
                return Err(partition("CRE child edits need a memorization entry"));
            }
            Op::Add { .. } | Op::Insert { .. } | Op::Remove { .. } | Op::Duplicate { .. } | Op::Reorder { .. } => {}
        }
        let (section, index) = match *op {
            Op::Add { section } => (section, None),
            Op::Insert { section, at } => (section, Some(at)),
            Op::Remove { section, index } | Op::Duplicate { section, index } | Op::Reorder { section, index, .. } => {
                (section, Some(index))
            }
            Op::AddChild { .. } | Op::InsertChild { .. } => unreachable!(),
        };
        let section = SECTIONS
            .get(section.wrapping_sub(1) as usize)
            .copied()
            .ok_or_else(|| partition("CRE header and item slots have fixed structure"))?;
        let count = self.records(section)?.len();
        let index = index.unwrap_or(count);
        let inserting = matches!(op, Op::Add { .. } | Op::Insert { .. });
        if index > count || (!inserting && index == count) {
            return Err(no_record(section.id(), index, count));
        }
        if section == Section::MemorizedSpells {
            return self.edit_child(op, index);
        }
        if section == Section::SpellMemInfo {
            return self.edit_owner(op, index);
        }
        let size = layout(section, self.effect_version).size;
        let result = match *op {
            Op::Add { .. } | Op::Insert { .. } => {
                self.records_mut(section)?.insert(index, vec![0; size]);
                Some(index)
            }
            Op::Duplicate { .. } => {
                let row = self.records(section)?[index].clone();
                self.records_mut(section)?.insert(index + 1, row);
                Some(index + 1)
            }
            Op::Remove { .. } => {
                self.records_mut(section)?.remove(index);
                None
            }
            Op::Reorder { to, .. } => {
                if to >= count {
                    return Err(no_record(section.id(), to, count));
                }
                self.records_mut(section)?.swap(index, to);
                None
            }
            Op::AddChild { .. } | Op::InsertChild { .. } => unreachable!(),
        };
        if section == Section::Items {
            for slot in 0..ITEM_REF_SLOT_COUNT {
                let value = self.slot(slot)?;
                let shifted = match *op {
                    Op::Add { .. } | Op::Insert { .. } if value >= as_i64(index) => value + 1,
                    Op::Duplicate { .. } if value > as_i64(index) => value + 1,
                    Op::Remove { .. } if value == as_i64(index) => EMPTY,
                    Op::Remove { .. } if value > as_i64(index) => value - 1,
                    Op::Reorder { to, .. } if value == as_i64(index) => as_i64(to),
                    Op::Reorder { to, .. } if value == as_i64(to) => as_i64(index),
                    Op::Add { .. }
                    | Op::Insert { .. }
                    | Op::Remove { .. }
                    | Op::Duplicate { .. }
                    | Op::Reorder { .. }
                    | Op::AddChild { .. }
                    | Op::InsertChild { .. } => value,
                };
                self.write_slot(slot, shifted)?;
            }
        }
        Ok(result)
    }

    fn edit_child(&mut self, op: &Op, index: usize) -> Result<Option<usize>, Diagnostic> {
        let section = Section::MemorizedSpells;
        match *op {
            Op::Remove { .. } => {
                let owner = self.owner(index).ok();
                self.records_mut(section)?.remove(index);
                self.shift_ranges(index, -1, owner)?;
                // Removing an orphan can repair one of several gaps in separate edits.
                if owner.is_some() {
                    self.check_memorization()?;
                }
                Ok(None)
            }
            Op::Duplicate { .. } => {
                let owner = self.owner(index)?;
                let start = self.mem_ranges()?[owner].0;
                let row = self.records(section)?[index].clone();
                self.insert_child(owner, Some(index + 1 - start), row).map(Some)
            }
            Op::Reorder { to, .. } => {
                let count = self.records(section)?.len();
                if to >= count {
                    return Err(no_record(section.id(), to, count));
                }
                if self.owner(index)? != self.owner(to)? {
                    return Err(partition("memorized spell reorder crosses owners"));
                }
                self.records_mut(section)?.swap(index, to);
                self.check_memorization()?;
                Ok(None)
            }
            Op::Add { .. } | Op::Insert { .. } | Op::AddChild { .. } | Op::InsertChild { .. } => {
                Err(partition("adding a memorized spell requires an owning entry"))
            }
        }
    }

    fn edit_owner(&mut self, op: &Op, index: usize) -> Result<Option<usize>, Diagnostic> {
        let owners = Section::SpellMemInfo;
        let children = Section::MemorizedSpells;
        let result = match *op {
            Op::Add { .. } | Op::Insert { .. } => {
                self.records_mut(owners)?.insert(index, vec![0; SPELL_MEM_INFO.size]);
                Some(index)
            }
            Op::Remove { .. } => {
                let (start, count) = self.mem_ranges()?[index];
                let total = self.records(children)?.len();
                self.records_mut(children)?
                    .drain(start.min(total)..(start + count).min(total));
                self.records_mut(owners)?.remove(index);
                self.shift_ranges(start + count, -as_i64(count), None)?;
                None
            }
            Op::Duplicate { .. } => {
                let (start, count) = self.mem_ranges()?[index];
                let end = start + count;
                let source = self
                    .records(children)?
                    .get(start..end)
                    .ok_or_else(|| partition("cannot duplicate an out-of-bounds memorization range"))?
                    .to_vec();
                let row = self.records(owners)?[index].clone();
                self.records_mut(children)?.splice(end..end, source);
                self.shift_ranges(end, as_i64(count), None)?;
                self.records_mut(owners)?.insert(index + 1, row);
                self.set_range(index + 1, end, count)?;
                Some(index + 1)
            }
            Op::Reorder { to, .. } => {
                let count = self.records(owners)?.len();
                if to >= count {
                    return Err(no_record(owners.id(), to, count));
                }
                self.records_mut(owners)?.swap(index, to);
                None
            }
            Op::AddChild { .. } | Op::InsertChild { .. } => {
                return Err(partition("invalid memorization entry operation"));
            }
        };
        self.check_memorization()?;
        Ok(result)
    }
}
