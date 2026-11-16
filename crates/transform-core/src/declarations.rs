use crate::eval::{EvalResult, Evaluator, Site};
use oxc_ast::ast::{ForOfStatement, ForStatement, VariableDeclaration, VariableDeclarationKind};
use oxc_ast_visit::{Visit, walk};
use oxc_span::Span;

#[derive(Debug, Default)]
struct Check {
    header: bool,
    error: Option<(Span, String)>,
}

impl<'a> Visit<'a> for Check {
    fn visit_variable_declaration(&mut self, declaration: &VariableDeclaration<'a>) {
        if self.error.is_none()
            && !declaration.declare
            && declaration.kind != VariableDeclarationKind::Const
            && !(self.header && declaration.kind == VariableDeclarationKind::Let)
        {
            let word = declaration.kind.as_str();
            self.error = Some((
                declaration.span,
                if self.header {
                    format!("'{word}' is not supported; a loop counter is declared with let")
                } else {
                    format!("'{word}' declares a value that can change, which a compile-time value cannot; use const")
                },
            ));
        }
        let header = self.header;
        self.header = false;
        walk::walk_variable_declaration(self, declaration);
        self.header = header;
    }
    fn visit_for_statement(&mut self, node: &ForStatement<'a>) {
        self.header = true;
        if let Some(init) = &node.init {
            self.visit_for_statement_init(init);
        }
        self.header = false;
        if let Some(test) = &node.test {
            self.visit_expression(test);
        }
        if let Some(update) = &node.update {
            self.visit_expression(update);
        }
        self.visit_statement(&node.body);
    }
    fn visit_for_of_statement(&mut self, node: &ForOfStatement<'a>) {
        self.header = true;
        self.visit_for_statement_left(&node.left);
        self.header = false;
        self.visit_expression(&node.right);
        self.visit_statement(&node.body);
    }
}

impl Evaluator<'_> {
    pub fn check_declarations(&self, module: usize) -> EvalResult<()> {
        let mut check = Check::default();
        check.visit_program(self.modules[module].program);
        if let Some((span, message)) = check.error {
            Err(self.error(Site { module, span }, message))
        } else {
            Ok(())
        }
    }
}
