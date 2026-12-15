use crate::lexer::lexer::Lexer;
use crate::lexer::span::{Span, SpannedToken};
use crate::lexer::token::Token;
use crate::parser::expression::token_precedence;
use crate::parser::types::{Type, TypePath};
use crate::parser::{ParseError, Precedence};

pub const MAX_DEPTH: u32 = 64;

pub struct Parser {
    lexer: Lexer,
    pub current_token: SpannedToken,
    pub peek_token: SpannedToken,
    pub prev_span: Span,
    pub depth: u32,
    pub allowed_struct_literal: bool,
    pub allowed_bare_sections: bool,
    pub paren_depth: u32,
}

impl Parser {
    pub fn new(mut lexer: Lexer) -> Self {
        let curr_spanned_token = lexer.next_token();
        let peek_spanned_token = lexer.next_token();

        Parser {
            lexer,
            current_token: curr_spanned_token,
            peek_token: peek_spanned_token,
            prev_span: Span::default(),
            depth: 0,
            allowed_struct_literal: true,
            allowed_bare_sections: false,
            paren_depth: 0,
        }
    }

    pub fn unexpected(&self, tok: &SpannedToken) -> ParseError {
        if tok.token == Token::Eof {
            ParseError::UnexpectedEof {
                expected: "expression or statement",
                span: tok.span,
            }
        } else {
            ParseError::UnexpectedToken {
                token: tok.token.clone(),
                span: tok.span,
            }
        }
    }

    pub fn parse_type(&mut self) -> Result<Type, ParseError> {
        self.depth += 1;

        if self.depth > MAX_DEPTH {
            self.depth -= 1;
            return Err(ParseError::TooDeep {
                span: self.current_token.span,
            });
        }
        let result = self.parse_type_inner();
        self.depth -= 1;
        result
    }

    fn parse_type_inner(&mut self) -> Result<Type, ParseError> {
        if matches!(self.current_token.token.clone(), Token::SelfType) {
            self.next_token();
            return Ok(Type::SelfTy);
        }

        if matches!(self.current_token.token, Token::LeftParen) {
            let open_paren_tok = self.current_token.token.clone();
            let open_paren_span = self.current_token.span;

            self.next_token();

            let mut types = Vec::new();

            if !matches!(self.current_token.token, Token::RightParen) {
                loop {
                    let label =
                        if let Token::LowerIdent(label) = self.current_token.token.clone()
                            && matches!(self.peek_token.token, Token::Colon) {
                            self.next_token();
                            self.next_token();
                            Some(label)
                        } else {
                            None
                        };

                    types.push((label, self.parse_type()?));
                    if matches!(self.current_token.token, Token::Comma) {
                        self.next_token();
                    } else {
                        break;
                    }
                }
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

            return Ok(Type::Tuple(types));
        }

        if matches!(self.current_token.token, Token::Func) {
            self.next_token();

            let open_paren_tok = self.current_token.token.clone();
            let open_paren_span = self.current_token.span;

            self.expect(
                Token::LeftParen,
                ParseError::InvalidTypeSyntax {
                    desc: "expected '(' after 'func' in function type",
                    span: self.current_token.span,
                },
            )?;

            let mut types = Vec::new();

            if !matches!(self.current_token.token, Token::RightParen) {
                loop {
                    types.push(self.parse_type()?);
                    if matches!(self.current_token.token, Token::Comma) {
                        self.next_token();
                    } else {
                        break;
                    }
                }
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

            let mut ret = None;

            if matches!(self.current_token.token, Token::Arrow) {
                self.next_token();
                ret = Some(Box::new(self.parse_type()?));
            }

            return Ok(Type::Fn { params: types, ret });
        }

        if matches!(self.current_token.token, Token::LeftBracket) {
            let open_bracket_tok = self.current_token.token.clone();
            let open_bracket_span = self.current_token.span;
            self.next_token();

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

            let arr_type = self.parse_type()?;

            return Ok(Type::Array(Box::new(arr_type)));
        }

        self.skip_terminators();

        let first = self.parse_single_type()?;

        if !matches!(self.current_token.token, Token::BitOr) {
            return Ok(first);
        }

        let mut variants = vec![first];

        while matches!(self.current_token.token, Token::BitOr) {
            self.next_token();
            variants.push(self.parse_single_type()?);
        }

        Ok(Type::Union(variants))
    }

    pub fn parse_single_type(&mut self) -> Result<Type, ParseError> {
        self.depth += 1;

        if self.depth > MAX_DEPTH {
            self.depth -= 1;
            return Err(ParseError::TooDeep {
                span: self.current_token.span,
            });
        }
        let result = self.parse_single_type_inner();
        self.depth -= 1;
        result
    }

    fn parse_single_type_inner(&mut self) -> Result<Type, ParseError> {
        match self.current_token.token.clone() {
            Token::UpperIdent(name) => {
                let mut segments = vec![name.clone()];
                self.next_token();

                while self.current_token.token == Token::Dot {
                    self.next_token();

                    match self.current_token.token.clone() {
                        Token::UpperIdent(subname) => segments.push(subname),
                        _ => {
                            return Err(ParseError::ExpectedIdentifier {
                                context: "after '.' in type path",
                                found: self.current_token.token.clone(),
                                span: self.current_token.span,
                            });
                        }
                    }

                    self.next_token();
                }

                if matches!(self.current_token.token, Token::LeftParen) {
                    let open_paren_tok = self.current_token.token.clone();
                    let open_paren_span = self.current_token.span;

                    self.expect(Token::LeftParen, self.unexpected(&self.current_token))?;
                    let param = self.parse_single_type()?;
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

                    Ok(Type::Generic {
                        name: segments.last().unwrap().clone(),
                        param: Box::new(param),
                    })
                } else {
                    Ok(Type::Named(TypePath { segments }))
                }
            }

            _ => Err(ParseError::ExpectedType {
                context: "in type annotation",
                found: self.current_token.token.clone(),
                span: self.current_token.span,
            }),
        }
    }

    pub fn next_token(&mut self) {
        self.prev_span = self.current_token.span;

        self.current_token = std::mem::replace(&mut self.peek_token, self.lexer.next_token());

        if self.paren_depth > 0 {
            while matches!(self.current_token.token, Token::Newline) {
                self.current_token =
                    std::mem::replace(&mut self.peek_token, self.lexer.next_token());
            }

            while matches!(self.peek_token.token, Token::Newline) {
                self.peek_token = self.lexer.next_token();
            }
        }
    }

    pub fn skip_terminators(&mut self) {
        while matches!(self.current_token.token, Token::Newline | Token::Semicolon) {
            self.next_token();
        }
    }

    pub fn peek_precedence(&self) -> Precedence {
        token_precedence(&self.peek_token.token)
    }

    pub fn expect(&mut self, expected: Token, err: ParseError) -> Result<(), ParseError> {
        if std::mem::discriminant(&self.current_token.token) == std::mem::discriminant(&expected) {
            self.next_token();
            Ok(())
        } else {
            Err(err)
        }
    }
}
