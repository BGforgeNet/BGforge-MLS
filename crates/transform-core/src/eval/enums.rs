//! Enum constants fold as TypeScript numbers before an accessed member is checked as an argument.
use super::{Binding, EvalResult, Evaluator, ScopeId, Site, number, unwrap};
use crate::Value;
use oxc_ast::ast::{BinaryOperator, Expression, TSEnumDeclaration, TSEnumMemberName, UnaryOperator};
use oxc_ecmascript::{ToInt32, ToUint32};
use oxc_span::GetSpan;

#[derive(Debug, Clone)]
pub(super) enum EnumScalar {
    Number(f64),
    Text(String),
}
impl EnumScalar {
    pub(super) fn work(&self) -> u64 {
        match self {
            Self::Number(_) => 1,
            Self::Text(text) => 1_u64.saturating_add(text.len() as u64),
        }
    }
}

impl<'a> Evaluator<'a> {
    pub(super) fn declare_enum(&mut self, scope: ScopeId, enumeration: &'a TSEnumDeclaration<'a>) -> EvalResult<()> {
        let member_scope = self.child(scope);
        self.bind(
            scope,
            enumeration.id.name.as_str(),
            Value::Namespace { scope: member_scope },
        );
        let mut previous = Some(EnumScalar::Number(-1.0));
        for member in &enumeration.body.members {
            let name = match &member.id {
                TSEnumMemberName::Identifier(id) => id.name.to_string(),
                TSEnumMemberName::String(s) | TSEnumMemberName::ComputedString(s) => s.value.to_string(),
                TSEnumMemberName::ComputedTemplateString(s) => {
                    s.quasis.first().map_or("", |q| q.value.raw.as_str()).into()
                }
            };
            if enumeration.declare {
                self.bind(member_scope, &name, Value::Symbol { name: name.clone() });
                continue;
            }
            let value = if let Some(initializer) = &member.initializer {
                self.enum_constant(initializer, member_scope)?
            } else if let Some(EnumScalar::Number(n)) = previous {
                Some(EnumScalar::Number(n + 1.0))
            } else {
                None
            };
            let at = self.site(scope, enumeration.span);
            self.scopes[member_scope].bindings.insert(
                name,
                Binding::EnumMember {
                    value: value.clone().unwrap_or(EnumScalar::Number(0.0)),
                    at,
                },
            );
            previous = value;
        }
        Ok(())
    }
    pub(super) fn enum_value(&self, scalar: EnumScalar, at: Site) -> EvalResult<Value> {
        match scalar {
            EnumScalar::Text(text) => Ok(Value::string(text)),
            EnumScalar::Number(n) => {
                let text = number(n);
                if !n.is_finite() {
                    return Err(self.error(at, format!("'{text}' has no compile-time value")));
                }
                if n.fract() != 0.0 {
                    return Err(self.error(at, format!("{text} is not an integer; WeiDU reads integers only")));
                }
                if n < f64::from(i32::MIN) || n > f64::from(i32::MAX) {
                    return Err(self.error(at, format!("{text} does not fit in 32 bits")));
                }
                Ok(Value::int(n as i32))
            }
        }
    }
    fn enum_binding(&mut self, mut scope: ScopeId, name: &str, at: Site) -> EvalResult<Option<EnumScalar>> {
        loop {
            let cost = match self.scopes[scope].bindings.get(name) {
                Some(Binding::EnumMember { value, .. }) => Some(value.work()),
                Some(Binding::Done(value)) => Some(value.work()),
                _ => None,
            };
            if let Some(cost) = cost {
                self.charge(cost, at)?;
            }
            if let Some(binding) = self.scopes[scope].bindings.get(name).cloned() {
                return match binding {
                    Binding::EnumMember { value, .. } => Ok(Some(value)),
                    Binding::Done(Value::Int { value, .. }) => Ok(Some(EnumScalar::Number(f64::from(value)))),
                    Binding::Done(Value::String { value }) => Ok(Some(EnumScalar::Text(value))),
                    Binding::Pending(initializer) => {
                        self.scopes[scope].bindings.insert(name.into(), Binding::Evaluating);
                        let result = self.enum_constant(initializer.expression, scope);
                        self.scopes[scope]
                            .bindings
                            .insert(name.into(), Binding::Pending(initializer));
                        result
                    }
                    Binding::Alias {
                        scope: target,
                        name: imported,
                    } => {
                        self.enter(at)?;
                        self.scopes[scope].bindings.insert(name.into(), Binding::Evaluating);
                        let result = self.enum_binding(target, &imported, at);
                        self.scopes[scope].bindings.insert(
                            name.into(),
                            Binding::Alias {
                                scope: target,
                                name: imported,
                            },
                        );
                        self.leave();
                        result
                    }
                    Binding::Evaluating
                    | Binding::Uninitialized
                    | Binding::Done(_)
                    | Binding::Namespace(_)
                    | Binding::External(_) => Ok(None),
                    Binding::Unsupported { .. } => Ok(None),
                };
            }
            let Some(parent) = self.scopes[scope].parent else {
                return Ok(None);
            };
            scope = parent;
        }
    }
    fn enum_constant(&mut self, expression: &'a Expression<'a>, scope: ScopeId) -> EvalResult<Option<EnumScalar>> {
        self.enter(self.site(scope, expression.span()))?;
        let result = self.enum_constant_inner(unwrap(expression), scope);
        self.leave();
        result
    }
    fn enum_constant_inner(
        &mut self,
        expression: &'a Expression<'a>,
        scope: ScopeId,
    ) -> EvalResult<Option<EnumScalar>> {
        let at = self.site(scope, expression.span());
        let value = match expression {
            Expression::NumericLiteral(n) => Some(EnumScalar::Number(n.value)),
            Expression::StringLiteral(s) => {
                self.charge(s.value.as_str().len() as u64, at)?;
                Some(EnumScalar::Text(s.value.to_string()))
            }
            Expression::Identifier(id) => self.enum_binding(scope, id.name.as_str(), at)?,
            Expression::StaticMemberExpression(member) => {
                if let Expression::Identifier(id) = &member.object {
                    if let Some(Value::Namespace { scope: members }) = self.lookup(scope, id.name.as_str(), at)? {
                        self.enum_binding(members, member.property.name.as_str(), at)?
                    } else {
                        None
                    }
                } else {
                    None
                }
            }
            Expression::UnaryExpression(unary) => {
                if let Some(EnumScalar::Number(n)) = self.enum_constant(&unary.argument, scope)? {
                    match unary.operator {
                        UnaryOperator::UnaryPlus => Some(EnumScalar::Number(n)),
                        UnaryOperator::UnaryNegation => Some(EnumScalar::Number(-n)),
                        UnaryOperator::BitwiseNot => Some(EnumScalar::Number(f64::from(!n.to_int_32()))),
                        _ => None,
                    }
                } else {
                    None
                }
            }
            Expression::BinaryExpression(binary) => {
                let left = self.enum_constant(&binary.left, scope)?;
                let right = self.enum_constant(&binary.right, scope)?;
                match (left, right) {
                    (Some(EnumScalar::Number(a)), Some(EnumScalar::Number(b))) => {
                        let value = match binary.operator {
                            BinaryOperator::Addition => Some(a + b),
                            BinaryOperator::Subtraction => Some(a - b),
                            BinaryOperator::Multiplication => Some(a * b),
                            BinaryOperator::Division => Some(a / b),
                            BinaryOperator::Remainder => Some(a % b),
                            BinaryOperator::Exponential => Some(a.powf(b)),
                            BinaryOperator::BitwiseAnd => Some(f64::from(a.to_int_32() & b.to_int_32())),
                            BinaryOperator::BitwiseOR => Some(f64::from(a.to_int_32() | b.to_int_32())),
                            BinaryOperator::BitwiseXOR => Some(f64::from(a.to_int_32() ^ b.to_int_32())),
                            BinaryOperator::ShiftLeft => Some(f64::from(a.to_int_32().wrapping_shl(b.to_uint_32()))),
                            BinaryOperator::ShiftRight => Some(f64::from(a.to_int_32().wrapping_shr(b.to_uint_32()))),
                            BinaryOperator::ShiftRightZeroFill => {
                                Some(f64::from(a.to_uint_32().wrapping_shr(b.to_uint_32())))
                            }
                            _ => None,
                        };
                        value.map(EnumScalar::Number)
                    }
                    (Some(a), Some(b)) if binary.operator == BinaryOperator::Addition => {
                        let text = |v| match v {
                            EnumScalar::Number(n) => number(n),
                            EnumScalar::Text(s) => s,
                        };
                        Some(EnumScalar::Text(text(a) + &text(b)))
                    }
                    _ => None,
                }
            }
            Expression::TemplateLiteral(template) if template.expressions.is_empty() => template
                .quasis
                .first()
                .map(|q| EnumScalar::Text(q.value.cooked.as_ref().unwrap_or(&q.value.raw).to_string())),
            _ => None,
        };
        Ok(value)
    }
}
