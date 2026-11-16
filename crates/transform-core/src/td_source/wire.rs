//! Dialog editor transport. All offsets are absolute UTF-16 code units.
use super::{BlockKind, SourceDialog, StateReference};
use crate::{LineIndex, SourceSpan, dialog::Destination};
use serde::Serialize;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub struct Range {
    pub start: u32,
    pub end: u32,
}
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Block {
    pub kind: BlockKind,
    pub file: String,
    pub line: u32,
}
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(tag = "kind", rename_all = "lowercase")]
pub enum Target {
    Goto {
        label: String,
    },
    Exit,
    Extern {
        file: String,
        label: String,
    },
    #[serde(rename = "copy_trans")]
    CopyTrans {
        file: String,
        label: String,
    },
}
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Transition {
    pub line: u32,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub reply_text: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub action: Option<String>,
    pub target: Target,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub target_range: Option<Range>,
    pub range: Range,
    pub target_call_range: Range,
}
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Say {
    pub text: String,
    pub range: Range,
}
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct State {
    pub label: String,
    pub line: u32,
    pub say_text: String,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub say_texts: Vec<Say>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub trigger: Option<String>,
    pub transitions: Vec<Transition>,
    pub range: Range,
    pub name_range: Range,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub enclosing_if_range: Option<Range>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub forward_decl_stmt_range: Option<Range>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub faithful: Option<bool>,
}
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(tag = "kind", rename_all = "lowercase")]
pub enum Reference {
    List {
        name: String,
        range: Range,
    },
    Entry {
        name: String,
        range: Range,
        #[serde(rename = "callRange")]
        call_range: Range,
    },
}
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ListInsert {
    pub offset: u32,
    pub separator: String,
}
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Wiring {
    pub refs: Vec<Reference>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub list_insert: Option<ListInsert>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub new_fn_anchor: Option<u32>,
}
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DialogData {
    pub blocks: Vec<Block>,
    pub states: Vec<State>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub td_wiring: Option<Wiring>,
}

impl SourceDialog {
    pub fn dialog_data(&self) -> DialogData {
        let index = LineIndex::new(&self.text);
        let range = |span: SourceSpan| Range {
            start: index.utf16_offset(span.start.byte),
            end: index.utf16_offset(span.end.byte),
        };
        DialogData {
            blocks: self
                .blocks
                .iter()
                .map(|b| Block {
                    kind: b.kind,
                    file: b.file.clone(),
                    line: b.line,
                })
                .collect(),
            states: self
                .states
                .iter()
                .map(|s| State {
                    label: s.content.label.clone(),
                    line: s.line,
                    say_text: s.content.texts.first().map_or_else(String::new, |t| t.text.clone()),
                    say_texts: s
                        .content
                        .texts
                        .iter()
                        .map(|t| Say {
                            text: t.text.clone(),
                            range: range(t.range),
                        })
                        .collect(),
                    trigger: (!s.content.trigger.0.is_empty()).then(|| {
                        s.content
                            .trigger
                            .0
                            .iter()
                            .flatten()
                            .map(|p| format!("{}{}", if p.negated { "not " } else { "" }, p.call.text))
                            .collect::<Vec<_>>()
                            .join(" and ")
                    }),
                    transitions: s
                        .content
                        .transitions
                        .iter()
                        .map(|t| Transition {
                            line: t.line,
                            reply_text: t.content.reply.clone(),
                            action: t.content.actions.first().cloned(),
                            target: match &t.content.destination {
                                Destination::Local(label) => Target::Goto { label: label.clone() },
                                Destination::External { dialog, state, .. } => Target::Extern {
                                    file: dialog.clone(),
                                    label: state.clone(),
                                },
                                Destination::Exit => Target::Exit,
                                Destination::Copy { dialog, state, .. } => Target::CopyTrans {
                                    file: dialog.clone(),
                                    label: state.clone(),
                                },
                            },
                            target_range: t.target_range.map(range),
                            range: range(t.range),
                            target_call_range: range(t.target_call_range),
                        })
                        .collect(),
                    range: range(s.range),
                    name_range: range(s.name_range),
                    enclosing_if_range: s.enclosing_if_range.map(range),
                    forward_decl_stmt_range: s.forward_decl_range.map(range),
                    faithful: (!s.faithful).then_some(false),
                })
                .collect(),
            td_wiring: (!self.wiring.refs.is_empty() || self.wiring.list_insert.is_some()).then(|| Wiring {
                refs: self
                    .wiring
                    .refs
                    .iter()
                    .map(|r| match r {
                        StateReference::List { name, range: span } => Reference::List {
                            name: name.clone(),
                            range: range(*span),
                        },
                        StateReference::Entry {
                            name,
                            range: span,
                            call_range,
                        } => Reference::Entry {
                            name: name.clone(),
                            range: range(*span),
                            call_range: range(*call_range),
                        },
                    })
                    .collect(),
                list_insert: self.wiring.list_insert.as_ref().map(|(offset, separator)| ListInsert {
                    offset: index.utf16_offset(*offset),
                    separator: separator.clone(),
                }),
                new_fn_anchor: self.wiring.new_function_anchor.map(|offset| index.utf16_offset(offset)),
            }),
        }
    }
}
