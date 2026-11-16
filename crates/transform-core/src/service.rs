use crate::{Diagnostic, ImportRequest, ParsedModule, PrepareResult, Request, Snapshot, SourceSpan, parse};
use std::collections::{BTreeMap, BTreeSet, VecDeque};

/// Bounded parser cache. Content participates in cache equality even when the host reuses a revision.
#[derive(Debug, Default)]
pub struct Service {
    cache: VecDeque<CacheEntry>,
}
#[derive(Debug)]
struct CacheEntry {
    source: Snapshot,
    parsed: Result<ParsedModule, Vec<Diagnostic>>,
}
impl Service {
    pub fn prepare(&mut self, request: Request) -> PrepareResult {
        let mut sources = BTreeMap::new();
        for source in &request.modules {
            if source.id == request.entry.id {
                continue;
            }
            if let Some(previous) = sources.insert(source.id.as_str(), source)
                && previous != source
            {
                return PrepareResult::Refused {
                    diagnostics: vec![diagnostic(
                        source,
                        "duplicate-snapshot",
                        "Module identity has conflicting snapshots",
                        SourceSpan::at(&source.text, 0, 0),
                    )],
                };
            }
        }
        sources.insert(&request.entry.id, &request.entry);
        let mut queue = VecDeque::from([request.entry.id.as_str()]);
        let mut visited = BTreeSet::new();
        let mut pending = Vec::new();
        let mut pending_keys = BTreeSet::new();
        let mut modules = Vec::new();
        let mut diagnostics = Vec::new();
        while let Some(id) = queue.pop_front() {
            if !visited.insert(id) {
                continue;
            }
            if visited.len() > 1024 {
                diagnostics.push(diagnostic(
                    &request.entry,
                    "module-limit",
                    "Module graph exceeds 1024 modules",
                    SourceSpan::at(&request.entry.text, 0, 0),
                ));
                break;
            }
            let Some(source) = sources.get(id) else {
                continue;
            };
            let parsed = if let Some(cached) = self.cache.iter().find(|cached| &cached.source == *source) {
                cached.parsed.clone()
            } else {
                let result = parse(source);
                if self.cache.len() == 128 {
                    self.cache.pop_front();
                }
                self.cache.push_back(CacheEntry {
                    source: (*source).clone(),
                    parsed: result.clone(),
                });
                result
            };
            let module = match parsed {
                Ok(module) => module,
                Err(errors) => {
                    diagnostics.extend(errors);
                    continue;
                }
            };
            // Declaration modules supply external symbols, not executable dependency edges.
            if !module.declarations {
                for import in &module.imports {
                    let resolutions: Vec<_> = request
                        .resolutions
                        .iter()
                        .filter(|edge| edge.importer == id && edge.specifier == import.specifier)
                        .collect();
                    if resolutions.len() > 1 {
                        diagnostics.push(diagnostic(
                            source,
                            "duplicate-resolution",
                            "Import has multiple host resolutions",
                            import.span,
                        ));
                        continue;
                    }
                    match resolutions.first() {
                        Some(edge) => match &edge.target {
                            Some(target) if sources.contains_key(target.as_str()) => queue.push_back(target),
                            Some(_) => {
                                if pending_keys.insert((id.to_owned(), import.specifier.clone())) {
                                    pending.push(ImportRequest {
                                        importer: id.into(),
                                        specifier: import.specifier.clone(),
                                        span: import.span,
                                    });
                                }
                            }
                            None => diagnostics.push(diagnostic(
                                source,
                                "missing-module",
                                &format!("Cannot resolve import '{}'", import.specifier),
                                import.span,
                            )),
                        },
                        None => {
                            if pending_keys.insert((id.to_owned(), import.specifier.clone())) {
                                pending.push(ImportRequest {
                                    importer: id.into(),
                                    specifier: import.specifier.clone(),
                                    span: import.span,
                                });
                            }
                        }
                    }
                }
            }
            modules.push(module);
        }
        if !diagnostics.is_empty() {
            PrepareResult::Refused { diagnostics }
        } else if !pending.is_empty() {
            PrepareResult::Pending {
                imports: pending,
                modules,
            }
        } else {
            PrepareResult::Ready {
                modules,
                translation: request.translation,
            }
        }
    }
}
fn diagnostic(source: &Snapshot, code: &str, message: &str, span: SourceSpan) -> Diagnostic {
    Diagnostic {
        unmapped: false,
        code: code.into(),
        message: message.into(),
        file: source.id.clone(),
        span,
    }
}
