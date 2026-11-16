#![expect(
    clippy::wildcard_enum_match_arm,
    reason = "loop syntax outside the compile-time subset is refused"
)]

use crate::Value;
use crate::eval::{EvalResult, Evaluator, unwrap};
use oxc_ast::ast::{
    AssignmentOperator, BindingPattern, Expression, ForOfStatement, ForStatement, ForStatementInit, ForStatementLeft,
    UpdateOperator,
};
use oxc_span::GetSpan;

impl<'a> Evaluator<'a> {
    pub fn unroll_for(
        &mut self,
        node: &'a ForStatement<'a>,
        scope: usize,
        mut iteration: impl FnMut(&mut Self, usize) -> EvalResult<()>,
    ) -> EvalResult<()> {
        let at = self.site(scope, node.span);
        let declaration = match &node.init {
            Some(ForStatementInit::VariableDeclaration(d)) if d.declarations.len() == 1 => d.declarations.first(),
            _ => None,
        };
        let Some(declaration) = declaration else {
            return Err(self.error(
                at,
                "a compile-time for loop declares one counter: for (let i = ...; ...; ...)",
            ));
        };
        let BindingPattern::BindingIdentifier(id) = &declaration.id else {
            return Err(self.error(
                at,
                "a compile-time for loop declares one counter: for (let i = ...; ...; ...)",
            ));
        };
        let counter = id.name.as_str();
        let Some(start) = &declaration.init else {
            return Err(self.error(
                self.site(scope, declaration.span),
                format!("the counter '{counter}' needs a starting value"),
            ));
        };
        let Some(condition) = &node.test else {
            return Err(self.error(at, "a compile-time for loop needs a condition"));
        };
        let Some(update) = &node.update else {
            return Err(self.error(at, "a compile-time for loop needs an incrementor"));
        };
        let mut current = self.eval(start, scope)?;
        for pass in 0..=1000 {
            self.tick(at)?;
            let inner = self.child(scope);
            self.bind(inner, counter, current);
            let proceed = self.eval(condition, inner)?;
            let Value::Bool { value } = proceed else {
                return Err(self.error(
                    self.site(scope, condition.span()),
                    format!("a loop condition is a compile-time boolean, not {}", proceed.describe()),
                ));
            };
            if !value {
                return Ok(());
            }
            if pass == 1000 {
                return Err(self.error(at, "the loop runs past 1000 passes, the most a compile-time loop may"));
            }
            iteration(self, inner)?;
            current = self.step(update, counter, inner)?;
        }
        unreachable!("the 1001st executing pass is refused")
    }
    fn step(&mut self, expression: &'a Expression<'a>, counter: &str, scope: usize) -> EvalResult<Value> {
        let node = unwrap(expression);
        let at = self.site(scope, node.span());
        let (target, unary) = match node {
            Expression::UpdateExpression(update) => (Some(update.argument.span()), Some(update.operator)),
            Expression::AssignmentExpression(assign) => (Some(assign.left.span()), None),
            _ => (None, None),
        };
        if target.is_none_or(|span| self.text(self.site(scope, span)) != counter) {
            return Err(self.error(
                at,
                format!("a compile-time for loop's incrementor updates its counter '{counter}'"),
            ));
        }
        let value = self
            .lookup(scope, counter, at)?
            .ok_or_else(|| self.error(at, "loop counter is not bound"))?;
        let current = self.integer(&value, at)?;
        if let Some(operator) = unary {
            return self.checked(
                f64::from(current)
                    + if operator == UpdateOperator::Increment {
                        1.0
                    } else {
                        -1.0
                    },
                at,
            );
        }
        if let Expression::AssignmentExpression(assign) = node {
            if assign.operator == AssignmentOperator::Assign {
                return self.eval(&assign.right, scope);
            }
            let value = self.eval(&assign.right, scope)?;
            let amount = self.integer(&value, self.site(scope, assign.right.span()))?;
            if assign.operator == AssignmentOperator::Addition {
                return self.checked(f64::from(current) + f64::from(amount), at);
            }
            if assign.operator == AssignmentOperator::Subtraction {
                return self.checked(f64::from(current) - f64::from(amount), at);
            }
        }
        Err(self.error(at, "a compile-time for loop steps its counter with ++, --, +=, -= or ="))
    }
    pub fn unroll_for_of(
        &mut self,
        node: &'a ForOfStatement<'a>,
        scope: usize,
        mut iteration: impl FnMut(&mut Self, usize) -> EvalResult<()>,
    ) -> EvalResult<()> {
        let at = self.site(scope, node.span);
        let declaration = match &node.left {
            ForStatementLeft::VariableDeclaration(d) if d.declarations.len() == 1 => d.declarations.first(),
            _ => None,
        };
        let Some(declaration) = declaration else {
            return Err(self.error(
                at,
                "a compile-time for...of loop declares one variable: for (const x of ...)",
            ));
        };
        let iterable = self.eval(&node.right, scope)?;
        let Value::Array { items } = iterable else {
            return Err(self.error(
                self.site(scope, node.right.span()),
                format!("for...of runs over an array, not {}", iterable.describe()),
            ));
        };
        for item in items {
            self.tick(at)?;
            let inner = self.child(scope);
            match &declaration.id {
                BindingPattern::BindingIdentifier(id) => self.bind(inner, id.name.as_str(), item),
                BindingPattern::ArrayPattern(pattern) => {
                    let Value::Array { items } = item else {
                        return Err(self.error(
                            self.site(scope, pattern.span),
                            format!("{} cannot be destructured as an array", item.describe()),
                        ));
                    };
                    for (i, bound) in pattern.elements.iter().enumerate() {
                        let Some(bound) = bound else { continue };
                        let plain = match bound {
                            BindingPattern::AssignmentPattern(default) => &default.left,
                            other => other,
                        };
                        let BindingPattern::BindingIdentifier(id) = plain else {
                            return Err(self.error(
                                self.site(scope, bound.span()),
                                "only plain names destructure in a for...of loop",
                            ));
                        };
                        let value = items.get(i).ok_or_else(|| {
                            self.error(
                                self.site(scope, bound.span()),
                                format!("the element has no item {i} for '{}'", id.name),
                            )
                        })?;
                        self.bind(inner, id.name.as_str(), value.clone());
                    }
                    if let Some(rest) = &pattern.rest {
                        return Err(self.error(
                            self.site(scope, rest.span),
                            "only plain names destructure in a for...of loop",
                        ));
                    }
                }
                _ => {
                    return Err(self.error(
                        self.site(scope, declaration.id.span()),
                        "only an array pattern destructures in a for...of loop",
                    ));
                }
            }
            iteration(self, inner)?;
        }
        Ok(())
    }
}
