//! WeiDU D writer over evaluated dialog edits.
use crate::dialog::*;
use crate::{Artifact, Diagnostic, DiagnosticLocation, LineOrigin, Request, TransformResult, TranslationPolicy};

#[derive(Debug)]
struct Failure {
    message: String,
    origin: Option<DiagnosticLocation>,
}
type Result<T> = std::result::Result<T, Failure>;
fn quoted(value: &str, what: &str, origin: Option<&DiagnosticLocation>) -> Result<String> {
    if value.contains('~') {
        return Err(Failure {
            message: format!("{what} contains a tilde, which ends a WeiDU ~...~ string: {value}"),
            origin: origin.cloned(),
        });
    }
    Ok(format!("~{value}~"))
}
fn call(call: &EngineCall) -> Result<String> {
    let arguments = call
        .arguments
        .iter()
        .map(|value| value.argument(","))
        .collect::<std::result::Result<Vec<_>, _>>()
        .map_err(|message| Failure { message, origin: None })?;
    Ok(format!("{}({})", call.name, arguments.join(",")))
}
fn actions(items: &[EngineCall]) -> Result<String> {
    Ok(items.iter().map(call).collect::<Result<Vec<_>>>()?.join(" "))
}
fn trigger(value: &Trigger) -> Result<String> {
    let mut groups = Vec::new();
    for group in &value.0 {
        let items = group
            .iter()
            .map(|item| Ok(format!("{}{}", if item.negated { "!" } else { "" }, call(&item.call)?)))
            .collect::<Result<Vec<_>>>()?;
        groups.push(if items.len() == 1 {
            items.join("")
        } else {
            format!("OR({}) {}", items.len(), items.join(" "))
        });
    }
    Ok(groups.join(" "))
}
fn text(value: &Text) -> Result<String> {
    let (mut result, sound) = match value {
        Text::Translation { id, sound } => (format!("@{id}"), sound),
        Text::StringTable { id, sound } => (format!("#{id}"), sound),
        Text::Literal { text, sound } => (quoted(text, "literal text", None)?, sound),
        Text::Assigned { id, text, sound } => (format!("!{id} {}", quoted(text, "forced text", None)?), sound),
        Text::Gendered { male, female } => return Ok(format!("{} {}", text(male)?, text(female)?)),
    };
    if let Some(sound) = sound.as_ref().filter(|s| !s.is_empty()) {
        result.push_str(&format!(" [{sound}]"));
    }
    Ok(result)
}
fn destination(value: &Destination, short: bool) -> String {
    match value {
        Destination::Local(state) => format!("{} {state}", if short { "+" } else { "GOTO" }),
        Destination::Exit => "EXIT".into(),
        Destination::External {
            dialog,
            state,
            if_exists,
        } => format!(
            "EXTERN {}{dialog} {state}",
            if *if_exists { "IF_FILE_EXISTS " } else { "" }
        ),
        Destination::Copy {
            dialog,
            state,
            safe,
            late,
        } => format!(
            "{} {}{dialog} {state}",
            if *late { "COPY_TRANS_LATE" } else { "COPY_TRANS" },
            if *safe { "SAFE " } else { "" }
        ),
    }
}
fn transition(value: &Transition, origin: Option<&DiagnosticLocation>) -> Result<String> {
    if value.reply.is_none() && matches!(value.destination, Destination::Copy { .. }) {
        return Ok(format!("    {}", destination(&value.destination, false)));
    }
    let own = trigger(&value.trigger)?;
    let mut result = if let Some(reply) = &value.reply {
        format!(
            "    {} {}",
            if own.is_empty() {
                "++".into()
            } else {
                format!("+{}+", quoted(&own, "transition trigger", origin)?)
            },
            text(reply)?
        )
    } else {
        format!("    IF {}", quoted(&own, "transition trigger", origin)?)
    };
    if !value.actions.is_empty() {
        result.push_str(&format!(
            " DO {}",
            quoted(&actions(&value.actions)?, "transition action", origin)?
        ));
    }
    if value.reply.is_some() {
        for (keyword, item) in [
            ("JOURNAL", &value.journal),
            ("SOLVED_JOURNAL", &value.solved_journal),
            ("UNSOLVED_JOURNAL", &value.unsolved_journal),
        ] {
            if let Some(item) = item {
                result.push_str(&format!(" {keyword} {}", text(item)?));
            }
        }
        if let Some(flags) = value.flags {
            result.push_str(&format!(" FLAGS {flags}"));
        }
    }
    result.push(' ');
    result.push_str(&destination(&value.destination, value.reply.is_some()));
    Ok(result)
}
fn state(value: &State) -> Result<String> {
    let weight = value.weight.map_or_else(String::new, |w| format!("WEIGHT #{w} "));
    let mut lines = vec![format!(
        "IF {weight}{} {}",
        quoted(&trigger(&value.trigger)?, "state trigger", value.origin.as_ref())?,
        value.label
    )];
    if !value.texts.is_empty() {
        lines.push(format!(
            "    SAY {}",
            value.texts.iter().map(text).collect::<Result<Vec<_>>>()?.join(" = ")
        ));
    } else if !value.transitions.is_empty() {
        lines.push("    SAY ~~".into());
    }
    for item in &value.transitions {
        lines.push(transition(item, value.origin.as_ref())?);
    }
    lines.push("END".into());
    Ok(lines.join("\n"))
}
fn indent(text: &str) -> String {
    text.split('\n')
        .map(|s| format!("    {s}"))
        .collect::<Vec<_>>()
        .join("\n")
}
fn continuation(value: &Continuation) -> Result<String> {
    Ok(match value {
        Continuation::Exit => "EXIT".into(),
        Continuation::State { dialog, state } => format!("END {dialog} {state}"),
        Continuation::Copy {
            dialog,
            state,
            safe,
            late,
        } => destination(
            &Destination::Copy {
                dialog: dialog.clone(),
                state: state.clone(),
                safe: *safe,
                late: *late,
            },
            false,
        ),
        Continuation::Choices(items) => format!(
            "END\n{}",
            items
                .iter()
                .map(|t| transition(t, None))
                .collect::<Result<Vec<_>>>()?
                .join("\n")
        ),
    })
}
fn unless(value: &Option<String>) -> Result<String> {
    value.as_ref().filter(|s| !s.is_empty()).map_or_else(
        || Ok(String::new()),
        |s| Ok(format!(" UNLESS {}", quoted(s, "UNLESS condition", None)?)),
    )
}
fn numbers(values: &[i32]) -> String {
    values.iter().map(ToString::to_string).collect::<Vec<_>>().join(" ")
}
fn patch(value: &Patch) -> Result<String> {
    Ok(match value {
        Patch::AlterTransitions {
            dialog,
            states,
            transitions,
            trigger: own,
            actions: act,
            reply,
        } => {
            let mut lines = vec![
                format!("ALTER_TRANS {dialog}"),
                format!("BEGIN {} END", states.join(" ")),
                format!("BEGIN {} END", numbers(transitions)),
                "BEGIN".into(),
            ];
            if let Some(own) = own {
                lines.push(format!(
                    "  \"TRIGGER\" {}",
                    quoted(&trigger(own)?, "ALTER_TRANS trigger", None)?
                ));
            }
            if let Some(act) = act {
                lines.push(format!(
                    "  \"ACTION\" {}",
                    quoted(&actions(act)?, "ALTER_TRANS action", None)?
                ));
            }
            if let Some(reply) = reply {
                lines.push(format!("  \"REPLY\" {}", text(reply)?));
            }
            lines.push("END".into());
            lines.join("\n")
        }
        Patch::AddStateTrigger {
            dialog,
            states,
            trigger: own,
            unless: u,
        } => format!(
            "ADD_STATE_TRIGGER {dialog} {} {}{}",
            states.join(" "),
            quoted(&trigger(own)?, "ADD_STATE_TRIGGER trigger", None)?,
            unless(u)?
        ),
        Patch::AddTransitionTrigger {
            dialog,
            states,
            transitions,
            trigger: own,
            unless: u,
        } => format!(
            "ADD_TRANS_TRIGGER {dialog} {} {}{}{}",
            states.join(" "),
            quoted(&trigger(own)?, "ADD_TRANS_TRIGGER trigger", None)?,
            transitions
                .as_ref()
                .map_or_else(String::new, |v| format!(" DO {}", numbers(v))),
            unless(u)?
        ),
        Patch::AddTransitionActions {
            dialog,
            states,
            transitions,
            actions: act,
            unless: u,
        } => format!(
            "ADD_TRANS_ACTION {dialog} BEGIN {} END BEGIN {} END {}{}",
            states.join(" "),
            numbers(transitions),
            quoted(&actions(act)?, "ADD_TRANS_ACTION action", None)?,
            unless(u)?
        ),
        Patch::ReplaceTransitionText {
            dialog,
            states,
            transitions,
            field,
            search,
            replacement,
            unless: u,
        } => {
            let keyword = if *field == ScriptField::Trigger {
                "REPLACE_TRANS_TRIGGER"
            } else {
                "REPLACE_TRANS_ACTION"
            };
            format!(
                "{keyword} {dialog} BEGIN {} END BEGIN {} END {} {}{}",
                states.join(" "),
                numbers(transitions),
                quoted(search, &format!("{keyword} search text"), None)?,
                quoted(replacement, &format!("{keyword} replacement text"), None)?,
                unless(u)?
            )
        }
        Patch::ReplaceScriptText {
            dialogs,
            field,
            search,
            replacement,
            unless: u,
        } => {
            let keyword = if *field == ScriptField::Trigger {
                "REPLACE_TRIGGER_TEXT"
            } else {
                "REPLACE_ACTION_TEXT"
            };
            format!(
                "{keyword} {} {} {}{}",
                dialogs.join(" "),
                quoted(search, &format!("{keyword} search text"), None)?,
                quoted(replacement, &format!("{keyword} replacement text"), None)?,
                unless(u)?
            )
        }
        Patch::SetWeight { dialog, state, weight } => format!("SET_WEIGHT {dialog} {state} #{weight}"),
        Patch::ReplaceText { dialog, state, text: t } => format!("REPLACE_SAY {dialog} {state} {}", text(t)?),
        Patch::ReplaceStateTrigger {
            dialog,
            states,
            trigger: own,
            unless: u,
        } => {
            let rest = if states.len() > 1 {
                format!(" {}", states[1..].join(" "))
            } else {
                String::new()
            };
            format!(
                "REPLACE_STATE_TRIGGER {dialog} {} {}{rest}{}",
                states.first().map_or("undefined", String::as_str),
                quoted(&trigger(own)?, "REPLACE_STATE_TRIGGER trigger", None)?,
                unless(u)?
            )
        }
        Patch::ReplaceStates { dialog, states } => {
            let mut sorted: Vec<_> = states.iter().collect();
            sorted.sort_by_key(|(n, _)| *n);
            let mut lines = vec![
                format!("// REPLACE states in {dialog} - manually verify WeiDU syntax"),
                format!("APPEND {dialog}"),
            ];
            for (_, s) in sorted {
                lines.push(indent(&state(s)?));
            }
            lines.push("END".into());
            lines.join("\n")
        }
    })
}
#[derive(Debug, Default)]
struct Writer {
    text: String,
    origins: Vec<Option<DiagnosticLocation>>,
}
impl Writer {
    fn add(&mut self, text: &str, origin: Option<&DiagnosticLocation>) {
        for part in text.split_inclusive('\n') {
            let starts = self.text.is_empty() || self.text.ends_with('\n');
            if starts {
                self.origins.push(origin.cloned());
            }
            self.text.push_str(part);
        }
    }
    fn edit(&mut self, edit: &Edit) -> Result<()> {
        match edit {
            Edit::Create {
                dialog,
                non_pausing,
                states,
            } => {
                self.add(
                    &format!("BEGIN {dialog}{}\n\n", if *non_pausing { " 1" } else { "" }),
                    None,
                );
                for (i, s) in states.iter().enumerate() {
                    if i > 0 {
                        self.add("\n\n", s.origin.as_ref());
                    }
                    self.add(&state(s)?, s.origin.as_ref());
                }
            }
            Edit::Append {
                dialog,
                timing,
                if_exists,
                states,
            } => {
                self.add(
                    &format!(
                        "{} {}{dialog}\n",
                        if *timing == AppendTiming::Early {
                            "APPEND_EARLY"
                        } else {
                            "APPEND"
                        },
                        if *if_exists { "IF_FILE_EXISTS " } else { "" }
                    ),
                    None,
                );
                for (i, s) in states.iter().enumerate() {
                    if i > 0 {
                        self.add("\n\n", s.origin.as_ref());
                    }
                    self.add(&indent(&state(s)?), s.origin.as_ref());
                }
                self.add("\nEND", None);
            }
            Edit::Extend {
                dialog,
                state,
                placement,
                position,
                transitions,
            } => {
                let mut lines = vec![format!(
                    "{} {dialog} {state}{}",
                    if *placement == Placement::First {
                        "EXTEND_TOP"
                    } else {
                        "EXTEND_BOTTOM"
                    },
                    position.map_or_else(String::new, |p| format!(" #{p}"))
                )];
                for t in transitions {
                    lines.push(transition(t, None)?);
                }
                lines.push("END".into());
                self.add(&lines.join("\n"), None);
            }
            Edit::Conversation {
                dialog,
                label,
                trigger: own,
                weight,
                speeches,
                continuation: next,
            } => {
                let mut lines = vec!["CHAIN".into()];
                if own.0.is_empty() {
                    lines.push(format!("{dialog} {label}"));
                } else {
                    lines.push(format!(
                        "IF {}{} THEN {dialog} {label}",
                        weight.map_or_else(String::new, |w| format!("WEIGHT #{w} ")),
                        quoted(&trigger(own)?, "chain trigger", None)?
                    ));
                }
                let mut speaker = dialog.as_str();
                for (i, s) in speeches.iter().enumerate() {
                    let switched = s.speaker.as_ref().is_some_and(|name| name != speaker);
                    if i > 0 && switched {
                        lines.push(format!(
                            "== {}{}{}",
                            if s.if_exists { "IF_FILE_EXISTS " } else { "" },
                            s.speaker.as_deref().unwrap_or(""),
                            if s.trigger.0.is_empty() {
                                String::new()
                            } else {
                                format!(
                                    " IF {} THEN",
                                    quoted(&trigger(&s.trigger)?, "chain entry trigger", None)?
                                )
                            }
                        ));
                    } else if i > 0 && !s.trigger.0.is_empty() {
                        lines.push(format!(
                            "= IF {} THEN",
                            quoted(&trigger(&s.trigger)?, "chain entry trigger", None)?
                        ));
                    }
                    if let Some(name) = &s.speaker {
                        speaker = name;
                    }
                    for (j, t) in s.texts.iter().enumerate() {
                        lines.push(format!("{}{}", if j > 0 { "= " } else { "" }, text(t)?));
                    }
                    if !s.actions.is_empty() {
                        lines.push(format!(
                            "DO {}",
                            quoted(&actions(&s.actions)?, "chain entry action", None)?
                        ));
                    }
                }
                lines.push(continuation(next)?);
                self.add(&lines.join("\n"), None);
            }
            Edit::Interjection {
                dialog,
                state,
                variable,
                mode,
                safe,
                speeches,
                continuation: next,
            } => {
                let keyword = match mode {
                    InterjectionMode::Return => "INTERJECT",
                    InterjectionMode::Copy => "INTERJECT_COPY_TRANS",
                    InterjectionMode::CopyPreservingSpeakerActions => "INTERJECT_COPY_TRANS2",
                };
                let mut lines = vec![format!(
                    "{keyword} {}{dialog} {state} {variable}",
                    if *safe { "SAFE " } else { "" }
                )];
                for s in speeches {
                    if let Some(speaker) = &s.speaker {
                        lines.push(format!(
                            "  == {}{speaker}{}",
                            if s.if_exists { "IF_FILE_EXISTS " } else { "" },
                            if s.trigger.0.is_empty() {
                                String::new()
                            } else {
                                format!(
                                    " IF {} THEN",
                                    quoted(&trigger(&s.trigger)?, "interject entry trigger", None)?
                                )
                            }
                        ));
                    }
                    for (i, t) in s.texts.iter().enumerate() {
                        lines.push(format!("{}{}", if i == 0 { "    " } else { "  = " }, text(t)?));
                    }
                    if !s.actions.is_empty() {
                        lines.push(format!(
                            "  DO {}",
                            quoted(&actions(&s.actions)?, "interject entry action", None)?
                        ));
                    }
                }
                lines.push(next.as_ref().map_or_else(|| Ok("END".into()), continuation)?);
                self.add(&lines.join("\n"), None);
            }
            Edit::Patch(p) => self.add(&patch(p)?, None),
        }
        Ok(())
    }
}
/// Writes D without changing the evaluated dialog model.
///
/// # Errors
/// Refuses strings containing a tilde or values that cannot appear in engine calls.
pub fn write_d(
    request: &Request,
    program: &DialogProgram,
    warnings: Vec<Diagnostic>,
) -> std::result::Result<TransformResult, Diagnostic> {
    let mut writer = Writer::default();
    let name = request.entry.id.rsplit('/').next().unwrap_or(&request.entry.id);
    let tag = match &request.translation {
        TranslationPolicy::Override { tag } => tag.clone(),
        TranslationPolicy::Source => crate::tbaf::translation_tag(&request.entry.text),
    };
    if let Some(tag) = tag.filter(|t| !t.is_empty()) {
        writer.add(&format!("/** @tra {tag} */\n"), None);
    }
    writer.add(&format!("/* Generated from {name} - do not edit */\n\n"), None);
    for (i, edit) in program.edits.iter().enumerate() {
        if i > 0 {
            writer.add("\n\n", None);
        }
        writer.edit(edit).map_err(|failure| {
            let unmapped = failure.origin.is_none();
            let origin = failure.origin.unwrap_or_else(|| DiagnosticLocation {
                file: request.entry.id.clone(),
                span: crate::SourceSpan::at(&request.entry.text, 0, 0),
            });
            Diagnostic {
                code: "compile-time".into(),
                message: failure.message,
                file: origin.file,
                span: origin.span,
                unmapped,
            }
        })?;
    }
    writer.add("\n", None);
    let identity = request
        .entry
        .id
        .strip_suffix(".td")
        .map_or_else(|| format!("{}.d", request.entry.id), |s| format!("{s}.d"));
    let provenance = writer
        .origins
        .into_iter()
        .enumerate()
        .map(|(line, source)| LineOrigin {
            artifact: identity.clone(),
            line: line as u32,
            source,
        })
        .collect();
    Ok(TransformResult::Success {
        artifacts: vec![Artifact {
            identity,
            format: "d".into(),
            bytes: writer.text.into_bytes(),
        }],
        warnings,
        provenance,
    })
}
