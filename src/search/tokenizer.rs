use super::ast::SearchError;

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct SpannedToken {
    pub(crate) kind: Token,
    pub(crate) position: usize,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Token {
    Ident(String),
    String(String),
    Colon,
    Eq,
    Ne,
    Gt,
    Gte,
    Lt,
    Lte,
    Tilde,
    Range,
    LParen,
    RParen,
    Comma,
    And,
    Or,
    Not,
    Minus,
    End,
}

pub(crate) fn tokenize(input: &str) -> Result<Vec<SpannedToken>, SearchError> {
    let bytes = input.as_bytes();
    let mut tokens = Vec::new();
    let mut i = 0;

    while i < bytes.len() {
        let ch = input[i..]
            .chars()
            .next()
            .expect("tokenizer index should stay on a UTF-8 boundary");
        let ch_len = ch.len_utf8();
        if ch.is_whitespace() {
            i += ch_len;
            continue;
        }

        let position = i;
        match ch {
            '"' => {
                let (value, next) = read_quoted(input, i)?;
                tokens.push(SpannedToken {
                    kind: Token::String(value),
                    position,
                });
                i = next;
            }
            ':' | '：' => {
                tokens.push(simple(Token::Colon, position));
                i += ch_len;
            }
            '=' => {
                tokens.push(simple(Token::Eq, position));
                i += 1;
            }
            '!' if bytes.get(i + 1) == Some(&b'=') => {
                tokens.push(simple(Token::Ne, position));
                i += 2;
            }
            '>' if bytes.get(i + 1) == Some(&b'=') => {
                tokens.push(simple(Token::Gte, position));
                i += 2;
            }
            '>' => {
                tokens.push(simple(Token::Gt, position));
                i += 1;
            }
            '<' if bytes.get(i + 1) == Some(&b'=') => {
                tokens.push(simple(Token::Lte, position));
                i += 2;
            }
            '<' => {
                tokens.push(simple(Token::Lt, position));
                i += 1;
            }
            '~' => {
                tokens.push(simple(Token::Tilde, position));
                i += 1;
            }
            '.' if bytes.get(i + 1) == Some(&b'.') => {
                tokens.push(simple(Token::Range, position));
                i += 2;
            }
            '(' => {
                tokens.push(simple(Token::LParen, position));
                i += 1;
            }
            ')' => {
                tokens.push(simple(Token::RParen, position));
                i += 1;
            }
            ',' => {
                tokens.push(simple(Token::Comma, position));
                i += 1;
            }
            '-' => {
                tokens.push(simple(Token::Minus, position));
                i += 1;
            }
            _ => {
                let (ident, next) = read_ident(input, i);
                if ident.is_empty() {
                    return Err(SearchError::new(
                        format!("无法识别字符 {ch}"),
                        position,
                        Some("请检查搜索语法".to_string()),
                    ));
                }
                tokens.push(SpannedToken {
                    kind: keyword_token(ident),
                    position,
                });
                i = next;
            }
        }
    }

    tokens.push(SpannedToken {
        kind: Token::End,
        position: input.len(),
    });
    Ok(tokens)
}

fn simple(kind: Token, position: usize) -> SpannedToken {
    SpannedToken { kind, position }
}

fn read_quoted(input: &str, start: usize) -> Result<(String, usize), SearchError> {
    let mut out = String::new();
    let mut escaped = false;

    for (offset, ch) in input[start + 1..].char_indices() {
        let next = start + 1 + offset + ch.len_utf8();
        if escaped {
            out.push(match ch {
                '"' => '"',
                '\\' => '\\',
                ':' => ':',
                '(' => '(',
                ')' => ')',
                other => other,
            });
            escaped = false;
            continue;
        }

        match ch {
            '\\' => escaped = true,
            '"' => return Ok((out, next)),
            other => out.push(other),
        }
    }

    Err(SearchError::new(
        "字符串缺少结束引号",
        start,
        Some("请补上双引号，例如 name:\"Project Report\"".to_string()),
    ))
}

fn read_ident(input: &str, start: usize) -> (String, usize) {
    let mut end = start;
    for (offset, ch) in input[start..].char_indices() {
        let idx = start + offset;
        if ch.is_whitespace()
            || matches!(
                ch,
                ':' | '：' | '=' | '!' | '>' | '<' | '~' | '(' | ')' | ',' | '"'
            )
            || (ch == '.' && input.as_bytes().get(idx + 1) == Some(&b'.'))
        {
            break;
        }
        end = idx + ch.len_utf8();
    }
    (input[start..end].to_string(), end)
}

fn keyword_token(value: String) -> Token {
    match value.to_ascii_uppercase().as_str() {
        "AND" => Token::And,
        "OR" => Token::Or,
        "NOT" => Token::Not,
        _ => Token::Ident(value),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tokenizes_comparison_without_spaces() {
        let tokens = tokenize("size>=100MB").unwrap();

        assert_eq!(
            tokens
                .iter()
                .map(|token| token.kind.clone())
                .collect::<Vec<_>>(),
            vec![
                Token::Ident("size".to_string()),
                Token::Gte,
                Token::Ident("100MB".to_string()),
                Token::End
            ]
        );
    }

    #[test]
    fn tokenizes_boolean_and_quotes() {
        let tokens = tokenize(r#"name:"Project Report" OR -path:Temp"#).unwrap();

        assert!(tokens.iter().any(|token| matches!(token.kind, Token::Or)));
        assert!(
            tokens
                .iter()
                .any(|token| matches!(token.kind, Token::Minus))
        );
        assert!(tokens.iter().any(|token| {
            matches!(&token.kind, Token::String(value) if value == "Project Report")
        }));
    }

    #[test]
    fn tokenizes_full_width_colon_as_field_separator() {
        let tokens = tokenize("ext：exe").unwrap();

        assert_eq!(
            tokens
                .iter()
                .map(|token| token.kind.clone())
                .collect::<Vec<_>>(),
            vec![
                Token::Ident("ext".to_string()),
                Token::Colon,
                Token::Ident("exe".to_string()),
                Token::End
            ]
        );
    }
}
