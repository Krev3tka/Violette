#[cfg(test)]
#[allow(clippy::approx_constant)]
mod lexing_tests {
    use crate::lexer::error::LexError;
    use crate::lexer::lexer::Lexer;
    use crate::lexer::token::Token;
    use pretty_assertions::assert_eq;

    fn lex(input: &str) -> Vec<Token> {
        let mut lexer = Lexer::new(input);
        let mut res = Vec::new();

        loop {
            let spanned_token = lexer.next_token();
            res.push(spanned_token.token.clone());

            if spanned_token.token == Token::Eof {
                break;
            }

            assert_ne!(
                spanned_token.token,
                Token::Illegal(LexError::UnexpectedChar('a'))
            );
        }

        res
    }

    pub fn assert_tokens(input: &str, expected: Vec<Token>) {
        let actual = lex(input);

        for (i, (a, e)) in actual.iter().zip(expected.iter()).enumerate() {
            assert_eq!(a, e, "Token #{i} mismatch : got {a:?}, expected {e:?}");
        }

        assert_eq!(
            actual.len(),
            expected.len(),
            "token count mismatch: got {}, expected {}",
            actual.len(),
            expected.len()
        );
    }

    #[test]
    fn vio_let_te() {
        let input = "let x = 42.5_f64
        let y = 100_u32
        let z = 3.14_f32
        ";

        assert_tokens(
            input,
            vec![
                Token::Let,
                Token::LowerIdent("x".to_string()),
                Token::Assign,
                Token::Float64(42.5),
                Token::Newline,
                Token::Let,
                Token::LowerIdent("y".to_string()),
                Token::Assign,
                Token::Uint32(100),
                Token::Newline,
                Token::Let,
                Token::LowerIdent("z".to_string()),
                Token::Assign,
                Token::Float32(3.14),
                Token::Newline,
                Token::Eof,
            ],
        )
    }

    #[test]
    fn func_fetch_user() {
        let input =
            "func fetchUser(id: Int) [Win(User) | Fail(String)] {} // it's fetchUser function";

        assert_tokens(
            input,
            vec![
                Token::Func,
                Token::LowerIdent("fetchUser".to_string()),
                Token::LeftParen,
                Token::LowerIdent("id".to_string()),
                Token::Colon,
                Token::UpperIdent("Int".to_string()),
                Token::RightParen,
                Token::LeftBracket,
                Token::UpperIdent("Win".to_string()),
                Token::LeftParen,
                Token::UpperIdent("User".to_string()),
                Token::RightParen,
                Token::BitOr,
                Token::UpperIdent("Fail".to_string()),
                Token::LeftParen,
                Token::UpperIdent("String".to_string()),
                Token::RightParen,
                Token::RightBracket,
                Token::LeftBrace,
                Token::RightBrace,
                Token::Eof,
            ],
        )
    }

    #[test]
    fn bit_operations() {
        let input = "let a = 0b01101 | 0xAF & ~0o75
        if cond1 && cond2 || !cond3 {
            let res = 0x01
        } else {
            let res = 0x00
        }";

        assert_tokens(
            input,
            vec![
                Token::Let,
                Token::LowerIdent("a".to_string()),
                Token::Assign,
                Token::Int(13),
                Token::BitOr,
                Token::Int(175),
                Token::BitAnd,
                Token::BitNot,
                Token::Int(61),
                Token::Newline,
                Token::If,
                Token::LowerIdent("cond1".to_string()),
                Token::LogicAnd,
                Token::LowerIdent("cond2".to_string()),
                Token::LogicOr,
                Token::LogicNot,
                Token::LowerIdent("cond3".to_string()),
                Token::LeftBrace,
                Token::Newline,
                Token::Let,
                Token::LowerIdent("res".to_string()),
                Token::Assign,
                Token::Int(1),
                Token::Newline,
                Token::RightBrace,
                Token::Else,
                Token::LeftBrace,
                Token::Newline,
                Token::Let,
                Token::LowerIdent("res".to_string()),
                Token::Assign,
                Token::Int(0),
                Token::Newline,
                Token::RightBrace,
                Token::Eof,
            ],
        )
    }

    #[test]
    fn mixer() {
        let input = "let a=5+10+0xFA0_3E2&~0o10";

        assert_tokens(
            input,
            vec![
                Token::Let,
                Token::LowerIdent("a".to_string()),
                Token::Assign,
                Token::Int(5),
                Token::Add,
                Token::Int(10),
                Token::Add,
                Token::Int(16384994),
                Token::BitAnd,
                Token::BitNot,
                Token::Int(8),
                Token::Eof,
            ],
        )
    }

    #[test]
    fn string_literal_reading() {
        let input = "
        f(\"x\")";

        assert_eq!(
            lex(input),
            vec![
                Token::Newline,
                Token::LowerIdent("f".to_string()),
                Token::LeftParen,
                Token::String("x".to_string()),
                Token::RightParen,
                Token::Eof
            ]
        )
    }

    #[test]
    fn lambda_params_check() {
        let input = "
        let lambda1 = λx -> x * x
        let lambdaManyParams = \\x, y, z -> x + y * z";

        assert_tokens(
            input,
            vec![
                Token::Newline,
                Token::Let,
                Token::LowerIdent("lambda1".to_string()),
                Token::Assign,
                Token::Lambda,
                Token::LowerIdent("x".to_string()),
                Token::Arrow,
                Token::LowerIdent("x".to_string()),
                Token::Multiply,
                Token::LowerIdent("x".to_string()),
                Token::Newline,
                Token::Let,
                Token::LowerIdent("lambdaManyParams".to_string()),
                Token::Assign,
                Token::BackSlash,
                Token::LowerIdent("x".to_string()),
                Token::Comma,
                Token::LowerIdent("y".to_string()),
                Token::Comma,
                Token::LowerIdent("z".to_string()),
                Token::Arrow,
                Token::LowerIdent("x".to_string()),
                Token::Add,
                Token::LowerIdent("y".to_string()),
                Token::Multiply,
                Token::LowerIdent("z".to_string()),
                Token::Eof,
            ],
        )
    }

    #[test]
    fn final_test() {
        let input = "
        /*
        literally Violette Language test i swear
        /* comments nesting /* and one more */ looks like it's done */
        */

        let hexVal = 0x1A_2B
        let s = \"String with // commentaries /* mustn't */ break\"

        let broken_expr = 5/*yeah*/+/*numbers*/10

        let i = 42
        i++
        i--
        ";

        assert_tokens(
            input,
            vec![
                Token::Newline,
                Token::Newline,
                Token::Let,
                Token::LowerIdent("hexVal".to_string()),
                Token::Assign,
                Token::Int(6699),
                Token::Newline,
                Token::Let,
                Token::LowerIdent("s".to_string()),
                Token::Assign,
                Token::String("String with // commentaries /* mustn't */ break".to_string()),
                Token::Newline,
                Token::Let,
                Token::LowerIdent("broken_expr".to_string()),
                Token::Assign,
                Token::Int(5),
                Token::Add,
                Token::Int(10),
                Token::Newline,
                Token::Let,
                Token::LowerIdent("i".to_string()),
                Token::Assign,
                Token::Int(42),
                Token::Newline,
                Token::LowerIdent("i".to_string()),
                Token::Increment,
                Token::Newline,
                Token::LowerIdent("i".to_string()),
                Token::Decrement,
                Token::Newline,
                Token::Eof,
            ],
        )
    }
}
