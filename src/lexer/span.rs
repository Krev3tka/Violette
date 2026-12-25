use crate::lexer::token::Token;
use crate::parser::expression::CallArg;
use crate::parser::statement::{EnumCase, FuncParam, MatchArm, StructParam};
use crate::parser::{Expression, Statement};

#[derive(Debug, Eq, PartialEq, Clone, Copy, Ord, PartialOrd, Default)]
pub struct Position {
    /// 1-based line number
    pub line: usize,
    /// 1-based column number
    pub col: usize,
}

impl Position {
    pub fn new(line: usize, col: usize) -> Self {
        Position { line, col }
    }
}

/// Source code location represented by line and column numbers
///
/// Used for diagnostic reporting and error tracking
#[derive(Debug, Eq, PartialEq, Clone, Copy, Default)]
pub struct Span {
    pub start: Position,
    pub end: Position,
}

impl Span {
    pub fn new(start: Position, end: Position) -> Self {
        Span { start, end }
    }

    pub fn merge(&self, with: &Span) -> Span {
        Self {
            start: self.start.min(with.start),
            end: self.end.max(with.end),
        }
    }

    pub fn to_range(self, src: &str) -> std::ops::Range<usize> {
        let start = Self::pos_to_char_offset(src, self.start);
        let end = Self::pos_to_char_offset(src, self.end);

        if end > start {
            start..end
        } else if self.start.line > 0 {
            let max_len = src.chars().count();
            start..(start + 1).min(max_len)
        } else {
            0..0
        }
    }

    fn pos_to_char_offset(src: &str, pos: Position) -> usize {
        if pos.line == 0 || pos.col == 0 {
            return 0;
        }

        let mut cur_line = 1;
        let mut cur_col = 1;
        let mut char_index = 0;

        for ch in src.chars() {
            if cur_line == pos.line && cur_col == pos.col {
                return char_index;
            }

            if ch == '\n' {
                if cur_line == pos.line {
                    return char_index;
                }

                cur_line += 1;
                cur_col = 1;
            } else {
                cur_col += 1;
            }

            char_index += 1;
        }

        char_index
    }
}

/// Token paired with source code location.
#[derive(Debug, Clone, PartialEq)]
pub struct SpannedToken {
    pub token: Token,
    pub span: Span,
}

#[allow(dead_code)]
pub trait ClearSpan {
    fn clear_span(&mut self);
}

impl ClearSpan for Expression {
    fn clear_span(&mut self) {
        match self {
            Expression::Identifier { span, .. }
            | Expression::IntLiteral { span, .. }
            | Expression::FloatLiteral { span, .. }
            | Expression::BoolLiteral { span, .. }
            | Expression::StringLiteral { span, .. }
            | Expression::CharLiteral { span, .. } => *span = Span::default(),
            Expression::ArrayLiteral { values, span, .. } => {
                for v in values {
                    v.clear_span();
                }

                *span = Span::default();
            }
            Expression::TupleLiteral { values, span } => {
                for v in values {
                    v.value.clear_span();
                    v.span = Span::default();
                }

                *span = Span::default();
            }
            Expression::Infix {
                left, right, span, ..
            } => {
                left.clear_span();
                right.clear_span();
                *span = Span::default();
            }

            Expression::Prefix { right, span, .. } => {
                right.clear_span();
                *span = Span::default();
            }

            Expression::Postfix { left, span, .. } => {
                left.clear_span();
                *span = Span::default();
            }

            Expression::Index {
                left, index, span, ..
            } => {
                left.clear_span();
                index.clear_span();
                *span = Span::default();
            }

            Expression::Call {
                function,
                args,
                span,
                ..
            } => {
                function.clear_span();
                for arg in args {
                    arg.span = Span::default();
                    arg.value.clear_span();
                }
                *span = Span::default();
            }

            Expression::Match {
                target, arms, span, ..
            } => {
                target.clear_span();
                for arm in arms {
                    arm.clear_span();
                }
                *span = Span::default();
            }

            Expression::Block { body, span, .. } => {
                for stmt in body {
                    stmt.clear_span();
                }
                *span = Span::default();
            }

            Expression::StructLiteral { fields, span, .. } => {
                for f in fields {
                    f.field_val.clear_span();
                }
                *span = Span::default();
            }

            Expression::Field { object, span, .. } => {
                object.clear_span();
                *span = Span::default();
            }

            Expression::MethodCall {
                object, args, span, ..
            } => {
                object.clear_span();
                for arg in args {
                    arg.span = Span::default();
                    arg.value.clear_span();
                }
                *span = Span::default();
            }

            Expression::Lambda { body, span, .. } => {
                for stmt in body {
                    stmt.clear_span();
                }
                *span = Span::default();
            }

            Expression::Range {
                start, end, span, ..
            } => {
                if let Some(s) = start {
                    s.clear_span();
                }
                if let Some(e) = end {
                    e.clear_span();
                }
                *span = Span::default();
            }
            Expression::If {
                condition,
                then_block,
                else_if,
                else_block,
                span,
                closing_span,
            } => {
                condition.clear_span();
                for stmt in then_block {
                    stmt.clear_span();
                }
                for else_if in else_if {
                    else_if.condition.clear_span();
                    for stmt in &mut else_if.block {
                        stmt.clear_span();
                    }
                    else_if.span = Span::default();
                }

                for stmt in else_block {
                    stmt.clear_span();
                }

                *closing_span = None;
                *span = Span::default();
            }
        }
    }
}

impl ClearSpan for Statement {
    fn clear_span(&mut self) {
        match self {
            Statement::Expression { expression, span } => {
                expression.clear_span();
                *span = Span::default();
            }
            Statement::Var {
                value,
                span,
                type_span,
                ..
            }
            | Statement::Let {
                value,
                span,
                type_span,
                ..
            } => {
                value.clear_span();

                if let Some(t_span) = type_span {
                    *t_span = Span::default()
                };

                *span = Span::default();
            }
            Statement::Const {
                value,
                span,
                type_span,
                ..
            } => {
                value.clear_span();

                *type_span = Span::default();
                *span = Span::default();
            }
            Statement::Defer { callee, span } => {
                callee.clear_span();

                *span = Span::default();
            }
            Statement::While {
                condition,
                body,
                span,
                ..
            } => {
                condition.clear_span();
                for stmt in body {
                    stmt.clear_span();
                }
                *span = Span::default();
            }
            Statement::ForRange {
                iterable,
                body,
                span,
                ..
            } => {
                iterable.clear_span();
                for stmt in body {
                    stmt.clear_span();
                }
                *span = Span::default();
            }
            Statement::Break { span } => *span = Span::default(),
            Statement::Continue { span } => *span = Span::default(),
            Statement::Return { value, span } => {
                if let Some(val) = value {
                    val.clear_span();
                }
                *span = Span::default();
            }
            Statement::ExternFunc { params, span, .. } => {
                for param in params {
                    param.clear_span();
                }

                *span = Span::default();
            }
            Statement::Func {
                params,
                body,
                span,
                ending_span,
                ..
            } => {
                for param in params {
                    param.clear_span();
                }
                for stmt in body {
                    stmt.clear_span();
                }
                *span = Span::default();
                *ending_span = Span::default()
            }
            Statement::Struct { fields, span, .. } => {
                for field in fields {
                    field.clear_span();
                }
                *span = Span::default();
            }
            Statement::Method {
                params,
                body,
                span,
                ending_span,
                ..
            } => {
                for param in params {
                    param.clear_span();
                }
                for stmt in body {
                    stmt.clear_span();
                }
                *span = Span::default();
                *ending_span = Span::default()
            }
            Statement::Extend { methods, span, .. } => {
                for method in methods {
                    method.clear_span();
                }

                *span = Span::default();
            }
            Statement::Enum { cases, span, .. } => {
                for case in cases {
                    case.clear_span()
                }

                *span = Span::default();
            }
            Statement::Repeat { body, span, .. } => {
                for stmt in body {
                    stmt.clear_span();
                }

                *span = Span::default();
            }
        }
    }
}

impl ClearSpan for MatchArm {
    fn clear_span(&mut self) {
        self.pattern.clear_span();
        self.body.clear_span();
        self.span = Span::default();
    }
}

impl ClearSpan for FuncParam {
    fn clear_span(&mut self) {
        self.span = Span::default();
    }
}

impl ClearSpan for StructParam {
    fn clear_span(&mut self) {
        self.span = Span::default();
    }
}

impl ClearSpan for EnumCase {
    fn clear_span(&mut self) {
        self.span = Span::default();
    }
}

impl ClearSpan for CallArg {
    fn clear_span(&mut self) {
        self.value.clear_span();
        self.span = Span::default();
    }
}
