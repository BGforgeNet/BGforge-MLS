//! Evaluated dialog content and edits, independent of any output format.
use crate::{DiagnosticLocation, Value};
use oxc_syntax::number::ToJsString;
use std::{cmp::Ordering, fmt};

/// A finite integer state number. Arithmetic values remain signed int32; replacement keys also accept
/// larger integer labels. Zero is normalized so equality and total ordering agree.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct StateNumber(f64);
impl StateNumber {
    pub fn new(value: f64) -> Option<Self> {
        (value.is_finite() && value.fract() == 0.0).then_some(Self(if value == 0.0 { 0.0 } else { value }))
    }
}
impl From<i32> for StateNumber {
    fn from(value: i32) -> Self {
        Self(f64::from(value))
    }
}
// Construction excludes NaN and normalizes negative zero.
impl Eq for StateNumber {}
impl Ord for StateNumber {
    fn cmp(&self, other: &Self) -> Ordering {
        self.0.total_cmp(&other.0)
    }
}
impl PartialOrd for StateNumber {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}
impl fmt::Display for StateNumber {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(&self.0.to_js_string())
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EngineCall {
    pub name: String,
    pub arguments: Vec<Value>,
}
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Predicate {
    pub call: EngineCall,
    pub negated: bool,
}
/// All groups must hold; each group contains alternatives.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Trigger(pub Vec<Vec<Predicate>>);
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Text {
    Translation {
        id: i32,
        sound: Option<String>,
    },
    StringTable {
        id: i32,
        sound: Option<String>,
    },
    Literal {
        text: String,
        sound: Option<String>,
    },
    Assigned {
        id: i32,
        text: String,
        sound: Option<String>,
    },
    Gendered {
        male: Box<Self>,
        female: Box<Self>,
    },
}
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub enum Destination {
    Local(String),
    #[default]
    Exit,
    External {
        dialog: String,
        state: String,
        if_exists: bool,
    },
    Copy {
        dialog: String,
        state: String,
        safe: bool,
        late: bool,
    },
}
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Transition {
    pub trigger: Trigger,
    pub reply: Option<Text>,
    pub actions: Vec<EngineCall>,
    pub destination: Destination,
    pub journal: Option<Text>,
    pub solved_journal: Option<Text>,
    pub unsolved_journal: Option<Text>,
    pub flags: Option<i32>,
}
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct State {
    pub label: String,
    pub trigger: Trigger,
    pub weight: Option<i32>,
    pub texts: Vec<Text>,
    pub transitions: Vec<Transition>,
    pub origin: Option<DiagnosticLocation>,
}
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Speech {
    pub speaker: Option<String>,
    pub trigger: Trigger,
    pub if_exists: bool,
    pub texts: Vec<Text>,
    pub actions: Vec<EngineCall>,
}
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Continuation {
    Exit,
    State {
        dialog: String,
        state: String,
    },
    Copy {
        dialog: String,
        state: String,
        safe: bool,
        late: bool,
    },
    Choices(Vec<Transition>),
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Placement {
    First,
    Last,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AppendTiming {
    Normal,
    Early,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum InterjectionMode {
    Return,
    Copy,
    CopyPreservingSpeakerActions,
}
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Edit {
    Create {
        dialog: String,
        non_pausing: bool,
        states: Vec<State>,
    },
    Append {
        dialog: String,
        timing: AppendTiming,
        if_exists: bool,
        states: Vec<State>,
    },
    Extend {
        dialog: String,
        state: String,
        placement: Placement,
        position: Option<i32>,
        transitions: Vec<Transition>,
    },
    Conversation {
        dialog: String,
        label: String,
        trigger: Trigger,
        weight: Option<i32>,
        speeches: Vec<Speech>,
        continuation: Continuation,
    },
    Interjection {
        dialog: String,
        state: String,
        variable: String,
        mode: InterjectionMode,
        safe: bool,
        speeches: Vec<Speech>,
        continuation: Option<Continuation>,
    },
    Patch(Patch),
}
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Patch {
    AlterTransitions {
        dialog: String,
        states: Vec<String>,
        transitions: Vec<i32>,
        trigger: Option<Trigger>,
        actions: Option<Vec<EngineCall>>,
        reply: Option<Text>,
    },
    AddStateTrigger {
        dialog: String,
        states: Vec<String>,
        trigger: Trigger,
        unless: Option<String>,
    },
    AddTransitionTrigger {
        dialog: String,
        states: Vec<String>,
        transitions: Option<Vec<i32>>,
        trigger: Trigger,
        unless: Option<String>,
    },
    AddTransitionActions {
        dialog: String,
        states: Vec<String>,
        transitions: Vec<i32>,
        actions: Vec<EngineCall>,
        unless: Option<String>,
    },
    ReplaceTransitionText {
        dialog: String,
        states: Vec<String>,
        transitions: Vec<i32>,
        field: ScriptField,
        search: String,
        replacement: String,
        unless: Option<String>,
    },
    ReplaceScriptText {
        dialogs: Vec<String>,
        field: ScriptField,
        search: String,
        replacement: String,
        unless: Option<String>,
    },
    SetWeight {
        dialog: String,
        state: String,
        weight: i32,
    },
    ReplaceText {
        dialog: String,
        state: String,
        text: Text,
    },
    ReplaceStateTrigger {
        dialog: String,
        states: Vec<String>,
        trigger: Trigger,
        unless: Option<String>,
    },
    ReplaceStates {
        dialog: String,
        states: Vec<(StateNumber, State)>,
    },
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ScriptField {
    Trigger,
    Action,
}
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct DialogProgram {
    pub edits: Vec<Edit>,
}
