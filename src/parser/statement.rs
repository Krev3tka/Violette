use crate::lexer::span::Span;
use crate::lexer::token::Token;
use crate::parser::ParseError::{ExpectedComma, ExpectedIdentifier};
use crate::parser::Precedence::Lowest;
use crate::parser::parser::{MAX_DEPTH, Parser};
use crate::parser::program::ImportItem;
use crate::parser::types::{BindingPattern, Type};
use crate::parser::{Expression, ParseError};
use crate::typechecker::error::BindingKind;

#[derive(Debug, PartialEq, Clone)]
pub enum Statement {
    Expression {
        expression: Expression,
        span: Span,
    },

    Var {
        pattern: BindingPattern,
        annotated_type: Option<Type>,
        type_span: Option<Span>,
        value: Expression,
        span: Span,
    },

    Let {
        pattern: BindingPattern,
        annotated_type: Option<Type>,
        type_span: Option<Span>,
        value: Expression,
        span: Span,
    },

    Const {
        name: String,
        annotated_type: Type,
        type_span: Span,
        value: Expression,
        span: Span,
    },

    While {
        condition: Expression,
        body: Vec<Statement>,
        span: Span,
    },

    ForRange {
        variable: String,
        iterable: Expression,
        body: Vec<Statement>,
        span: Span,
    },

    Repeat {
        body: Vec<Statement>,
        span: Span,
    },

    Break {
        span: Span,
    },

    Continue {
        span: Span,
    },

    Return {
        value: Option<Expression>,
        span: Span,
    },

    ExternFunc {
        name: String,
        params: Vec<FuncParam>,
        return_type: Option<Type>,
        span: Span,
    },

    Defer {
        callee: Box<Statement>,
        span: Span,
    },

    Func {
        name: String,
        generic_params: Vec<String>,
        params: Vec<FuncParam>,
        return_type: Option<Type>,
        body: Vec<Statement>,
        span: Span,
        ending_span: Span,
    },

    Struct {
        name: String,
        generic_params: Vec<String>,
        fields: Vec<StructParam>,
        span: Span,
    },

    Method {
        name: String,
        obj_name: String,
        obj_type: Type,
        is_ref_obj: bool,
        params: Vec<FuncParam>,
        return_type: Option<Type>,
        body: Vec<Statement>,
        span: Span,
        ending_span: Span,
    },

    Extend {
        obj_name: String,
        target: Type,
        obj_span: Span,
        methods: Vec<Statement>,
        span: Span,
    },

    Enum {
        name: String,
        cases: Vec<EnumCase>,
        span: Span,
    },
}

#[derive(Debug, PartialEq, Clone)]
pub struct ElseIf {
    pub condition: Expression,
    pub block: Vec<Statement>,
    pub span: Span,
}

#[derive(Debug, PartialEq, Clone)]
pub struct FuncParam {
    pub name: String,
    pub annotated_name: String,
    pub param_type: Type,
    pub span: Span,
    pub kind: BindingKind,
    pub is_ref: bool,
}

#[derive(Debug, PartialEq, Clone)]
pub struct StructParam {
    pub name: String,
    pub param_type: Type,
    pub span: Span,
    pub kind: BindingKind,
}

impl StructParam {
    pub fn to_func(&self) -> FuncParam {
        FuncParam {
            name: self.name.clone(),
            annotated_name: self.name.clone(),
            param_type: self.param_type.clone(),
            span: self.span,
            kind: self.kind,
            is_ref: false,
        }
    }
}

#[derive(Debug, PartialEq, Clone)]
pub struct MatchArm {
    pub pattern: Expression,
    pub body: Expression,
    pub span: Span,
}

#[derive(Debug, PartialEq, Clone)]
pub struct EnumCase {
    pub name: String,
    pub payload: Option<Type>,
    pub span: Span,
}

impl Parser {
    pub fn parse_statement(&mut self) -> Result<Statement, ParseError> {
        self.depth += 1;

        if self.depth > MAX_DEPTH {
            self.depth -= 1;
            return Err(ParseError::TooDeep {
                span: self.current_token.span,
            });
        }
        let result = self.parse_statement_inner();
        self.depth -= 1;
        result
    }

    fn parse_statement_inner(&mut self) -> Result<Statement, ParseError> {
        let mut span = self.current_token.span;
        match &self.current_token.token {
            Token::Var | Token::Let => {
                let kw_token = self.current_token.token.clone();

                self.next_token();

                let mut open_span = None;

                let names = match &self.current_token.token {
                    Token::LowerIdent(var_name) => vec![var_name.clone()],
                    Token::LeftParen => {
                        open_span = Some(self.current_token.span);

                        self.next_token();

                        let mut tuple_names = Vec::new();

                        while !matches!(self.current_token.token, Token::RightParen) {
                            if let Token::LowerIdent(var_name) = self.current_token.token.clone() {
                                tuple_names.push(var_name);
                            }

                            self.next_token();

                            if matches!(self.current_token.token.clone(), Token::Comma) {
                                self.next_token();
                            }
                        }

                        open_span = Some(open_span.unwrap().merge(&self.current_token.span));

                        tuple_names
                    }
                    Token::UpperIdent(_) => {
                        return Err(ParseError::ExpectedLowercaseIdent {
                            context: match kw_token {
                                Token::Var => "after 'var'",
                                Token::Let => "after 'let'",
                                _ => unreachable!(),
                            },
                            span: self.current_token.span,
                        });
                    }
                    _ => {
                        return Err(ParseError::ExpectedIdentifier {
                            context: match kw_token {
                                Token::Var => "after 'var'",
                                Token::Let => "after 'let'",
                                _ => unreachable!(),
                            },
                            found: self.current_token.token.clone(),
                            span: self.current_token.span,
                        });
                    }
                };

                span = self.current_token.span;

                let mut type_span = None;
                let mut annotated_type = None;

                self.next_token();
                if matches!(self.current_token.token.clone(), Token::Colon) {
                    self.next_token();

                    type_span = Some(self.current_token.span);
                    annotated_type = Some(self.parse_type()?);
                    type_span = Some(type_span.unwrap().merge(&self.prev_span));
                }

                self.expect(
                    Token::Assign,
                    ParseError::ExpectedAssign {
                        context: "after variable name",
                        found: self.current_token.token.clone(),
                        span: self.current_token.span,
                    },
                )?;

                self.skip_terminators();

                let value = self.parse_expression(Lowest)?;
                self.next_token();

                let pattern = if names.len() == 1 {
                    BindingPattern::Ident(names[0].clone())
                } else {
                    BindingPattern::Tuple(names)
                };

                match kw_token {
                    Token::Var => Ok(Statement::Var {
                        pattern,
                        value,
                        span: if let Some(op_span) = open_span {
                            op_span
                        } else {
                            span
                        },
                        annotated_type,
                        type_span,
                    }),
                    Token::Let => Ok(Statement::Let {
                        pattern,
                        value,
                        span: if let Some(op_span) = open_span {
                            op_span
                        } else {
                            span
                        },
                        annotated_type,
                        type_span,
                    }),
                    _ => unreachable!(),
                }
            }
            Token::Const => {
                self.next_token();
                let name = match &self.current_token.token {
                    Token::LowerIdent(var_name) | Token::UpperIdent(var_name) => var_name.clone(),
                    _ => {
                        return Err(ParseError::ExpectedIdentifier {
                            context: "after `const`",
                            found: self.current_token.token.clone(),
                            span: self.current_token.span,
                        });
                    }
                };

                span = self.current_token.span;

                self.next_token();

                self.expect(
                    Token::Colon,
                    ParseError::ExpectedColon {
                        context: "after `const` variable name",
                        found: self.current_token.token.clone(),
                        span: self.current_token.span,
                    },
                )?;

                let mut type_span = self.current_token.span;
                let annotated_type = self.parse_type()?;

                type_span = type_span.merge(&self.current_token.span);

                self.expect(
                    Token::Assign,
                    ParseError::ExpectedAssign {
                        context: "after const variable name",
                        found: self.current_token.token.clone(),
                        span: self.current_token.span,
                    },
                )?;

                self.skip_terminators();

                let value = self.parse_expression(Lowest)?;
                self.next_token();

                Ok(Statement::Const {
                    name,
                    annotated_type,
                    type_span,
                    value,
                    span,
                })
            }
            Token::While => self.parse_while_statement(),
            Token::For => self.parse_for_statement(),
            Token::Repeat => self.parse_repeat_statement(),
            Token::Func
                if matches!(
                    self.peek_token.token,
                    Token::LowerIdent(_) | Token::UpperIdent(_) | Token::LeftParen
                ) =>
            {
                self.parse_function(None)
            }
            Token::Break => {
                self.next_token();
                Ok(Statement::Break { span })
            }
            Token::Continue => {
                self.next_token();
                Ok(Statement::Continue { span })
            }
            Token::Extern => self.parse_extern(),
            Token::Defer => {
                self.next_token();
                let callee = self.parse_statement()?;

                Ok(Statement::Defer {
                    callee: Box::new(callee),
                    span,
                })
            }
            Token::Return => {
                self.next_token();
                let value = match self.parse_expression(Lowest) {
                    Ok(expr) => {
                        if !matches!(self.current_token.token, Token::Eof) {
                            self.next_token();
                        }
                        expr
                    }
                    Err(e) => {
                        if matches!(
                            self.current_token.token,
                            Token::Newline | Token::Eof | Token::RightBrace
                        ) {
                            return Ok(Statement::Return { value: None, span });
                        }
                        return Err(e);
                    }
                };

                Ok(Statement::Return {
                    value: Some(value),
                    span,
                })
            }
            Token::Struct => self.parse_struct(),
            Token::Extend => self.parse_extend(),
            Token::Enum => self.parse_enum(),
            _ => {
                let expr = self.parse_expression(Lowest)?;
                if !matches!(
                    expr,
                    Expression::If { .. } | Expression::Block { .. } | Expression::Match { .. }
                ) {
                    self.next_token();
                }
                Ok(Statement::Expression {
                    expression: expr,
                    span,
                })
            }
        }
    }

    pub fn parse_else_if_statement(&mut self) -> Result<ElseIf, ParseError> {
        let span = self.current_token.span;

        self.expect(Token::If, self.unexpected(&self.current_token))?;

        let saved = self.allowed_struct_literal;
        self.allowed_struct_literal = false;
        let condition = self.parse_expression(Lowest)?;
        self.allowed_struct_literal = saved;

        self.next_token();
        let block: Vec<Statement>;

        if matches!(self.current_token.token.clone(), Token::LeftBrace) {
            self.next_token();
            (block, _) = self.parse_block()?;
        } else {
            self.next_token();
            block = vec![Statement::Expression {
                expression: self.parse_expression(Lowest)?,
                span,
            }];
            self.next_token();
        }

        Ok(ElseIf {
            condition,
            block,
            span,
        })
    }

    pub fn parse_for_statement(&mut self) -> Result<Statement, ParseError> {
        self.expect(Token::For, self.unexpected(&self.current_token))?;

        if let Token::LowerIdent(var) = self.current_token.token.clone() {
            if matches!(self.peek_token.token, Token::In) {
                self.next_token();
                self.expect(Token::In, self.unexpected(&self.current_token))?;

                self.parse_for_range(&var)
            } else {
                Err(ParseError::InvalidForLoopSyntax {
                    span: self.current_token.span,
                })
            }
        } else {
            Err(ParseError::InvalidForLoopSyntax {
                span: self.current_token.span,
            })
        }
    }

    pub fn parse_for_range(&mut self, var: &str) -> Result<Statement, ParseError> {
        let span = self.current_token.span;
        let variable = var.to_owned();

        let saved = self.allowed_struct_literal;
        self.allowed_struct_literal = false;
        let iterable = self.parse_expression(Lowest)?;
        self.allowed_struct_literal = saved;

        self.next_token();
        self.skip_terminators();

        self.expect(Token::LeftBrace, self.unexpected(&self.current_token))?;
        self.skip_terminators();

        let (body, _) = self.parse_block()?;

        Ok(Statement::ForRange {
            variable,
            iterable,
            body,
            span,
        })
    }

    pub fn parse_repeat_statement(&mut self) -> Result<Statement, ParseError> {
        let start_span = self.current_token.span;

        self.expect(Token::Repeat, self.unexpected(&self.current_token))?;
        self.skip_terminators();
        self.expect(Token::LeftBrace, self.unexpected(&self.current_token))?;

        self.skip_terminators();

        let (body, _) = self.parse_block()?;

        Ok(Statement::Repeat {
            body,
            span: start_span.merge(&self.current_token.span),
        })
    }

    pub fn parse_while_statement(&mut self) -> Result<Statement, ParseError> {
        self.expect(Token::While, self.unexpected(&self.current_token))?;
        let span = self.current_token.span;

        let saved = self.allowed_struct_literal;
        self.allowed_struct_literal = false;
        let condition = self.parse_expression(Lowest)?;
        self.allowed_struct_literal = saved;

        self.next_token();
        self.expect(Token::LeftBrace, self.unexpected(&self.current_token))?;

        let (body, _) = self.parse_block()?;

        Ok(Statement::While {
            condition,
            body,
            span,
        })
    }

    pub fn parse_function(&mut self, obj_type: Option<Type>) -> Result<Statement, ParseError> {
        let mut span = self.current_token.span;

        self.expect(Token::Func, self.unexpected(&self.current_token))?;

        let mut is_method = false;

        let name = match self.current_token.token.clone() {
            Token::LowerIdent(fun_name) => fun_name,
            Token::UpperIdent(_) => {
                return Err(ParseError::ExpectedLowercaseIdent {
                    context: "after 'func'",
                    span: self.current_token.span,
                });
            }
            _ => {
                return Err(ParseError::ExpectedIdentifier {
                    context: "after 'func'",
                    found: self.current_token.token.clone(),
                    span: self.current_token.span,
                });
            }
        };

        self.next_token();

        let mut generic_params = Vec::new();

        if matches!(self.current_token.token.clone(), Token::LeftBracket) {
            let open_bracket_tok = self.current_token.token.clone();
            let open_bracket_span = self.current_token.span;

            self.next_token();

            while !matches!(
                self.current_token.token.clone(),
                Token::RightBracket | Token::Eof
            ) {
                let type_param_name = match self.current_token.token.clone() {
                    Token::UpperIdent(type_name) => type_name,
                    _ => {
                        return Err(ParseError::ExpectedIdentifier {
                            context: "in generic type annotation",
                            found: self.current_token.token.clone(),
                            span: self.current_token.span,
                        });
                    }
                };

                generic_params.push(type_param_name);
                self.next_token();

                if matches!(self.current_token.token, Token::Comma) {
                    self.next_token();
                } else {
                    break;
                }
            }

            self.expect(
                Token::RightBracket,
                ParseError::UnclosedDelimiter {
                    open_token: Box::new(open_bracket_tok),
                    open_span: open_bracket_span,
                    expected_token: Box::new(Token::RightBracket),
                    found_tok: Box::new(self.current_token.token.clone()),
                    found_span: self.current_token.span,
                },
            )?;
        }

        let open_paren_tok = self.current_token.token.clone();
        let open_paren_span = self.current_token.span;

        self.expect(Token::LeftParen, self.unexpected(&self.current_token))?;

        let mut params = vec![];
        let mut is_ref = false;

        if !matches!(self.current_token.token.clone(), Token::RightParen) {
            let start_span = self.current_token.span;

            is_ref = if matches!(self.current_token.token.clone(), Token::BitAnd) {
                self.next_token();
                true
            } else {
                false
            };

            let first_kind = if matches!(self.current_token.token.clone(), Token::Var) {
                self.next_token();
                BindingKind::Var
            } else {
                BindingKind::Param
            };

            let mut annotated_name = String::new();
            let mut param_name = String::new();

            if let Token::LowerIdent(annotated) = self.current_token.token.clone()
                && let Token::LowerIdent(name) = self.peek_token.token.clone()
            {
                annotated_name = annotated;
                param_name = name;

                self.next_token();
                self.next_token();
            } else if !matches!(self.current_token.token.clone(), Token::RightParen) {
                param_name = match self.current_token.token.clone() {
                    Token::LowerIdent(name) => name,
                    _ => {
                        return Err(ParseError::ExpectedIdentifier {
                            context: "in function parameter",
                            found: self.current_token.token.clone(),
                            span: self.current_token.span,
                        });
                    }
                };

                annotated_name = "_".to_string();
                self.next_token();
            }

            let first_type;

            if !matches!(self.current_token.token.clone(), Token::RightParen) {
                if matches!(self.current_token.token.clone(), Token::Colon) {
                    self.next_token();
                    if matches!(self.current_token.token.clone(), Token::BitAnd) {
                        is_ref = true;
                        self.next_token();
                    }

                    first_type = Some(self.parse_type()?);
                } else {
                    is_method = true;
                    first_type = obj_type;
                }

                start_span.merge(&self.current_token.span);

                if !matches!(self.current_token.token.clone(), Token::RightParen) {
                    self.expect(
                        Token::Comma,
                        ExpectedComma {
                            context: "after function parameter type",
                            found: self.current_token.token.clone(),
                            span: self.current_token.span,
                        },
                    )?;
                }

                let rest_params = self.parse_func_params()?;

                params = {
                    let mut first = vec![FuncParam {
                        name: param_name.clone(),
                        annotated_name,
                        param_type: first_type.unwrap(),
                        span: start_span,
                        kind: first_kind,
                        is_ref,
                    }];

                    first.extend(rest_params.clone());

                    first
                };
            } else {
                is_method = true;
                params = vec![FuncParam {
                    name: param_name.clone(),
                    annotated_name,
                    param_type: Type::SelfTy,
                    span: start_span,
                    kind: first_kind,
                    is_ref,
                }];
            }
        }

        span = span.merge(&self.current_token.span);
        self.expect(
            Token::RightParen,
            ParseError::UnclosedDelimiter {
                open_token: Box::new(open_paren_tok),
                open_span: open_paren_span,
                expected_token: Box::new(Token::RightParen),
                found_tok: Box::new(self.current_token.token.clone()),
                found_span: self.current_token.span,
            },
        )?;

        let return_type = match self.current_token.token {
            Token::LeftBrace | Token::Assign => None,
            Token::Arrow => {
                self.next_token();
                let ty = self.parse_type()?;
                Some(ty)
            }
            _ => return Err(self.unexpected(&self.current_token)),
        };

        span = span.merge(&self.current_token.span);

        if matches!(self.current_token.token.clone(), Token::Assign) {
            self.next_token();
            self.skip_terminators();

            let expr = self.parse_expression(Lowest)?;
            self.next_token();

            let body = vec![Statement::Return {
                value: Some(expr.clone()),
                span: expr.span(),
            }];

            return if !is_method {
                Ok(Statement::Func {
                    name,
                    generic_params,
                    params,
                    return_type,
                    body,
                    span,
                    ending_span: self.current_token.span,
                })
            } else {
                Ok(Statement::Method {
                    is_ref_obj: is_ref,
                    obj_name: params.remove(0).name.clone(),
                    obj_type: Type::SelfTy,
                    name,
                    params,
                    return_type,
                    body,
                    span,
                    ending_span: self.current_token.span,
                })
            };
        }

        self.expect(Token::LeftBrace, self.unexpected(&self.current_token))?;

        let (body, ending_span) = self.parse_block()?;
        let ending_span = ending_span.unwrap();

        if is_method {
            Ok(Statement::Method {
                name,
                is_ref_obj: is_ref,
                obj_name: params.remove(0).name.clone(),
                obj_type: Type::SelfTy,
                params,
                return_type,
                body,
                span,
                ending_span,
            })
        } else {
            Ok(Statement::Func {
                name,
                generic_params,
                params,
                return_type,
                body,
                span,
                ending_span,
            })
        }
    }

    pub fn parse_extern(&mut self) -> Result<Statement, ParseError> {
        let mut span = self.current_token.span;

        self.expect(Token::Extern, self.unexpected(&self.current_token))?;
        self.expect(Token::Func, self.unexpected(&self.current_token))?;

        let name = match self.current_token.token.clone() {
            Token::LowerIdent(fun_name) => fun_name,
            Token::UpperIdent(_) => {
                return Err(ParseError::ExpectedLowercaseIdent {
                    context: "after 'extern func'",
                    span: self.current_token.span,
                });
            }
            _ => {
                return Err(ParseError::ExpectedIdentifier {
                    context: "after 'extern func'",
                    found: self.current_token.token.clone(),
                    span: self.current_token.span,
                });
            }
        };

        self.next_token();

        let open_paren_tok = self.current_token.token.clone();
        let open_paren_span = self.current_token.span;

        self.expect(Token::LeftParen, self.unexpected(&self.current_token))?;
        let params = self.parse_func_params()?;

        span = span.merge(&self.current_token.span);
        self.expect(
            Token::RightParen,
            ParseError::UnclosedDelimiter {
                open_token: Box::new(open_paren_tok),
                open_span: open_paren_span,
                expected_token: Box::new(Token::RightParen),
                found_tok: Box::new(self.current_token.token.clone()),
                found_span: self.current_token.span,
            },
        )?;

        let return_type = match self.current_token.token {
            Token::Arrow => {
                self.next_token();
                let ty = self.parse_type()?;
                Some(ty)
            }
            _ => None,
        };

        Ok(Statement::ExternFunc {
            name,
            params,
            return_type,
            span,
        })
    }

    pub fn parse_struct(&mut self) -> Result<Statement, ParseError> {
        self.expect(Token::Struct, self.unexpected(&self.current_token))?;
        let span = self.current_token.span;

        let name = match self.current_token.token.clone() {
            Token::UpperIdent(struct_name) => struct_name,
            _ => {
                return Err(ParseError::ExpectedIdentifier {
                    context: "after 'struct'",
                    found: self.current_token.token.clone(),
                    span: self.current_token.span,
                });
            }
        };

        self.next_token();

        let open_brace_tok = self.current_token.token.clone();
        let open_brace_span = self.current_token.span;

        let mut generic_params = Vec::new();

        if matches!(self.current_token.token.clone(), Token::LeftBracket) {
            let open_bracket_tok = self.current_token.token.clone();
            let open_bracket_span = self.current_token.span;

            self.next_token();

            while !matches!(
                self.current_token.token.clone(),
                Token::RightBracket | Token::Eof
            ) {
                let type_param_name = match self.current_token.token.clone() {
                    Token::UpperIdent(type_name) => type_name,
                    _ => {
                        return Err(ParseError::ExpectedIdentifier {
                            context: "in generic type annotation",
                            found: self.current_token.token.clone(),
                            span: self.current_token.span,
                        });
                    }
                };

                generic_params.push(type_param_name);
                self.next_token();

                if matches!(self.current_token.token, Token::Comma) {
                    self.next_token();
                } else {
                    break;
                }
            }

            self.expect(
                Token::RightBracket,
                ParseError::UnclosedDelimiter {
                    open_token: Box::new(open_bracket_tok),
                    open_span: open_bracket_span,
                    expected_token: Box::new(Token::RightBracket),
                    found_tok: Box::new(self.current_token.token.clone()),
                    found_span: self.current_token.span,
                },
            )?;
        }

        self.expect(Token::LeftBrace, self.unexpected(&self.current_token))?;
        self.skip_terminators();
        let mut fields = Vec::new();

        while !matches!(self.current_token.token, Token::RightBrace) {
            let field_name = match self.current_token.token.clone() {
                Token::LowerIdent(name) => name,
                Token::UpperIdent(_) => {
                    return Err(ParseError::ExpectedLowercaseIdent {
                        context: "in struct field name",
                        span: self.current_token.span,
                    });
                }
                _ => {
                    return Err(ParseError::ExpectedIdentifier {
                        context: "in struct field name",
                        found: self.current_token.token.clone(),
                        span: self.current_token.span,
                    });
                }
            };
            self.next_token();
            self.expect(Token::Colon, self.unexpected(&self.current_token))?;

            let field_type = self.parse_type()?;

            let field = StructParam {
                name: field_name,
                param_type: field_type,
                span,
                kind: BindingKind::Let,
            };

            fields.push(field);

            match self.current_token.token.clone() {
                Token::Comma => self.expect(Token::Comma, self.unexpected(&self.current_token)),
                Token::Newline => {
                    self.skip_terminators();
                    continue;
                }
                Token::RightBrace => break,
                _ => return Err(self.unexpected(&self.current_token)),
            }?;
            self.skip_terminators();
        }

        self.expect(
            Token::RightBrace,
            ParseError::UnclosedDelimiter {
                open_token: Box::new(open_brace_tok),
                open_span: open_brace_span,
                expected_token: Box::new(Token::RightBrace),
                found_tok: Box::new(self.current_token.token.clone()),
                found_span: self.current_token.span,
            },
        )?;

        Ok(Statement::Struct {
            name,
            generic_params,
            fields,
            span,
        })
    }

    pub fn parse_enum(&mut self) -> Result<Statement, ParseError> {
        let start_span = self.current_token.span;
        self.next_token();

        let name = match self.current_token.token.clone() {
            Token::UpperIdent(s) => s,
            _ => {
                return Err(ParseError::ExpectedIdentifier {
                    context: "after `variant`",
                    found: self.current_token.token.clone(),
                    span: self.current_token.span,
                });
            }
        };

        self.next_token();

        let open_brace_tok = self.current_token.token.clone();
        let open_brace_span = self.current_token.span;
        self.expect(Token::LeftBrace, self.unexpected(&self.current_token))?;

        let mut cases = Vec::new();

        while !matches!(self.current_token.token, Token::RightBrace) {
            self.skip_terminators();
            let case_span = self.current_token.span;

            let case_name = match self.current_token.token.clone() {
                Token::UpperIdent(s) => s,
                _ => {
                    return Err(ParseError::ExpectedIdentifier {
                        context: "in variant case name",
                        found: self.current_token.token.clone(),
                        span: self.current_token.span,
                    });
                }
            };

            self.next_token();

            let payload = if matches!(self.current_token.token.clone(), Token::LeftParen) {
                let open_tok = self.current_token.token.clone();
                let open_span = self.current_token.span;
                self.next_token();

                let p_ty = self.parse_type()?;

                self.expect(
                    Token::RightParen,
                    ParseError::UnclosedDelimiter {
                        open_token: Box::new(open_tok),
                        open_span,
                        expected_token: Box::new(Token::RightParen),
                        found_tok: Box::new(self.current_token.token.clone()),
                        found_span: self.current_token.span,
                    },
                )?;
                Some(p_ty)
            } else {
                None
            };

            cases.push(EnumCase {
                name: case_name,
                payload,
                span: case_span,
            });

            self.skip_terminators();
            match self.current_token.token.clone() {
                Token::Comma => self.expect(Token::Comma, self.unexpected(&self.current_token)),
                Token::Newline => {
                    self.skip_terminators();
                    continue;
                }
                Token::RightBrace => break,
                _ => return Err(self.unexpected(&self.current_token)),
            }?;
            self.skip_terminators();
        }

        self.expect(
            Token::RightBrace,
            ParseError::UnclosedDelimiter {
                open_token: Box::new(open_brace_tok),
                open_span: open_brace_span,
                expected_token: Box::new(Token::RightBrace),
                found_tok: Box::new(self.current_token.token.clone()),
                found_span: self.current_token.span,
            },
        )?;

        Ok(Statement::Enum {
            name,
            cases,
            span: start_span.merge(&self.current_token.span),
        })
    }

    pub fn parse_package(&mut self) -> Result<String, ParseError> {
        self.skip_terminators();
        self.expect(Token::Package, self.unexpected(&self.current_token))?;

        let name = match self.current_token.token.clone() {
            Token::LowerIdent(n) | Token::UpperIdent(n) => n,
            _ => {
                return Err(ParseError::ExpectedIdentifier {
                    context: "after 'package'",
                    found: self.current_token.token.clone(),
                    span: self.current_token.span,
                });
            }
        };

        Ok(name)
    }

    pub fn parse_imports(&mut self) -> Result<Vec<ImportItem>, ParseError> {
        self.expect(Token::Import, self.unexpected(&self.current_token))?;
        let mut packages = Vec::new();

        let item = self.parse_single_import_item()?;

        packages.push(item);

        Ok(packages)
    }

    pub fn parse_extend(&mut self) -> Result<Statement, ParseError> {
        let start_span = self.current_token.span;

        self.expect(Token::Extend, self.unexpected(&self.current_token))?;

        let mut obj_span = self.current_token.span;

        let obj_name = match self.current_token.token.clone() {
            Token::LowerIdent(name) => name.clone(),
            _ => {
                return Err(ExpectedIdentifier {
                    context: "in `extend` header",
                    found: self.current_token.token.clone(),
                    span: self.current_token.span,
                });
            }
        };

        self.next_token();

        self.expect(
            Token::Colon,
            ParseError::ExpectedColon {
                context: "after object name in `extend`",
                found: self.current_token.token.clone(),
                span: self.current_token.span,
            },
        )?;

        let target = self.parse_type()?;

        obj_span = obj_span.merge(&self.current_token.span);

        self.skip_terminators();

        let end_span = self.current_token.span;
        let open_brace_tok = self.current_token.token.clone();
        let open_brace_span = self.current_token.span;

        self.expect(Token::LeftBrace, self.unexpected(&self.current_token))?;
        self.skip_terminators();

        let mut methods = Vec::new();

        while !matches!(self.current_token.token, Token::RightBrace | Token::Eof) {
            let method = self.parse_function(Some(target.clone()))?;

            match method {
                Statement::Func { .. } | Statement::Method { .. } => {
                    methods.push(method);
                    self.skip_terminators();
                }
                _ => {
                    return Err(ParseError::InvalidSyntaxInExtend {
                        found: self.current_token.token.clone(),
                        span: self.current_token.span,
                    });
                }
            }
        }

        self.expect(
            Token::RightBrace,
            ParseError::UnclosedDelimiter {
                open_token: Box::new(open_brace_tok),
                open_span: open_brace_span,
                expected_token: Box::new(Token::RightBrace),
                found_tok: Box::new(self.current_token.token.clone()),
                found_span: self.current_token.span,
            },
        )?;

        Ok(Statement::Extend {
            obj_name,
            obj_span,
            target,
            methods,
            span: start_span.merge(&end_span),
        })
    }

    fn parse_statements(&mut self) -> Result<Vec<Statement>, ParseError> {
        let mut statements = Vec::new();
        self.skip_terminators();

        while !matches!(self.current_token.token, Token::RightBrace | Token::Eof) {
            let stmt = self.parse_statement()?;
            statements.push(stmt);
            self.skip_terminators();
        }

        Ok(statements)
    }

    pub fn parse_block(&mut self) -> Result<(Vec<Statement>, Option<Span>), ParseError> {
        let saved = self.allowed_struct_literal;
        self.allowed_struct_literal = true;
        let statements = self.parse_statements()?;
        self.allowed_struct_literal = saved;

        if !matches!(self.current_token.token, Token::RightBrace) {
            return Err(ParseError::UnexpectedEof {
                expected: "closing brace '}'",
                span: self.current_token.span,
            });
        }
        let end_span = self.current_token.span;
        self.next_token();

        Ok((statements, Some(end_span)))
    }

    pub fn parse_top_level(&mut self) -> Result<Vec<Statement>, ParseError> {
        self.parse_statements()
    }

    fn parse_single_import_item(&mut self) -> Result<ImportItem, ParseError> {
        let span = self.current_token.span;

        let mut module_name = match self.current_token.token.clone() {
            Token::LowerIdent(name) | Token::UpperIdent(name) => name,
            _ => {
                return Err(ParseError::ExpectedIdentifier {
                    context: "after 'using'",
                    found: self.current_token.token.clone(),
                    span: self.current_token.span,
                });
            }
        };

        self.next_token();

        while matches!(self.current_token.token.clone(), Token::Dot) {
            self.next_token();

            let sub = match self.current_token.token.clone() {
                Token::LowerIdent(name) | Token::UpperIdent(name) => name,
                _ => {
                    return Err(ParseError::ExpectedIdentifier {
                        context: "in module path",
                        found: self.current_token.token.clone(),
                        span: self.current_token.span,
                    });
                }
            };

            self.next_token();

            module_name.push('.');
            module_name.push_str(&sub);
        }

        self.skip_terminators();

        let mut symbols = Vec::new();

        if let Token::LeftParen = self.current_token.token.clone() {
            let open_paren_tok = self.current_token.token.clone();
            let open_paren_span = self.current_token.span;

            self.next_token();

            self.skip_terminators();

            while !matches!(self.current_token.token.clone(), Token::RightParen) {
                let item_name = match self.current_token.token.clone() {
                    Token::LowerIdent(name) | Token::UpperIdent(name) => name,
                    _ => {
                        return Err(ParseError::ExpectedIdentifier {
                            context: "in item importing",
                            found: self.current_token.token.clone(),
                            span: self.current_token.span,
                        });
                    }
                };

                self.next_token();

                symbols.push(item_name);

                if matches!(self.current_token.token.clone(), Token::Comma) {
                    self.next_token();
                }

                self.skip_terminators();
            }

            self.expect(
                Token::RightParen,
                ParseError::UnclosedDelimiter {
                    open_token: Box::new(open_paren_tok),
                    open_span: open_paren_span,
                    expected_token: Box::new(Token::RightParen),
                    found_tok: Box::new(self.current_token.token.clone()),
                    found_span: self.current_token.span,
                },
            )?;

            self.skip_terminators();
        }

        Ok(ImportItem {
            module: module_name,
            symbols,
            span,
        })
    }
}

impl Statement {
    pub fn span(&self) -> Span {
        match self {
            Statement::Expression { span, .. } => *span,
            Statement::Var { span, .. } => *span,
            Statement::Let { span, .. } => *span,
            Statement::Const { span, .. } => *span,
            Statement::While { span, .. } => *span,
            Statement::ForRange { span, .. } => *span,
            Statement::Repeat { span, .. } => *span,
            Statement::Return { span, .. } => *span,
            Statement::ExternFunc { span, .. } => *span,
            Statement::Func { span, .. } => *span,
            Statement::Struct { span, .. } => *span,
            Statement::Method { span, .. } => *span,
            Statement::Extend { span, .. } => *span,
            Statement::Break { span } => *span,
            Statement::Continue { span } => *span,
            Statement::Enum { span, .. } => *span,
            Statement::Defer { span, .. } => *span,
        }
    }
}
