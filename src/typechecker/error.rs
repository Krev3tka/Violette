use crate::lexer::span::Span;
use crate::lexer::token::Token;
use crate::typechecker::types::Ty;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BindingKind {
    Var,
    Let,
    Const,
    Param,
}

impl BindingKind {
    pub fn is_mutable(self) -> bool {
        matches!(self, BindingKind::Var)
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum DefinitionKind {
    Var,
    Fun,
    Struct,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum LoopControlKind {
    Break,
    Continue,
}

#[allow(dead_code)]
#[derive(Debug, Clone, PartialEq)]
pub enum TypeError {
    Mismatch {
        expected: Box<Ty>,
        found: Ty,
        span: Span,
        annotation_span: Box<Option<Span>>,
    },

    UnknownName {
        name: String,
        span: Span,
    },

    NotCallable {
        name: String,
        ty: Ty,
        span: Span,
    },

    ArityMismatch {
        name: String,
        expected: usize,
        found: usize,
        span: Span,
    },

    UnknownArgumentLabel {
        name: String,
        label: String,
        span: Span,
    },

    UnknownField {
        struct_name: String,
        field: String,
        span: Span,
    },

    InvalidBinaryOperator {
        operator: Token,
        left: Box<Ty>,
        right: Box<Ty>,
        span: Span,
    },

    InvalidUnaryOperator {
        operator: Token,
        operand: Ty,
        span: Span,
    },

    NoFields {
        ty: Ty,
        span: Span,
    },

    Unsupported {
        desc: String,
        span: Span,
    },

    DuplicateDefinition {
        name: String,
        first_span: Span,
        second_span: Span,
        def_kind: DefinitionKind,
    },

    ConflictingEntryPoint {
        first_decl_span: Span,
        second_decl_span: Span,
    },

    AssignmentToImmutable {
        name: String,
        kind: BindingKind,
        decl_span: Span,
        assign_span: Span,
    },

    MissingReturn {
        name: String,
        func_span: Span,
        close_brace_span: Span,
    },

    OutsideLoop {
        kind: LoopControlKind,
        span: Span,
    },

    NoSuchMethod {
        ty: Ty,
        method: String,
        span: Span,
    },

    MethodFoundAsGlobal {
        ty: Box<Ty>,
        method: String,
        span: Span,
        help: String,
    },

    NotFullMatch {
        target_name: String,
        missed_patterns: String,
        span: Span,
    },

    IfNoElse {
        if_span: Span,
        closing_span: Span,
    },

    Unreachable {
        span: Span,
    },

    TupleIndexOutOfRange {
        len: usize,
        index: usize,
        span: Span,
    },

    MissingArgumentLabel {
        expected_label: String,
        span: Span,
    },

    NotCallableAsMethod {
        name: String,
        ty: Box<Ty>,
        span: Span,
        extend_obj_name: Option<String>,
    },
}
