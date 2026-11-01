//! DLG V1: a state table, a transition table, and three (offset, length) tables addressing a trailing block of
//! trigger and action text. Reading keeps the state and transition records as stored and resolves the three text
//! tables; building lays the file out as the reference writer does: the five tables in wire order right after the
//! header, then every string appended in table order, no dedup and no terminator.

const HEADER_SIZE: usize = 0x30;
const HEADER_WITH_INTERRUPT_SIZE: usize = 0x34;
const STATE_SIZE: usize = 16;
const TRANSITION_SIZE: usize = 32;
const TEXT_REF_SIZE: usize = 8;

/// A dialog's content: everything but the counts and offsets, which the build derives.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Dlg {
    /// The interrupt-flags dword later engines append to the header; absent in the 48-byte BG1-era header.
    pub interrupt: Option<u32>,
    states: Vec<[u8; STATE_SIZE]>,
    transitions: Vec<[u8; TRANSITION_SIZE]>,
    /// Trigger texts, indexed by a state's trigger index.
    pub state_triggers: Vec<Vec<u8>>,
    /// Trigger texts, indexed by a transition's trigger index.
    pub transition_triggers: Vec<Vec<u8>>,
    /// Action texts, indexed by a transition's action index.
    pub actions: Vec<Vec<u8>>,
}

fn u32_at(bytes: &[u8], at: usize) -> u32 {
    let mut word = [0u8; 4];
    word.copy_from_slice(&bytes[at..at + 4]);
    u32::from_le_bytes(word)
}

/// The first span that does not lie inside `size`, as the sentence to report it with.
fn first_overrun(spans: &[(String, u64, u64)], size: usize) -> Option<String> {
    spans
        .iter()
        .find(|(_, offset, length)| offset + length > size as u64)
        .map(|(name, offset, length)| format!("{name} does not fit - {offset}+{length} in {size} bytes"))
}

/// Reads a DLG, refusing one whose tables or text refs do not fit the file before reading any of them.
///
/// # Errors
/// A file shorter than the header, or a table or text range past its end, named as the TypeScript reader names it.
pub fn read(bytes: &[u8]) -> Result<Dlg, String> {
    if bytes.len() < HEADER_SIZE {
        return Err(format!(
            "Truncated DLG: {} bytes, need at least {HEADER_SIZE}",
            bytes.len()
        ));
    }
    let field = |n: usize| u64::from(u32_at(bytes, 8 + 4 * n));
    let (state_count, state_offset) = (field(0), field(1));
    let (transition_count, transition_offset) = (field(2), field(3));
    let (state_trigger_offset, state_trigger_count) = (field(4), field(5));
    let (transition_trigger_offset, transition_trigger_count) = (field(6), field(7));
    let (action_offset, action_count) = (field(8), field(9));
    // The version does not tell the two header lengths apart: the dword at 0x30 is the header's only when no
    // table starts before 0x34, and an offset of 0 addresses no table.
    let lowest = [
        state_offset,
        transition_offset,
        state_trigger_offset,
        transition_trigger_offset,
        action_offset,
    ]
    .into_iter()
    .filter(|&o| o > 0)
    .min();
    let has_interrupt =
        bytes.len() >= HEADER_WITH_INTERRUPT_SIZE && lowest.is_none_or(|o| o >= HEADER_WITH_INTERRUPT_SIZE as u64);
    let header_size = if has_interrupt {
        HEADER_WITH_INTERRUPT_SIZE
    } else {
        HEADER_SIZE
    };
    let tables = [
        ("header".to_owned(), 0, header_size as u64),
        ("state table".to_owned(), state_offset, state_count * STATE_SIZE as u64),
        (
            "transition table".to_owned(),
            transition_offset,
            transition_count * TRANSITION_SIZE as u64,
        ),
        (
            "state trigger table".to_owned(),
            state_trigger_offset,
            state_trigger_count * TEXT_REF_SIZE as u64,
        ),
        (
            "transition trigger table".to_owned(),
            transition_trigger_offset,
            transition_trigger_count * TEXT_REF_SIZE as u64,
        ),
        (
            "action table".to_owned(),
            action_offset,
            action_count * TEXT_REF_SIZE as u64,
        ),
    ];
    if let Some(overrun) = first_overrun(&tables, bytes.len()) {
        return Err(format!("Truncated DLG: {overrun}"));
    }
    let records = |offset: u64, count: u64, size: usize| -> Vec<usize> {
        (0..count as usize).map(|i| offset as usize + i * size).collect()
    };
    let refs = |offset: u64, count: u64| -> Vec<(u64, u64)> {
        records(offset, count, TEXT_REF_SIZE)
            .into_iter()
            .map(|at| (u64::from(u32_at(bytes, at)), u64::from(u32_at(bytes, at + 4))))
            .collect()
    };
    let ref_lists = [
        ("state trigger", refs(state_trigger_offset, state_trigger_count)),
        (
            "transition trigger",
            refs(transition_trigger_offset, transition_trigger_count),
        ),
        ("action", refs(action_offset, action_count)),
    ];
    let spans: Vec<(String, u64, u64)> = ref_lists
        .iter()
        .flat_map(|(name, list)| {
            list.iter()
                .enumerate()
                .map(move |(i, &(offset, length))| (format!("{name} {i}"), offset, length))
        })
        .collect();
    if let Some(overrun) = first_overrun(&spans, bytes.len()) {
        return Err(format!("Truncated DLG: {overrun}"));
    }
    let texts = |list: &[(u64, u64)]| -> Vec<Vec<u8>> {
        list.iter()
            .map(|&(offset, length)| bytes[offset as usize..(offset + length) as usize].to_vec())
            .collect()
    };
    let fixed = |at: usize| -> [u8; STATE_SIZE] {
        let mut record = [0u8; STATE_SIZE];
        record.copy_from_slice(&bytes[at..at + STATE_SIZE]);
        record
    };
    let transition = |at: usize| -> [u8; TRANSITION_SIZE] {
        let mut record = [0u8; TRANSITION_SIZE];
        record.copy_from_slice(&bytes[at..at + TRANSITION_SIZE]);
        record
    };
    let [(_, state_triggers), (_, transition_triggers), (_, actions)] = &ref_lists;
    Ok(Dlg {
        interrupt: has_interrupt.then(|| u32_at(bytes, HEADER_SIZE)),
        states: records(state_offset, state_count, STATE_SIZE)
            .into_iter()
            .map(fixed)
            .collect(),
        transitions: records(transition_offset, transition_count, TRANSITION_SIZE)
            .into_iter()
            .map(transition)
            .collect(),
        state_triggers: texts(state_triggers),
        transition_triggers: texts(transition_triggers),
        actions: texts(actions),
    })
}

fn put_u32(out: &mut [u8], at: usize, value: usize) -> Result<(), String> {
    let value = u32::try_from(value).map_err(|_| format!("{value} does not fit a DLG's 32-bit field"))?;
    out[at..at + 4].copy_from_slice(&value.to_le_bytes());
    Ok(())
}

impl Dlg {
    /// The dialog in the reference writer's layout.
    ///
    /// # Errors
    /// A count, offset or length past 32 bits.
    pub fn build(&self) -> Result<Vec<u8>, String> {
        let header_size = if self.interrupt.is_some() {
            HEADER_WITH_INTERRUPT_SIZE
        } else {
            HEADER_SIZE
        };
        let state_offset = header_size;
        let transition_offset = state_offset + self.states.len() * STATE_SIZE;
        let state_trigger_offset = transition_offset + self.transitions.len() * TRANSITION_SIZE;
        let transition_trigger_offset = state_trigger_offset + self.state_triggers.len() * TEXT_REF_SIZE;
        let action_offset = transition_trigger_offset + self.transition_triggers.len() * TEXT_REF_SIZE;
        let text_offset = action_offset + self.actions.len() * TEXT_REF_SIZE;
        let texts: Vec<&Vec<u8>> = self
            .state_triggers
            .iter()
            .chain(&self.transition_triggers)
            .chain(&self.actions)
            .collect();
        let size = text_offset + texts.iter().map(|t| t.len()).sum::<usize>();
        let mut out = vec![0u8; size];
        out[0..4].copy_from_slice(b"DLG ");
        out[4..8].copy_from_slice(b"V1.0");
        for (n, value) in [
            self.states.len(),
            state_offset,
            self.transitions.len(),
            transition_offset,
            state_trigger_offset,
            self.state_triggers.len(),
            transition_trigger_offset,
            self.transition_triggers.len(),
            action_offset,
            self.actions.len(),
        ]
        .into_iter()
        .enumerate()
        {
            put_u32(&mut out, 8 + 4 * n, value)?;
        }
        if let Some(interrupt) = self.interrupt {
            out[HEADER_SIZE..HEADER_SIZE + 4].copy_from_slice(&interrupt.to_le_bytes());
        }
        for (i, state) in self.states.iter().enumerate() {
            let at = state_offset + i * STATE_SIZE;
            out[at..at + STATE_SIZE].copy_from_slice(state);
        }
        for (i, transition) in self.transitions.iter().enumerate() {
            let at = transition_offset + i * TRANSITION_SIZE;
            out[at..at + TRANSITION_SIZE].copy_from_slice(transition);
        }
        // One flat ref list over the three tables, in the order the strings are appended.
        let mut text_at = text_offset;
        for (i, text) in texts.iter().enumerate() {
            let at = state_trigger_offset + i * TEXT_REF_SIZE;
            put_u32(&mut out, at, text_at)?;
            put_u32(&mut out, at + 4, text.len())?;
            out[text_at..text_at + text.len()].copy_from_slice(text);
            text_at += text.len();
        }
        Ok(out)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// One state, one transition carrying a trigger and an action, the interrupt dword present.
    fn sample() -> Dlg {
        let mut transition = [0u8; TRANSITION_SIZE];
        transition[0] = 0b110;
        transition[0x14..0x1c].copy_from_slice(b"NEXTDLG\0");
        Dlg {
            interrupt: Some(1),
            states: vec![[7u8; STATE_SIZE]],
            transitions: vec![transition],
            state_triggers: vec![b"True()".to_vec()],
            transition_triggers: vec![b"Global(\"x\",\"GLOBAL\",0)".to_vec()],
            actions: vec![b"GiveItemCreate(\"ring07\",Player1,0,0,0)\r\n".to_vec()],
        }
    }

    #[test]
    fn a_built_dialog_reads_back_as_the_same_content() -> Result<(), String> {
        let dlg = sample();
        assert_eq!(read(&dlg.build()?)?, dlg);
        Ok(())
    }

    #[test]
    fn the_layout_is_tables_in_wire_order_then_texts_in_table_order() -> Result<(), String> {
        let bytes = sample().build()?;
        let word = |at: usize| u32_at(&bytes, at);
        // Header with interrupt, one state, one transition, three single-entry ref tables.
        assert_eq!(
            [word(0x0c), word(0x14), word(0x18), word(0x20), word(0x28)],
            [0x34, 0x44, 0x64, 0x6c, 0x74]
        );
        let text_start = 0x7c;
        assert_eq!([word(0x64), word(0x68)], [text_start, 6]);
        assert_eq!(&bytes[text_start as usize..text_start as usize + 6], b"True()");
        Ok(())
    }

    #[test]
    fn a_header_without_room_for_the_interrupt_reads_as_the_short_one() -> Result<(), String> {
        let mut dlg = sample();
        dlg.interrupt = None;
        let bytes = dlg.build()?;
        assert_eq!(u32_at(&bytes, 0x0c), 0x30);
        assert_eq!(read(&bytes)?.interrupt, None);
        Ok(())
    }

    #[test]
    fn a_text_ref_past_the_end_is_refused_by_name() -> Result<(), String> {
        let mut bytes = sample().build()?;
        let end = bytes.len();
        bytes.truncate(end - 1);
        assert_eq!(
            read(&bytes),
            Err(format!(
                "Truncated DLG: action 0 does not fit - {}+40 in {} bytes",
                end - 40,
                end - 1
            ))
        );
        assert_eq!(
            read(&bytes[..10]),
            Err("Truncated DLG: 10 bytes, need at least 48".to_owned())
        );
        Ok(())
    }
}
