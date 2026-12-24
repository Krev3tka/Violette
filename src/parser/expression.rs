use crate::lexer::lexer::Lexer;
use crate::lexer::span::{Position, Span};
use crate::lexer::token::Token;
use crate::parser::Expression::TupleLiteral;
use crate::parser::Precedence::{Lowest, Prefix};
use crate::parser::parser::{MAX_DEPTH, Parser};
use crate::parser::statement::{ElseIf, FuncParam, MatchArm};
use crate::parser::types::{BindingPattern, Type};
use crate::parser::{ParseError, Precedence, Statement};
use crate::typechecker::error::BindingKind;

#[derive(Clone, Debug, PartialEq)]
pub enum Expression {
    Identifier {
        name: String,
        span: Span,
    },

    IntLiteral {
        val: isize,
        span: Span,
    },

    FloatLiteral {
        val: f64,
        span: Span,
    },

    BoolLiteral {
        val: bool,
        span: Span,
    },

    CharLiteral {
        val: char,
        span: Span,
    },

    StringLiteral {
        val: String,
        span: Span,
    },

    ArrayLiteral {
        values: Vec<Expression>,
        span: Span,
    },

    TupleLiteral {
        values: Vec<TupleElem>,
        span: Span,
    },

    StructLiteral {
        name: String,
        fields: Vec<StructLiteralField>,
        span: Span,
    },

    Prefix {
        operator: Token,
        right: Box<Expression>,
        span: Span,
    },

    Infix {
        left: Box<Expression>,
        operator: Token,
        right: Box<Expression>,
        span: Span,
    },

    Postfix {
        left: Box<Expression>,
        operator: Token,
        span: Span,
    },

    Index {
        left: Box<Expression>,
        index: Box<Expression>,
        span: Span,
    },

    Call {
        function: Box<Expression>,
        args: Vec<CallArg>,
        span: Span,
    },

    Block {
        body: Vec<Statement>,
        span: Span,
    },

    Match {
        target: Box<Expression>,
        arms: Vec<MatchArm>,
        span: Span,
    },

    Field {
        object: Box<Expression>,
        name: String,
        span: Span,
    },

    MethodCall {
        object: Box<Expression>,
        name: String,
        args: Vec<CallArg>,
        span: Span,
    },

    Lambda {
        params: Vec<FuncParam>,
        return_type: Option<Type>,
        body: Vec<Statement>,
        span: Span,
    },

    Range {
        start: Option<Box<Expression>>,
        end: Option<Box<Expression>>,
        range_kind: RangeKind,
        span: Span,
    },

    If {
        condition: Box<Expression>,
        then_block: Vec<Statement>,
        else_if: Vec<ElseIf>,
        else_block: Vec<Statement>,
        span: Span,
        closing_span: Option<Span>,
    },
}

#[derive(Debug, PartialEq, Clone)]
pub struct CallArg {
    pub label: Option<String>,
    pub value: Expression,
    pub span: Span,
}

#[derive(Debug, PartialEq, Clone)]
pub struct TupleElem {
    pub label: Option<String>,
    pub value: Expression,
    pub span: Span,
}

#[derive(Debug, PartialEq, Clone)]
pub struct StructLiteralField {
    pub field_name: String,
    pub field_val: Box<Expression>,
}

#[derive(Debug, PartialEq, Clone)]
pub enum RangeKind {
    /// # Exclusive range
    /// **doesn't include right bound of the range**
    ///
    /// # Examples:
    /// # Examples:
    /// ```violette
    /// funс main() {
    ///     for i in 1..10 {
    ///         print(i, ", ")
    ///     }
    /// }
    /// ```
    /// ## Output:
    /// `1, 2, 3, 4, 5, 6, 7, 8, 9,`
    Exclusive,

    /// # Inclusive range
    /// **include right bound of the range**
    ///
    /// # Examples:
    /// ```violette
    /// funс main() {
    ///     for i in 1..=10 {
    ///         print(i, ", ")
    ///     }
    /// }
    /// ```
    /// ## Output:
    /// `1, 2, 3, 4, 5, 6, 7, 8, 9, 10,`
    Inclusive,
}

pub fn token_precedence(token: &Token) -> Precedence {
    match token {
        Token::Assign
        | Token::AddAndAssign
        | Token::SubAndAssign
        | Token::MulAndAssign
        | Token::DivAndAssign
        | Token::ModAndAssign => Precedence::Assign,
        Token::Equals | Token::NotEquals => Precedence::Equals,
        Token::LogicOr => Precedence::LogicOr,
        Token::LogicAnd => Precedence::LogicAnd,
        Token::BitOr => Precedence::BitOr,
        Token::BitXOR => Precedence::BitXor,
        Token::BitAnd => Precedence::BitAnd,
        Token::Less | Token::Greater | Token::LessOrEquals | Token::GreaterOrEquals => {
            Precedence::LessGreater
        }
        Token::Sprout => Precedence::Sprout,
        Token::LeftShift | Token::RightShift => Precedence::Shift,
        Token::DoubleDotLess | Token::DoubleDotAssign => Precedence::Range,
        Token::Add | Token::Subtract => Precedence::Sum,
        Token::Multiply | Token::Divide | Token::Modulus => Precedence::Product,
        Token::Power => Precedence::Power,
        Token::Increment
        | Token::Decrement
        | Token::LeftParen
        | Token::LeftBracket
        | Token::Dot => Precedence::Postfix,
        _ => Lowest,
    }
}

impl Parser {
    pub fn parse_expression(&mut self, precedence: Precedence) -> Result<Expression, ParseError> {
        self.depth += 1;

        if self.depth > MAX_DEPTH {
            self.depth -= 1;
            return Err(ParseError::TooDeep {
                span: self.current_token.span,
            });
        }
        let result = self.parse_expression_inner(precedence);
        self.depth -= 1;
        result
    }

    fn parse_expression_inner(&mut self, precedence: Precedence) -> Result<Expression, ParseError> {
        let mut start_span = self.current_token.span;

        let mut left = match &self.current_token.token {
            Token::Int(v) => Expression::IntLiteral {
                val: *v,
                span: start_span,
            },
            Token::Float32(v) => Expression::FloatLiteral {
                val: *v as f64,
                span: start_span,
            },
            Token::Float64(v) => Expression::FloatLiteral {
                val: *v,
                span: start_span,
            },
            Token::LowerIdent(s) => Expression::Identifier {
                name: s.clone(),
                span: start_span,
            },

            Token::UpperIdent(s) => {
                if self.allowed_struct_literal && matches!(self.peek_token.token, Token::LeftBrace)
                {
                    self.parse_struct_literal(start_span)?
                } else {
                    Expression::Identifier {
                        name: s.clone(),
                        span: start_span,
                    }
                }
            }

            Token::Bool(b) => Expression::BoolLiteral {
                val: *b,
                span: start_span,
            },
            Token::String(s) => {
                let mut buf = String::new();

                let mut parts = Vec::new();

                let mut i = 0;

                while i < s.len() {
                    let bytes = s.as_bytes();

                    if bytes[i] == b'{' && bytes.get(i + 1) == Some(&b'{') {
                        buf.push('{');
                        i += 2;
                    } else if bytes[i] == b'}' && bytes.get(i + 1) == Some(&b'}') {
                        buf.push('}');
                        i += 2;
                    } else if bytes[i] == b'}' {
                        return Err(ParseError::UnexpectedClosingRightBrace {
                            context: "in string interpolation",
                            span: start_span,
                        });
                    } else if bytes[i] == b'{' {
                        if !buf.is_empty() {
                            parts.push(Expression::StringLiteral {
                                val: std::mem::take(&mut buf),
                                span: start_span,
                            })
                        }

                        let mut j = i + 1;
                        let mut depth = 1;

                        while j < bytes.len() && depth > 0 {
                            if bytes[j] == b'{' {
                                depth += 1;
                            } else if bytes[j] == b'}' {
                                depth -= 1;
                            }
                            j += 1;
                        }

                        if depth != 0 {
                            return Err(ParseError::UnclosedDelimiter {
                                open_token: Box::new(Token::LeftBrace),
                                open_span: start_span,
                                expected_token: Box::new(Token::RightBrace),
                                found_tok: Box::new(Token::Eof),
                                found_span: start_span,
                            });
                        }

                        let inner = &s[i + 1..j - 1];

                        let mut line = start_span.start.line;
                        let mut col = start_span.start.col + 1;

                        for ch in s[..=i].chars() {
                            if ch == '\n' {
                                line += 1;
                                col += 1;
                            } else {
                                col = 1;
                            }
                        }

                        let lexer = Lexer::new_at(inner, Position { line, col });
                        let mut parser = Parser::new(lexer);

                        let inner_expr = parser.parse_expression(Lowest)?;

                        if let Expression::StringLiteral { .. } = inner_expr.clone() {
                            parts.push(inner_expr)
                        } else {
                            let stringed = Expression::MethodCall {
                                object: Box::new(inner_expr.clone()),
                                name: "toString".to_string(),
                                args: vec![],
                                span: inner_expr.span(),
                            };

                            parts.push(stringed);
                        }

                        i = j;
                    } else {
                        let ch = s[i..].chars().next().unwrap();
                        buf.push(ch);
                        i += ch.len_utf8();
                    }
                }

                if !buf.is_empty() {
                    parts.push(Expression::StringLiteral {
                        val: std::mem::take(&mut buf),
                        span: start_span,
                    });
                }

                parts
                    .into_iter()
                    .reduce(|left, right| Expression::Infix {
                        left: Box::new(left),
                        operator: Token::Add,
                        right: Box::new(right),
                        span: start_span,
                    })
                    .unwrap_or(Expression::StringLiteral {
                        val: String::new(),
                        span: start_span,
                    })
            }
            Token::Char(c) => Expression::CharLiteral {
                val: *c,
                span: start_span,
            },
            Token::LeftBracket => {
                let open_token = self.current_token.token.clone();
                let open_span = self.current_token.span;

                self.next_token();
                self.skip_terminators();
                self.paren_depth += 1;

                let mut values = Vec::new();

                if matches!(self.current_token.token.clone(), Token::RightBracket) {
                    self.paren_depth -= 1;
                    return Ok(Expression::ArrayLiteral {
                        values,
                        span: open_span.merge(&self.current_token.span),
                    });
                }

                loop {
                    values.push(self.parse_expression(Lowest)?);
                    self.skip_terminators();

                    while self.paren_depth > 0 && matches!(self.peek_token.token, Token::Newline) {
                        self.next_token();
                    }

                    if matches!(self.peek_token.token, Token::Comma) {
                        self.next_token();
                        self.next_token();

                        if matches!(self.current_token.token, Token::RightBracket) {
                            break;
                        }
                    } else if matches!(self.peek_token.token.clone(), Token::RightBracket) {
                        self.next_token();
                        break;
                    } else {
                        return Err(ParseError::UnclosedDelimiter {
                            open_token: Box::new(open_token),
                            open_span,
                            expected_token: Box::new(Token::RightBracket),
                            found_tok: Box::new(self.peek_token.token.clone()),
                            found_span: self.peek_token.span,
                        });
                    }
                }

                self.paren_depth -= 1;

                Expression::ArrayLiteral {
                    values,
                    span: open_span.merge(&self.current_token.span),
                }
            }
            Token::LeftParen => {
                let open_token = self.current_token.token.clone();
                let open_span = self.current_token.span;

                self.paren_depth += 1;
                self.next_token();
                self.skip_terminators();

                match self.current_token.token.clone() {
                    Token::Subtract if matches!(self.peek_token.token, Token::RightParen) => {
                        let operator = self.current_token.token.clone();

                        let operator_span = self.current_token.span;

                        self.next_token();

                        self.paren_depth -= 1;

                        self.parse_operator_as_lambda(operator, operator_span)?
                    }
                    Token::Equals
                    | Token::NotEquals
                    | Token::Less
                    | Token::Greater
                    | Token::LessOrEquals
                    | Token::GreaterOrEquals
                    | Token::Sprout
                    | Token::Add
                    | Token::Multiply
                    | Token::Divide
                    | Token::Modulus
                    | Token::Power
                    | Token::LogicAnd
                    | Token::LogicOr
                    | Token::BitAnd
                    | Token::BitOr
                    | Token::BitXOR
                    | Token::LeftShift
                    | Token::RightShift => {
                        let operator = self.current_token.token.clone();
                        let operator_span = self.current_token.span;
                        self.next_token();

                        if matches!(self.current_token.token.clone(), Token::RightParen) {
                            self.paren_depth -= 1;
                            self.parse_operator_as_lambda(operator.clone(), operator_span)?
                        } else {
                            let expr = self.parse_right_section(operator, start_span)?;
                            self.skip_terminators();

                            if matches!(self.peek_token.token, Token::RightParen) {
                                self.next_token();
                                self.paren_depth -= 1;
                                expr
                            } else {
                                return Err(ParseError::UnclosedDelimiter {
                                    open_token: Box::new(open_token),
                                    open_span,
                                    expected_token: Box::new(Token::RightParen),
                                    found_tok: Box::new(self.peek_token.token.clone()),
                                    found_span: self.peek_token.span,
                                });
                            }
                        }
                    }
                    Token::RightParen => {
                        self.paren_depth -= 1;

                        TupleLiteral {
                            values: vec![],
                            span: open_span.merge(&self.current_token.span),
                        }
                    }
                    _ => {
                        let first_label = if let Token::LowerIdent(first_label) =
                            self.current_token.token.clone()
                            && matches!(self.peek_token.token, Token::Colon)
                        {
                            self.next_token();
                            self.next_token();
                            Some(first_label)
                        } else {
                            None
                        };

                        let first = self.parse_expression(Lowest)?;
                        self.skip_terminators();

                        if matches!(self.peek_token.token, Token::RightParen) {
                            self.next_token();
                            self.paren_depth -= 1;
                            first
                        } else if matches!(self.peek_token.token, Token::Comma) {
                            self.next_token();
                            self.next_token();
                            self.skip_terminators();

                            let mut values = vec![TupleElem {
                                label: first_label,
                                value: first.clone(),
                                span: first.span(),
                            }];

                            if matches!(self.current_token.token, Token::RightParen) {
                                self.paren_depth -= 1;
                                return Ok(TupleLiteral {
                                    values,
                                    span: open_span.merge(&self.current_token.span),
                                });
                            }

                            while !matches!(self.current_token.token, Token::RightParen) {
                                let saved = self.allowed_bare_sections;
                                self.allowed_bare_sections = true;

                                let label = if let Token::LowerIdent(label) =
                                    self.current_token.token.clone()
                                    && matches!(self.peek_token.token, Token::Colon)
                                {
                                    self.next_token();
                                    self.next_token();
                                    Some(label)
                                } else {
                                    None
                                };

                                let elem_value = self.parse_expression(Lowest)?;

                                self.allowed_bare_sections = saved;

                                values.push(TupleElem {
                                    label,
                                    value: elem_value.clone(),
                                    span: elem_value.span(),
                                });

                                self.skip_terminators();

                                if matches!(self.peek_token.token, Token::Comma) {
                                    self.next_token();
                                    self.next_token();
                                    self.skip_terminators();

                                    if matches!(self.current_token.token, Token::RightParen) {
                                        break;
                                    }
                                } else if matches!(self.peek_token.token, Token::RightParen) {
                                    self.next_token();
                                    break;
                                } else {
                                    return Err(ParseError::UnclosedDelimiter {
                                        open_token: Box::new(open_token),
                                        open_span,
                                        expected_token: Box::new(Token::RightParen),
                                        found_tok: Box::new(self.peek_token.token.clone()),
                                        found_span: self.peek_token.span,
                                    });
                                }
                            }

                            self.paren_depth -= 1;

                            TupleLiteral {
                                values,
                                span: open_span.merge(&self.current_token.span),
                            }
                        } else {
                            return Err(ParseError::UnclosedDelimiter {
                                open_token: Box::new(open_token),
                                open_span,
                                expected_token: Box::new(Token::RightParen),
                                found_tok: Box::new(self.peek_token.token.clone()),
                                found_span: self.peek_token.span,
                            });
                        }
                    }
                }
            }
            Token::Subtract | Token::LogicNot | Token::BitAnd | Token::BitNot => {
                let operator = self.current_token.token.clone();
                let op_span = self.current_token.span;

                if matches!(operator, Token::Subtract)
                    && self.allowed_bare_sections
                    && matches!(self.peek_token.token, Token::Comma | Token::RightParen)
                {
                    self.parse_operator_as_lambda(operator, op_span)?
                } else {
                    self.next_token();
                    let right = self.parse_expression(Prefix)?;

                    Expression::Prefix {
                        operator,
                        right: Box::new(right),
                        span: start_span.merge(&self.current_token.span),
                    }
                }
            }
            Token::LeftBrace => {
                let start_span = self.current_token.span;
                self.next_token();
                self.skip_terminators();

                let (body, end_span) = self.parse_block()?;

                let block_span = start_span.merge(&end_span.unwrap_or(start_span));

                let block_expr = Expression::Block {
                    body,
                    span: block_span,
                };

                if matches!(self.current_token.token.clone(), Token::LeftParen) {
                    let args = self.parse_call_args()?;

                    Expression::Call {
                        function: Box::new(block_expr),
                        args,
                        span: block_span.merge(&self.current_token.span),
                    }
                } else {
                    block_expr
                }
            }
            Token::Equals
            | Token::NotEquals
            | Token::Less
            | Token::Greater
            | Token::LessOrEquals
            | Token::GreaterOrEquals
            | Token::Add
            | Token::Multiply
            | Token::Divide
            | Token::Modulus
            | Token::Power
            | Token::LogicAnd
            | Token::LogicOr
            | Token::BitOr
            | Token::BitXOR
            | Token::LeftShift
            | Token::RightShift
                if self.allowed_bare_sections =>
            {
                let operator = self.current_token.token.clone();
                let operator_span = self.current_token.span;

                if matches!(self.peek_token.token, Token::Comma | Token::RightParen) {
                    self.parse_operator_as_lambda(operator, operator_span)?
                } else {
                    self.next_token();
                    self.parse_right_section(operator, operator_span)?
                }
            }
            Token::If => self.parse_if_expression()?,
            Token::Match => self.parse_match_expression()?,
            Token::BackSlash | Token::Lambda => self.parse_lambda()?,
            _ => return Err(self.unexpected(&self.current_token)),
        };

        // self.skip_terminators();

        while {
            if self.paren_depth > 0 {
                while matches!(self.peek_token.token, Token::Newline) {
                    self.next_token();
                }
            }

            precedence < self.peek_precedence()
                || (precedence == self.peek_precedence()
                    && matches!(self.peek_token.token, Token::Assign | Token::Power))
        } {
            match &self.peek_token.token {
                Token::Add
                | Token::Subtract
                | Token::Multiply
                | Token::Divide
                | Token::Modulus
                | Token::Equals
                | Token::NotEquals
                | Token::Assign
                | Token::Power
                | Token::AddAndAssign
                | Token::SubAndAssign
                | Token::MulAndAssign
                | Token::DivAndAssign
                | Token::ModAndAssign
                | Token::LogicAnd
                | Token::LogicOr
                | Token::BitAnd
                | Token::BitOr
                | Token::BitXOR => {
                    let peek_prec = self.peek_precedence();
                    self.next_token();
                    let operator = self.current_token.token.clone();
                    self.next_token();

                    let right = self.parse_expression(peek_prec)?;

                    left = Expression::Infix {
                        left: Box::new(left.clone()),
                        operator,
                        right: Box::new(right.clone()),
                        span: left.span().merge(&right.span()),
                    };
                }
                Token::Less | Token::Greater | Token::LessOrEquals | Token::GreaterOrEquals => {
                    let peek_prec = self.peek_precedence();
                    self.next_token();

                    let op1 = self.current_token.token.clone();
                    self.next_token();

                    let middle = self.parse_expression(peek_prec)?;

                    if matches!(self.peek_token.token.clone(), |Token::Less| Token::Greater
                        | Token::LessOrEquals
                        | Token::GreaterOrEquals)
                    {
                        self.next_token();
                        let op2 = self.current_token.token.clone();

                        self.next_token();

                        let right = self.parse_expression(peek_prec)?;

                        left = match &middle {
                            Expression::Identifier { .. } => {
                                let first_cmp = Expression::Infix {
                                    left: Box::new(left.clone()),
                                    operator: op1,
                                    right: Box::new(middle.clone()),
                                    span: start_span,
                                };

                                let second_cmp = Expression::Infix {
                                    left: Box::new(middle),
                                    operator: op2,
                                    right: Box::new(right.clone()),
                                    span: start_span,
                                };

                                Expression::Infix {
                                    left: Box::new(first_cmp),
                                    operator: Token::LogicAnd,
                                    right: Box::new(second_cmp),
                                    span: left.span().merge(&right.span()),
                                }
                            }
                            _ => {
                                let tmp = Expression::Identifier {
                                    name: "_tmp".to_string(),
                                    span: start_span,
                                };

                                let first_cmp = Expression::Infix {
                                    left: Box::new(left.clone()),
                                    operator: op1,
                                    right: Box::new(tmp.clone()),
                                    span: start_span,
                                };

                                let second_cmp = Expression::Infix {
                                    left: Box::new(tmp.clone()),
                                    operator: op2,
                                    right: Box::new(right.clone()),
                                    span: start_span,
                                };

                                Expression::Block {
                                    body: vec![
                                        Statement::Let {
                                            pattern: BindingPattern::Ident("_tmp".to_string()),
                                            annotated_type: None,
                                            type_span: None,
                                            value: middle,
                                            span: start_span,
                                        },
                                        Statement::Expression {
                                            expression: Expression::Infix {
                                                left: Box::new(first_cmp),
                                                operator: Token::LogicAnd,
                                                right: Box::new(second_cmp),
                                                span: start_span,
                                            },
                                            span: start_span,
                                        },
                                    ],
                                    span: left.span().merge(&right.span()),
                                }
                            }
                        };
                    } else {
                        left = Expression::Infix {
                            left: Box::new(left.clone()),
                            operator: op1,
                            right: Box::new(middle.clone()),
                            span: left.span().merge(&middle.span()),
                        };
                    }
                }
                Token::Decrement | Token::Increment => {
                    self.next_token();
                    let operator = self.current_token.token.clone();
                    start_span = self.current_token.span;

                    left = Expression::Postfix {
                        left: Box::new(left),
                        operator,
                        span: start_span,
                    }
                }
                Token::Dot => {
                    self.next_token();
                    left = self.parse_dot(left, start_span)?;
                }
                Token::LeftParen => {
                    self.next_token();
                    let args = self.parse_call_args()?;
                    left = Expression::Call {
                        function: Box::new(left),
                        args,
                        span: start_span,
                    };
                }
                Token::LeftBracket => {
                    self.next_token();
                    left = self.parse_index_expression(left)?;
                }
                Token::Sprout => {
                    self.next_token();
                    self.next_token();

                    let saved = self.allowed_bare_sections;
                    self.allowed_bare_sections = true;
                    let mut right = self.parse_expression(Precedence::Sprout)?;
                    self.allowed_bare_sections = saved;

                    if let Expression::Call { ref mut args, .. } = right {
                        args.insert(
                            0,
                            CallArg {
                                label: None,
                                value: left.clone(),
                                span: left.span(),
                            },
                        );
                        left = right;
                    } else {
                        left = Expression::Call {
                            function: Box::new(right),
                            args: vec![CallArg {
                                label: None,
                                value: left.clone(),
                                span: left.span(),
                            }],
                            span: start_span,
                        }
                    }
                }
                Token::LeftShift | Token::RightShift => {
                    let peek_prec = self.peek_precedence();
                    self.next_token();
                    let operator = self.current_token.token.clone();
                    self.next_token();
                    let right = self.parse_expression(peek_prec)?;

                    left = Expression::Infix {
                        left: Box::new(left),
                        operator,
                        right: Box::new(right),
                        span: start_span,
                    }
                }
                Token::DoubleDotLess | Token::DoubleDotAssign => {
                    self.next_token();
                    left = self.parse_infix_range(left)?
                }
                _ => break,
            }

            self.skip_terminators();
        }

        Ok(left)
    }

    fn parse_index_expression(&mut self, left: Expression) -> Result<Expression, ParseError> {
        let start_span = self.current_token.span;
        let open_token = self.current_token.token.clone();
        let open_span = self.current_token.span;

        self.next_token();

        let index = self.parse_expression(Lowest)?;

        if !matches!(self.peek_token.token, Token::RightBracket) {
            return Err(ParseError::UnclosedDelimiter {
                open_token: Box::new(open_token),
                open_span,
                expected_token: Box::new(Token::RightBracket),
                found_tok: Box::new(self.peek_token.token.clone()),
                found_span: self.peek_token.span,
            });
        }
        self.next_token();

        Ok(Expression::Index {
            left: Box::new(left),
            index: Box::new(index),
            span: start_span.merge(&self.current_token.span),
        })
    }

    pub fn parse_if_expression(&mut self) -> Result<Expression, ParseError> {
        let span = self.current_token.span;

        self.expect(Token::If, self.unexpected(&self.current_token))?;

        let saved = self.allowed_struct_literal;
        self.allowed_struct_literal = false;
        let cond = self.parse_expression(Lowest)?;
        self.allowed_struct_literal = saved;

        self.next_token();

        let mut then_block = Vec::new();
        let mut closing_span = None;

        if matches!(&self.current_token.token.clone(), Token::LeftBrace) {
            self.next_token();
            self.skip_terminators();

            (then_block, closing_span) = self.parse_block()?;
        }

        let mut else_if = Vec::new();
        let mut else_block = vec![];

        while matches!(self.current_token.token, Token::Else) {
            self.expect(Token::Else, self.unexpected(&self.current_token))?;

            if matches!(self.current_token.token, Token::If) {
                let else_if_stmt = self.parse_else_if_statement()?;
                else_if.push(else_if_stmt);
            } else if matches!(self.current_token.token, Token::LeftBrace) {
                self.next_token();
                (else_block, _) = self.parse_block()?;
                break;
            } else {
                return Err(ParseError::InvalidElseBranch {
                    found: self.current_token.token.clone(),
                    span: self.current_token.span,
                });
            }

            self.skip_terminators();
        }

        Ok(Expression::If {
            condition: Box::new(cond),
            then_block,
            else_if,
            else_block,
            span,
            closing_span,
        })
    }

    pub fn parse_match_expression(&mut self) -> Result<Expression, ParseError> {
        let start_span = self.current_token.span;

        self.expect(Token::Match, self.unexpected(&self.current_token))?;

        let saved = self.allowed_struct_literal;
        self.allowed_struct_literal = false;
        let target = self.parse_expression(Lowest)?;
        self.allowed_struct_literal = saved;

        self.next_token();

        let open_brace_tok = self.current_token.token.clone();
        let open_brace_span = self.current_token.span;

        self.expect(Token::LeftBrace, self.unexpected(&self.current_token))?;
        self.skip_arm_separators();

        let mut arms = Vec::new();

        while !matches!(self.current_token.token, Token::RightBrace | Token::Eof) {
            let pattern = self.parse_pattern()?;
            self.next_token();

            self.expect(
                Token::FatArrow,
                ParseError::ExpectedFatArrow {
                    found: self.current_token.token.clone(),
                    span: self.current_token.span,
                },
            )?;

            let body = if matches!(self.current_token.token, Token::LeftBrace) {
                self.next_token();
                let (block_stmts, _) = self.parse_block()?;

                Expression::Block {
                    body: block_stmts,
                    span: start_span,
                }
            } else {
                let saved = self.allowed_struct_literal;
                self.allowed_struct_literal = false;

                let e = self.parse_expression(Lowest)?;

                self.allowed_struct_literal = saved;
                self.next_token();
                e
            };
            arms.push(MatchArm {
                pattern,
                body,
                span: start_span,
            });
            self.skip_arm_separators();
        }

        if !matches!(self.current_token.token, Token::RightBrace) {
            return Err(ParseError::UnclosedDelimiter {
                open_token: Box::new(open_brace_tok),
                open_span: open_brace_span,
                expected_token: Box::new(Token::RightBrace),
                found_tok: Box::new(self.current_token.token.clone()),
                found_span: self.current_token.span,
            });
        }

        self.next_token();

        Ok(Expression::Match {
            target: Box::new(target),
            arms,
            span: start_span,
        })
    }

    pub fn parse_dot(&mut self, left: Expression, span: Span) -> Result<Expression, ParseError> {
        self.expect(Token::Dot, self.unexpected(&self.current_token))?;
        self.skip_terminators();

        let name = match self.current_token.token.clone() {
            Token::LowerIdent(name) | Token::UpperIdent(name) => name,
            Token::Int(index) => index.to_string(),
            _ => {
                return Err(ParseError::ExpectedIdentifier {
                    context: "after '.' in field access",
                    found: self.current_token.token.clone(),
                    span: self.current_token.span,
                });
            }
        };

        if matches!(self.peek_token.token, Token::LeftParen) {
            let span = self.current_token.span;
            self.next_token();
            let args = self.parse_call_args()?;
            Ok(Expression::MethodCall {
                object: Box::new(left),
                name,
                args,
                span,
            })
        } else {
            Ok(Expression::Field {
                object: Box::new(left),
                name,
                span: span.merge(&self.current_token.span),
            })
        }
    }

    pub fn parse_pattern(&mut self) -> Result<Expression, ParseError> {
        self.parse_expression(Lowest)
    }

    pub fn parse_func_params(&mut self) -> Result<Vec<FuncParam>, ParseError> {
        let mut params = Vec::new();

        while !matches!(self.current_token.token, Token::RightParen) {
            let kind = if matches!(self.current_token.token.clone(), Token::Var) {
                self.next_token();
                BindingKind::Var
            } else {
                BindingKind::Param
            };

            let start_span = self.current_token.span;

            let annotated_name;
            let param_name;

            if let Token::LowerIdent(annotated) = self.current_token.token.clone()
                && let Token::LowerIdent(name) = self.peek_token.token.clone()
            {
                annotated_name = annotated;
                param_name = name;

                self.next_token();
                self.next_token();
            } else {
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

            self.expect(Token::Colon, self.unexpected(&self.current_token))?;

            let is_ref = match self.current_token.token.clone() {
                Token::BitAnd => {
                    self.next_token();
                    true
                }
                _ => false,
            };
            let param_type = self.parse_type()?;

            let param = FuncParam {
                name: param_name,
                annotated_name,
                param_type,
                span: start_span,
                kind,
                is_ref,
            };

            params.push(param);

            match self.current_token.token.clone() {
                Token::Comma => self.expect(Token::Comma, self.unexpected(&self.current_token)),
                Token::RightParen => break,
                _ => return Err(self.unexpected(&self.current_token)),
            }?;
        }

        Ok(params)
    }

    pub fn parse_call_args(&mut self) -> Result<Vec<CallArg>, ParseError> {
        let open_paren_tok = self.current_token.token.clone();
        let open_paren_span = self.current_token.span;

        self.paren_depth += 1;
        self.next_token();
        self.skip_terminators();

        let mut args = Vec::new();

        if matches!(self.current_token.token.clone(), Token::RightParen) {
            self.paren_depth -= 1;
            return Ok(args);
        }

        loop {
            let mut label = None;
            let mut label_span = None;

            if let Token::LowerIdent(label_name) = self.current_token.token.clone()
                && matches!(self.peek_token.token.clone(), Token::Colon)
            {
                label = Some(label_name);
                label_span = Some(self.current_token.span);
                self.next_token();

                self.expect(
                    Token::Colon,
                    ParseError::ExpectedColon {
                        context: "in function call",
                        found: self.current_token.token.clone(),
                        span: self.current_token.span,
                    },
                )?;
            }

            let saved = self.allowed_bare_sections;
            self.allowed_bare_sections = true;

            let arg_value = self.parse_expression(Lowest)?;

            self.allowed_bare_sections = saved;

            let arg = CallArg {
                label,
                value: arg_value.clone(),
                span: match label_span {
                    Some(span) => span.merge(&arg_value.span()),
                    None => arg_value.span(),
                },
            };

            args.push(arg);
            self.skip_terminators();

            while self.paren_depth > 0 && matches!(self.peek_token.token, Token::Newline) {
                self.next_token();
            }

            if matches!(self.peek_token.token, Token::Comma) {
                self.next_token();
                self.next_token();

                if matches!(self.current_token.token, Token::RightParen) {
                    break;
                }
            } else if matches!(self.peek_token.token.clone(), Token::RightParen) {
                self.next_token();
                break;
            } else {
                return Err(ParseError::UnclosedDelimiter {
                    open_token: Box::new(open_paren_tok),
                    open_span: open_paren_span,
                    expected_token: Box::new(Token::RightParen),
                    found_tok: Box::new(self.peek_token.token.clone()),
                    found_span: self.peek_token.span,
                });
            }
        }

        self.paren_depth -= 1;
        Ok(args)
    }

    #[allow(dead_code)]
    pub fn parse_lambda(&mut self) -> Result<Expression, ParseError> {
        let start_span = self.current_token.span;

        if !matches!(
            self.current_token.token.clone(),
            Token::Lambda | Token::BackSlash
        ) {
            return Err(self.unexpected(&self.current_token));
        }

        self.next_token();

        let mut params = Vec::new();

        let return_type = None;

        while !matches!(
            self.current_token.token,
            Token::FatArrow | Token::RightParen | Token::Eof | Token::Arrow
        ) {
            let param_start_span = self.current_token.span;

            let mut kind = BindingKind::Param;

            if let Token::Var = self.current_token.token {
                kind = BindingKind::Var;
                self.next_token();
            }

            let name = match self.current_token.token.clone() {
                Token::LowerIdent(s) => s,
                _ => {
                    return Err(ParseError::ExpectedIdentifier {
                        context: "in lambda parameters",
                        found: self.current_token.token.clone(),
                        span: self.current_token.span,
                    });
                }
            };

            self.next_token();

            let mut param_type = Type::Infer;

            let mut is_ref = false;

            if matches!(self.current_token.token, Token::Colon) {
                self.next_token();

                if matches!(self.current_token.token, Token::BitAnd) {
                    is_ref = true;
                    self.next_token();
                }

                param_type = self.parse_type()?;
            }

            params.push(FuncParam {
                name,
                annotated_name: String::new(),
                param_type,
                span: param_start_span.merge(&self.current_token.span),
                kind,
                is_ref,
            });

            if matches!(self.current_token.token, Token::Comma) {
                self.next_token();
                if matches!(
                    self.current_token.token,
                    Token::RightParen | Token::FatArrow | Token::Arrow
                ) {
                    break;
                }
            } else if matches!(
                self.current_token.token,
                Token::RightParen | Token::FatArrow | Token::Arrow
            ) {
                break;
            } else {
                return Err(self.unexpected(&self.current_token));
            }
        }

        self.expect(Token::Arrow, self.unexpected(&self.current_token))?;

        let body = if matches!(self.current_token.token, Token::LeftBrace) {
            self.next_token();
            let (block_stmts, _) = self.parse_block()?;
            block_stmts
        } else {
            let expr = self.parse_expression(Lowest)?;
            vec![Statement::Return {
                span: expr.span(),
                value: Some(expr),
            }]
        };

        let lambda = Expression::Lambda {
            params,
            return_type,
            body,
            span: start_span,
        };

        if matches!(self.current_token.token, Token::LeftParen) {
            let args = self.parse_call_args()?;
            Ok(Expression::Call {
                function: Box::new(lambda),
                args,
                span: start_span.merge(&self.current_token.span),
            })
        } else {
            Ok(lambda)
        }
    }

    pub fn parse_right_section(
        &mut self,
        operator: Token,
        start_span: Span,
    ) -> Result<Expression, ParseError> {
        let right_part = self.parse_expression(Lowest)?;
        self.skip_terminators();

        let arg_ident = Expression::Identifier {
            name: String::from("$0"),
            span: start_span,
        };

        let body_expr = Expression::Infix {
            left: Box::new(arg_ident),
            operator,
            right: Box::new(right_part),
            span: start_span,
        };

        Ok(Expression::Lambda {
            params: vec![FuncParam {
                name: String::from("$0"),
                annotated_name: String::new(),
                param_type: Type::Infer,
                span: start_span,
                kind: BindingKind::Param,
                is_ref: false,
            }],
            return_type: None,
            body: vec![Statement::Return {
                value: Some(body_expr),
                span: start_span,
            }],
            span: start_span,
        })
    }

    pub fn parse_operator_as_lambda(
        &mut self,
        operator: Token,
        start_span: Span,
    ) -> Result<Expression, ParseError> {
        let arg_ident_0 = Expression::Identifier {
            name: String::from("$0"),
            span: start_span,
        };

        let arg_ident_1 = Expression::Identifier {
            name: String::from("$1"),
            span: start_span,
        };

        let body_expr = Expression::Infix {
            left: Box::new(arg_ident_0),
            operator: operator.clone(),
            right: Box::new(arg_ident_1),
            span: start_span,
        };

        Ok(Expression::Lambda {
            params: vec![
                FuncParam {
                    annotated_name: String::new(),
                    name: String::from("$0"),
                    param_type: Type::Infer,
                    span: start_span,
                    kind: BindingKind::Param,
                    is_ref: false,
                },
                FuncParam {
                    annotated_name: String::new(),
                    name: String::from("$1"),
                    param_type: Type::Infer,
                    span: start_span,
                    kind: BindingKind::Param,
                    is_ref: false,
                },
            ],
            return_type: None,
            body: vec![Statement::Return {
                value: Some(body_expr),
                span: start_span,
            }],
            span: start_span,
        })
    }

    pub fn parse_infix_range(&mut self, left: Expression) -> Result<Expression, ParseError> {
        let start_span = self.current_token.span;

        let range_kind = match self.current_token.token {
            Token::DoubleDotAssign => RangeKind::Inclusive,
            Token::DoubleDotLess => RangeKind::Exclusive,
            _ => unreachable!(),
        };
        self.next_token();

        let end = if matches!(
            self.current_token.token,
            Token::RightBracket
                | Token::RightParen
                | Token::Comma
                | Token::Semicolon
                | Token::Newline
        ) {
            None
        } else {
            Some(Box::new(self.parse_expression(Precedence::Range)?))
        };

        Ok(Expression::Range {
            start: Some(Box::new(left.clone())),
            end,
            range_kind,
            span: start_span,
        })
    }

    pub fn parse_struct_literal(&mut self, start_span: Span) -> Result<Expression, ParseError> {
        let name = match &self.current_token.token {
            Token::UpperIdent(n) => n.clone(),
            _ => {
                return Err(ParseError::ExpectedIdentifier {
                    context: "in struct literal name",
                    found: self.current_token.token.clone(),
                    span: self.current_token.span,
                });
            }
        };
        self.next_token();

        let open_brace_tok = self.current_token.token.clone();
        let open_brace_span = self.current_token.span;

        self.expect(Token::LeftBrace, self.unexpected(&self.current_token))?;
        self.skip_terminators();

        let mut fields = Vec::new();

        while !matches!(self.current_token.token, Token::RightBrace) {
            let field_name = match self.current_token.token.clone() {
                Token::LowerIdent(n) => n,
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

            let field_val = Box::new(self.parse_expression(Lowest)?);
            fields.push(StructLiteralField {
                field_name,
                field_val,
            });

            self.next_token();
            self.skip_terminators();

            match self.current_token.token.clone() {
                Token::Comma => self.expect(Token::Comma, self.unexpected(&self.current_token)),
                Token::RightBrace => break,
                _ => return Err(self.unexpected(&self.current_token)),
            }?;
            self.skip_terminators();
        }

        if !matches!(self.current_token.token.clone(), Token::RightBrace) {
            return Err(ParseError::UnclosedDelimiter {
                open_token: Box::new(open_brace_tok),
                open_span: open_brace_span,
                expected_token: Box::new(Token::RightBrace),
                found_tok: Box::new(self.current_token.token.clone()),
                found_span: self.current_token.span,
            });
        }

        // self.skip_terminators();

        Ok(Expression::StructLiteral {
            name,
            fields,
            span: start_span,
        })
    }

    fn skip_arm_separators(&mut self) {
        while matches!(self.current_token.token, Token::Newline | Token::Comma) {
            self.next_token();
        }
    }
}

impl Expression {
    pub fn span(&self) -> Span {
        match self {
            Expression::Identifier { span, .. } => *span,
            Expression::IntLiteral { span, .. } => *span,
            Expression::FloatLiteral { span, .. } => *span,
            Expression::BoolLiteral { span, .. } => *span,
            Expression::StringLiteral { span, .. } => *span,
            Expression::ArrayLiteral { span, .. } => *span,
            Expression::TupleLiteral { span, .. } => *span,
            Expression::StructLiteral { span, .. } => *span,
            Expression::CharLiteral { span, .. } => *span,
            Expression::Prefix { span, .. } => *span,
            Expression::Infix { span, .. } => *span,
            Expression::Postfix { span, .. } => *span,
            Expression::Index { span, .. } => *span,
            Expression::Call { span, .. } => *span,
            Expression::Block { span, .. } => *span,
            Expression::Match { span, .. } => *span,
            Expression::Field { span, .. } => *span,
            Expression::MethodCall { span, .. } => *span,
            Expression::Lambda { span, .. } => *span,
            Expression::Range { span, .. } => *span,
            Expression::If { span, .. } => *span,
        }
    }
}
