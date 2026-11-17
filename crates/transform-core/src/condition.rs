use crate::Value;
use crate::eval::{EvalResult, Evaluator, Site, call_expression, intrinsic, unwrap};
use oxc_ast::ast::{Expression, LogicalOperator, UnaryOperator};
use oxc_span::GetSpan;

#[derive(Debug, Clone)]
pub(crate) struct Atom {
    pub name: String,
    pub args: Vec<Value>,
    pub negated: bool,
    pub site: Option<Site>,
}
#[derive(Debug, Clone)]
pub(crate) enum Condition {
    Constant(bool),
    Atom(Atom),
    And(Vec<Condition>),
    Or(Vec<Condition>),
}
#[derive(Debug, Clone)]
pub(crate) enum ClauseError {
    Distribution(String),
    Argument { message: String, site: Option<Site> },
    False,
}

impl Condition {
    pub fn all(items: Vec<Self>) -> Self {
        Self::group(items, true)
    }
    pub fn any(items: Vec<Self>) -> Self {
        Self::group(items, false)
    }
    fn group(items: Vec<Self>, and: bool) -> Self {
        let mut kept = Vec::new();
        for item in items {
            match item {
                Self::Constant(value) => {
                    if value != and {
                        return Self::Constant(value);
                    }
                }
                Self::And(items) if and => kept.extend(items),
                Self::Or(items) if !and => kept.extend(items),
                other @ (Self::Atom(_) | Self::And(_) | Self::Or(_)) => kept.push(other),
            }
        }
        if kept.is_empty() {
            Self::Constant(and)
        } else if kept.len() == 1 {
            kept.remove(0)
        } else if and {
            Self::And(kept)
        } else {
            Self::Or(kept)
        }
    }
    pub fn negate(self) -> Self {
        match self {
            Self::Constant(value) => Self::Constant(!value),
            Self::Atom(mut atom) => {
                atom.negated = !atom.negated;
                Self::Atom(atom)
            }
            Self::And(items) => Self::any(items.into_iter().map(Self::negate).collect()),
            Self::Or(items) => Self::all(items.into_iter().map(Self::negate).collect()),
        }
    }
    pub fn clauses(&self) -> Result<Vec<Vec<Atom>>, ClauseError> {
        match self {
            Self::Constant(true) => Ok(Vec::new()),
            Self::Constant(false) => Err(ClauseError::False),
            Self::Atom(atom) => {
                atom_key(atom)?;
                Ok(vec![vec![atom.clone()]])
            }
            Self::And(items) => {
                let mut clauses = Vec::new();
                for item in items {
                    clauses.extend(item.clauses()?);
                }
                Ok(clauses)
            }
            Self::Or(items) => {
                let terms = items.iter().map(Self::clauses).collect::<Result<Vec<_>, _>>()?;
                if terms.iter().any(Vec::is_empty) {
                    return Ok(Vec::new());
                }
                let mut size = 1;
                for term in &terms {
                    size *= term.len();
                    if size > 128 {
                        return Err(ClauseError::Distribution(format!(
                            "the condition distributes into {size}+ trigger groups (limit: 128); simplify it"
                        )));
                    }
                }
                let mut clauses = vec![Vec::new()];
                for term in terms {
                    let mut next = Vec::new();
                    for partial in clauses {
                        for clause in &term {
                            let mut combined = partial.clone();
                            let mut seen = combined.iter().map(atom_key).collect::<Result<Vec<_>, _>>()?;
                            for atom in clause {
                                let key = atom_key(atom)?;
                                if !seen.contains(&key) {
                                    seen.push(key);
                                    combined.push(atom.clone());
                                }
                            }
                            next.push(combined);
                        }
                    }
                    clauses = next;
                }
                Ok(clauses)
            }
        }
    }
}

fn atom_key(atom: &Atom) -> Result<String, ClauseError> {
    Ok(format!(
        "{}{}({})",
        if atom.negated { "!" } else { "" },
        atom.name,
        atom.args
            .iter()
            .map(|v| v.argument(", "))
            .collect::<Result<Vec<_>, _>>()
            .map_err(|message| ClauseError::Argument {
                message,
                site: atom.site
            })?
            .join(",")
    ))
}

impl<'a> Evaluator<'a> {
    pub fn condition(&mut self, expression: &'a Expression<'a>, scope: usize) -> EvalResult<Condition> {
        self.enter(self.site(scope, expression.span()))?;
        let result = self.condition_inner(expression, scope);
        self.leave();
        result
    }
    fn condition_inner(&mut self, expression: &'a Expression<'a>, scope: usize) -> EvalResult<Condition> {
        let node = unwrap(expression);
        let at = self.site(scope, node.span());
        if let Expression::UnaryExpression(unary) = node
            && unary.operator == UnaryOperator::LogicalNot
        {
            return Ok(self.condition(&unary.argument, scope)?.negate());
        }
        if let Expression::LogicalExpression(logical) = node
            && matches!(logical.operator, LogicalOperator::And | LogicalOperator::Or)
        {
            // Flat authored chains do not add helper recursion. Preserve their operand order.
            let mut pending = vec![&logical.right, &logical.left];
            let mut items = Vec::new();
            while let Some(expression) = pending.pop() {
                self.tick(self.site(scope, expression.span()))?;
                if let Expression::LogicalExpression(next) = unwrap(expression)
                    && next.operator == logical.operator
                {
                    pending.push(&next.right);
                    pending.push(&next.left);
                } else {
                    items.push(self.condition(expression, scope)?);
                }
            }
            return Ok(if logical.operator == LogicalOperator::And {
                Condition::all(items)
            } else {
                Condition::any(items)
            });
        }
        if let Some(call) = call_expression(node)
            && let Expression::Identifier(id) = &call.callee
        {
            let name = id.name.as_str();
            if name == "OR" {
                let Some(first) = call.arguments.first() else {
                    return Err(self.error(at, "OR() needs a count and the conditions it groups"));
                };
                let first_expression = first.as_expression().ok_or_else(|| {
                    self.error(
                        self.site(scope, first.span()),
                        "SpreadElement has no compile-time value",
                    )
                })?;
                let value = self.eval(first_expression, scope)?;
                let count = self.integer(&value, self.site(scope, first.span()))?;
                let rest = call.arguments.len() - 1;
                if usize::try_from(count).ok() != Some(rest) {
                    return Err(self.error(
                        at,
                        format!(
                            "OR({count}, ...) groups {rest} condition{}",
                            if rest == 1 { "" } else { "s" }
                        ),
                    ));
                }
                let mut items = Vec::new();
                for argument in call.arguments.iter().skip(1) {
                    let expression = argument.as_expression().ok_or_else(|| {
                        self.error(
                            self.site(scope, argument.span()),
                            "SpreadElement has no compile-time value",
                        )
                    })?;
                    items.push(self.condition(expression, scope)?);
                }
                return Ok(Condition::any(items));
            }
            if !intrinsic(name) {
                self.charge(name.len() as u64, at)?;
                if let Some(canonical) = self.external_name(scope, name)
                    && !intrinsic(&canonical)
                {
                    self.charge(canonical.len() as u64, at)?;
                    return Ok(Condition::Atom(Atom {
                        name: canonical,
                        args: self.arguments(call, scope)?,
                        negated: false,
                        site: Some(at),
                    }));
                }
                match self.lookup(scope, name, self.site(scope, id.span))? {
                    Some(value @ Value::Function { .. }) => {
                        let (result, body) = self.value_body(&value, call, scope)?;
                        return self.condition(result, body);
                    }
                    None => {
                        return Ok(Condition::Atom(Atom {
                            name: name.into(),
                            negated: false,
                            args: self.arguments(call, scope)?,
                            site: Some(at),
                        }));
                    }
                    _ => {}
                }
            }
        }
        if let Some(call) = call_expression(node)
            && let Some(bound) = self.namespace_helper(call, scope)?
        {
            let (result, body) = self.value_body(&bound, call, scope)?;
            return self.condition(result, body);
        }
        let value = self.eval(node, scope)?;
        if let Value::Bool { value } = value {
            Ok(Condition::Constant(value))
        } else {
            Err(self.error(
                at,
                format!(
                    "a condition is an engine trigger call or a compile-time boolean, not {}",
                    value.describe()
                ),
            ))
        }
    }
}
