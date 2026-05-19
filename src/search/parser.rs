use super::ast::*;
use super::tokenizer::{SpannedToken, Token, tokenize};
use super::value::{
    TimeValue, parse_duration, parse_i64, parse_size, parse_time_point, parse_time_range,
};

pub(crate) fn parse_search_query(input: &str, now: u32) -> Result<SearchQuery, SearchError> {
    let tokens = tokenize(input)?;
    Parser {
        tokens,
        index: 0,
        now,
        sort: Vec::new(),
        limit: None,
    }
    .parse_query()
}

struct Parser {
    tokens: Vec<SpannedToken>,
    index: usize,
    now: u32,
    sort: Vec<SortSpec>,
    limit: Option<usize>,
}

impl Parser {
    fn parse_query(mut self) -> Result<SearchQuery, SearchError> {
        let expr = self.parse_or()?;
        if !matches!(self.peek(), Token::End) {
            return Err(SearchError::new(
                "无法解析多余内容",
                self.position(),
                Some("请检查括号或布尔操作符".to_string()),
            ));
        }
        Ok(SearchQuery {
            expr: simplify(expr),
            sort: self.sort,
            limit: self.limit,
        })
    }

    fn parse_or(&mut self) -> Result<Expr, SearchError> {
        let mut exprs = vec![self.parse_and()?];
        while matches!(self.peek(), Token::Or) {
            self.advance();
            exprs.push(self.parse_and()?);
        }
        Ok(if exprs.len() == 1 {
            exprs.remove(0)
        } else {
            Expr::Or(exprs)
        })
    }

    fn parse_and(&mut self) -> Result<Expr, SearchError> {
        let mut exprs = vec![self.parse_unary()?];
        loop {
            if matches!(self.peek(), Token::And) {
                self.advance();
                exprs.push(self.parse_unary()?);
                continue;
            }
            if self.starts_term() {
                exprs.push(self.parse_unary()?);
                continue;
            }
            break;
        }
        Ok(if exprs.len() == 1 {
            exprs.remove(0)
        } else {
            Expr::And(exprs)
        })
    }

    fn parse_unary(&mut self) -> Result<Expr, SearchError> {
        if matches!(self.peek(), Token::Not | Token::Minus) {
            self.advance();
            return Ok(Expr::Not(Box::new(self.parse_unary()?)));
        }
        self.parse_primary()
    }

    fn parse_primary(&mut self) -> Result<Expr, SearchError> {
        match self.peek() {
            Token::LParen => {
                self.advance();
                let expr = self.parse_or()?;
                if !matches!(self.peek(), Token::RParen) {
                    return Err(SearchError::new(
                        "缺少右括号",
                        self.position(),
                        Some("请补上 )".to_string()),
                    ));
                }
                self.advance();
                Ok(expr)
            }
            Token::Ident(value) => {
                let ident = value.clone();
                let position = self.position();
                if is_directive_name(&ident) && matches!(self.peek_n(1), Token::Colon) {
                    self.parse_directive(&ident)?;
                    return Ok(Expr::True);
                }
                self.advance();
                self.parse_ident_primary(ident, position)
            }
            Token::String(value) => {
                let value = value.clone();
                self.advance();
                Ok(Expr::Term(Term::Keyword(value)))
            }
            Token::End | Token::RParen => Ok(Expr::True),
            _ => Err(SearchError::new(
                "缺少搜索条件",
                self.position(),
                Some("可以输入关键词，或 ext:mp4 size>1GB".to_string()),
            )),
        }
    }

    fn parse_ident_primary(&mut self, ident: String, position: usize) -> Result<Expr, SearchError> {
        let Some(field) = field_from_alias(&ident) else {
            if starts_operator(self.peek()) {
                return Err(SearchError::new(
                    format!("未知字段 {ident}"),
                    position,
                    Some(
                        "支持 name/path/ext/size/created/modified/accessed/category/usage"
                            .to_string(),
                    ),
                ));
            }
            return Ok(Expr::Term(Term::Keyword(ident)));
        };

        match self.peek() {
            Token::Colon => {
                self.advance();
                self.parse_colon_term(field, &ident, position)
            }
            Token::Eq | Token::Ne => {
                let op = if matches!(self.peek(), Token::Eq) {
                    MatchOp::Equals
                } else {
                    MatchOp::NotEquals
                };
                let compare_op = if matches!(self.peek(), Token::Eq) {
                    CompareOp::Eq
                } else {
                    CompareOp::Ne
                };
                self.advance();
                let (value, value_pos) = self.parse_value_text()?;
                if is_numeric_field(field) {
                    Ok(Expr::Term(Term::Compare {
                        field,
                        op: compare_op,
                        value: self.coerce_value(field, &value, value_pos)?,
                    }))
                } else {
                    Ok(Expr::Term(Term::Field {
                        field,
                        op,
                        value: self.coerce_value(field, &value, value_pos)?,
                    }))
                }
            }
            Token::Gt | Token::Gte | Token::Lt | Token::Lte => {
                let op = match self.peek() {
                    Token::Gt => CompareOp::Gt,
                    Token::Gte => CompareOp::Gte,
                    Token::Lt => CompareOp::Lt,
                    Token::Lte => CompareOp::Lte,
                    _ => unreachable!(),
                };
                self.advance();
                let (value, value_pos) = self.parse_value_text()?;
                if !is_numeric_field(field) {
                    return Err(SearchError::new(
                        format!("{ident} 不支持大小比较"),
                        position,
                        Some(
                            "比较操作用于 size/created/modified/accessed/depth/confidence"
                                .to_string(),
                        ),
                    ));
                }
                Ok(Expr::Term(Term::Compare {
                    field,
                    op,
                    value: self.coerce_value(field, &value, value_pos)?,
                }))
            }
            Token::Tilde => Err(SearchError::new(
                "暂不支持 fuzzy 搜索",
                self.position(),
                Some("第一版请使用 name:report 或 path:Downloads".to_string()),
            )),
            _ => Ok(Expr::Term(Term::Keyword(ident))),
        }
    }

    fn parse_colon_term(
        &mut self,
        field: Field,
        original_name: &str,
        _position: usize,
    ) -> Result<Expr, SearchError> {
        if field == Field::Metadata && original_name.eq_ignore_ascii_case("is") {
            let (value, value_pos) = self.parse_value_text()?;
            return Ok(Expr::Term(Term::Is(is_flag_from_value(&value, value_pos)?)));
        }

        if field == Field::Metadata && original_name.eq_ignore_ascii_case("metadata") {
            let (value, value_pos) = self.parse_value_text()?;
            return Ok(Expr::Term(Term::Field {
                field,
                op: MatchOp::Equals,
                value: Value::Bool(parse_bool(&value, value_pos)?),
            }));
        }

        if matches!(self.peek(), Token::Range) {
            self.advance();
            let end = if self.value_can_start() {
                let (value, pos) = self.parse_value_text()?;
                Some(self.coerce_value(field, &value, pos)?)
            } else {
                None
            };
            return Ok(Expr::Term(Term::Range {
                field,
                start: None,
                end,
            }));
        }

        if matches!(self.peek(), Token::LParen) {
            let values = self.parse_list_values()?;
            return Ok(Expr::Term(Term::Field {
                field,
                op: MatchOp::Equals,
                value: Value::StringList(values),
            }));
        }

        let (value, value_pos) = self.parse_function_or_value_text()?;
        if matches!(self.peek(), Token::Range) {
            self.advance();
            let start = Some(self.coerce_value(field, &value, value_pos)?);
            let end = if self.value_can_start() {
                let (value, pos) = self.parse_value_text()?;
                Some(self.coerce_value(field, &value, pos)?)
            } else {
                None
            };
            return Ok(Expr::Term(Term::Range { field, start, end }));
        }

        if is_time_field(field) {
            if let Some(term) = self.time_function_term(field, &value, value_pos)? {
                return Ok(Expr::Term(term));
            }
            match parse_time_range(&value, self.now, value_pos)? {
                TimeValue::Point(point) => Ok(Expr::Term(Term::Compare {
                    field,
                    op: CompareOp::Eq,
                    value: Value::Timestamp(point),
                })),
                TimeValue::Range { start, end } => Ok(Expr::Term(Term::Range {
                    field,
                    start: start.map(Value::Timestamp),
                    end: end.map(Value::Timestamp),
                })),
            }
        } else {
            Ok(Expr::Term(Term::Field {
                field,
                op: MatchOp::Contains,
                value: self.coerce_value(field, &value, value_pos)?,
            }))
        }
    }

    fn parse_directive(&mut self, name: &str) -> Result<(), SearchError> {
        let position = self.position();
        self.advance();
        self.expect_colon()?;
        match name.to_ascii_lowercase().as_str() {
            "sort" => {
                let (field, field_pos) = self.parse_value_text()?;
                let sort_field = sort_field_from_name(&field).ok_or_else(|| {
                    SearchError::new(
                        format!("不支持的排序字段 {field}"),
                        field_pos,
                        Some("支持 sort:size desc、sort:modified desc、sort:name asc".to_string()),
                    )
                })?;
                let order = if let Token::Ident(order) = self.peek() {
                    if order.eq_ignore_ascii_case("asc") || order.eq_ignore_ascii_case("desc") {
                        let parsed = if order.eq_ignore_ascii_case("asc") {
                            SortOrder::Asc
                        } else {
                            SortOrder::Desc
                        };
                        self.advance();
                        parsed
                    } else {
                        default_sort_order(sort_field)
                    }
                } else {
                    default_sort_order(sort_field)
                };
                self.sort.push(SortSpec {
                    field: sort_field,
                    order,
                });
                Ok(())
            }
            "limit" => {
                let (value, value_pos) = self.parse_value_text()?;
                let parsed = parse_i64(&value, value_pos)?;
                if parsed < 0 {
                    return Err(SearchError::new(
                        "limit 不能为负数",
                        value_pos,
                        Some("例如 limit:100".to_string()),
                    ));
                }
                self.limit = Some(parsed as usize);
                Ok(())
            }
            _ => Err(SearchError::new("未知指令", position, None)),
        }
    }

    fn parse_function_or_value_text(&mut self) -> Result<(String, usize), SearchError> {
        let (value, position) = self.parse_value_text()?;
        if matches!(self.peek(), Token::LParen) {
            self.advance();
            let (arg, _) = self.parse_value_text()?;
            if !matches!(self.peek(), Token::RParen) {
                return Err(SearchError::new(
                    "函数缺少右括号",
                    self.position(),
                    Some("例如 modified:within(7d)".to_string()),
                ));
            }
            self.advance();
            return Ok((format!("{value}({arg})"), position));
        }
        Ok((value, position))
    }

    fn parse_value_text(&mut self) -> Result<(String, usize), SearchError> {
        let position = self.position();
        match self.peek() {
            Token::Ident(value) | Token::String(value) => {
                let value = value.clone();
                self.advance();
                Ok((value, position))
            }
            _ => Err(SearchError::new(
                "缺少值",
                position,
                Some("例如 size>100MB 或 name:report".to_string()),
            )),
        }
    }

    fn parse_list_values(&mut self) -> Result<Vec<String>, SearchError> {
        self.advance();
        let mut values = Vec::new();
        while !matches!(self.peek(), Token::RParen | Token::End) {
            if matches!(self.peek(), Token::Comma) {
                self.advance();
                continue;
            }
            let (value, _) = self.parse_value_text()?;
            values.push(value);
        }
        if !matches!(self.peek(), Token::RParen) {
            return Err(SearchError::new(
                "列表缺少右括号",
                self.position(),
                Some("例如 ext:(jpg png webp)".to_string()),
            ));
        }
        self.advance();
        Ok(values)
    }

    fn time_function_term(
        &self,
        field: Field,
        value: &str,
        position: usize,
    ) -> Result<Option<Term>, SearchError> {
        let lower = value.to_ascii_lowercase();
        if let Some(arg) = lower
            .strip_prefix("within(")
            .and_then(|v| v.strip_suffix(')'))
        {
            let seconds = parse_duration(arg, position)?;
            let start = self.now.saturating_sub(seconds);
            return Ok(Some(Term::Range {
                field,
                start: Some(Value::Timestamp(start)),
                end: Some(Value::Timestamp(self.now)),
            }));
        }
        if let Some(arg) = lower
            .strip_prefix("older_than(")
            .and_then(|v| v.strip_suffix(')'))
        {
            let seconds = parse_duration(arg, position)?;
            return Ok(Some(Term::Compare {
                field,
                op: CompareOp::Lt,
                value: Value::Timestamp(self.now.saturating_sub(seconds)),
            }));
        }
        Ok(None)
    }

    fn coerce_value(
        &self,
        field: Field,
        value: &str,
        position: usize,
    ) -> Result<Value, SearchError> {
        match field {
            Field::Size => Ok(Value::SizeBytes(parse_size(value, position)?)),
            Field::Created | Field::Modified | Field::Accessed => Ok(Value::Timestamp(
                parse_time_point(value, self.now, position)?,
            )),
            Field::Depth | Field::FileId | Field::Confidence => {
                Ok(Value::Number(parse_i64(value, position)?))
            }
            Field::Hidden
            | Field::System
            | Field::Readonly
            | Field::Directory
            | Field::Metadata => Ok(Value::Bool(parse_bool(value, position)?)),
            _ => {
                if value.contains('*') || value.contains('?') {
                    return Err(SearchError::new(
                        "暂不支持通配符搜索",
                        position,
                        Some("第一版请使用普通包含匹配，例如 name:report".to_string()),
                    ));
                }
                if value.starts_with('/') && value.ends_with('/') && value.len() >= 2 {
                    return Err(SearchError::new(
                        "暂不支持正则搜索",
                        position,
                        Some("第一版请使用普通包含匹配，例如 path:Downloads".to_string()),
                    ));
                }
                Ok(Value::Text(value.to_string()))
            }
        }
    }

    fn expect_colon(&mut self) -> Result<(), SearchError> {
        if matches!(self.peek(), Token::Colon) {
            self.advance();
            Ok(())
        } else {
            Err(SearchError::new(
                "缺少冒号",
                self.position(),
                Some("例如 sort:size desc 或 limit:100".to_string()),
            ))
        }
    }

    fn starts_term(&self) -> bool {
        matches!(
            self.peek(),
            Token::Ident(_) | Token::String(_) | Token::LParen | Token::Not | Token::Minus
        )
    }

    fn value_can_start(&self) -> bool {
        matches!(self.peek(), Token::Ident(_) | Token::String(_))
    }

    fn peek(&self) -> &Token {
        &self.tokens[self.index].kind
    }

    fn peek_n(&self, offset: usize) -> &Token {
        self.tokens
            .get(self.index + offset)
            .map(|token| &token.kind)
            .unwrap_or(&Token::End)
    }

    fn position(&self) -> usize {
        self.tokens
            .get(self.index)
            .map(|token| token.position)
            .unwrap_or_default()
    }

    fn advance(&mut self) {
        self.index = (self.index + 1).min(self.tokens.len().saturating_sub(1));
    }
}

fn simplify(expr: Expr) -> Expr {
    match expr {
        Expr::And(items) => {
            let mut simplified = items
                .into_iter()
                .map(simplify)
                .filter(|expr| !matches!(expr, Expr::True))
                .collect::<Vec<_>>();
            if simplified.is_empty() {
                Expr::True
            } else if simplified.len() == 1 {
                simplified.remove(0)
            } else {
                Expr::And(simplified)
            }
        }
        Expr::Or(items) => Expr::Or(items.into_iter().map(simplify).collect()),
        Expr::Not(expr) => Expr::Not(Box::new(simplify(*expr))),
        other => other,
    }
}

fn starts_operator(token: &Token) -> bool {
    matches!(
        token,
        Token::Colon | Token::Eq | Token::Ne | Token::Gt | Token::Gte | Token::Lt | Token::Lte
    )
}

fn is_directive_name(name: &str) -> bool {
    matches!(name.to_ascii_lowercase().as_str(), "sort" | "limit")
}

fn field_from_alias(name: &str) -> Option<Field> {
    match name.to_ascii_lowercase().as_str() {
        "name" | "n" => Some(Field::Name),
        "path" | "p" => Some(Field::Path),
        "ext" | "extension" => Some(Field::Extension),
        "drive" => Some(Field::Drive),
        "size" | "s" => Some(Field::Size),
        "depth" => Some(Field::Depth),
        "id" | "file_id" => Some(Field::FileId),
        "created" | "ctime" => Some(Field::Created),
        "modified" | "mtime" => Some(Field::Modified),
        "accessed" | "atime" => Some(Field::Accessed),
        "category" | "cat" => Some(Field::Category),
        "type" => Some(Field::Group),
        "group" => Some(Field::Group),
        "family" => Some(Field::Family),
        "usage" => Some(Field::Usage),
        "confidence" => Some(Field::Confidence),
        "hidden" => Some(Field::Hidden),
        "system" => Some(Field::System),
        "readonly" => Some(Field::Readonly),
        "dir" | "directory" => Some(Field::Directory),
        "metadata" | "is" => Some(Field::Metadata),
        _ => None,
    }
}

fn is_numeric_field(field: Field) -> bool {
    matches!(
        field,
        Field::Size
            | Field::Depth
            | Field::FileId
            | Field::Created
            | Field::Modified
            | Field::Accessed
            | Field::Confidence
    )
}

fn is_time_field(field: Field) -> bool {
    matches!(field, Field::Created | Field::Modified | Field::Accessed)
}

fn is_flag_from_value(value: &str, position: usize) -> Result<IsFlag, SearchError> {
    match value.to_ascii_lowercase().as_str() {
        "file" => Ok(IsFlag::File),
        "dir" | "directory" => Ok(IsFlag::Dir),
        "hidden" => Ok(IsFlag::Hidden),
        "system" => Ok(IsFlag::System),
        "readonly" => Ok(IsFlag::Readonly),
        "metadata" => Ok(IsFlag::Metadata),
        "unknown" => Ok(IsFlag::Unknown),
        "noext" | "no-extension" => Ok(IsFlag::NoExt),
        "empty" => Ok(IsFlag::Empty),
        "large" => Ok(IsFlag::Large),
        "huge" => Ok(IsFlag::Huge),
        "cleanable" => Ok(IsFlag::Cleanable),
        _ => Err(SearchError::new(
            format!("未知 is 标记 {value}"),
            position,
            Some("支持 is:file/is:dir/is:hidden/is:large/is:cleanable".to_string()),
        )),
    }
}

fn parse_bool(value: &str, position: usize) -> Result<bool, SearchError> {
    match value.to_ascii_lowercase().as_str() {
        "true" | "yes" | "1" => Ok(true),
        "false" | "no" | "0" => Ok(false),
        _ => Err(SearchError::new(
            format!("无效布尔值 {value}"),
            position,
            Some("请使用 true 或 false".to_string()),
        )),
    }
}

fn sort_field_from_name(name: &str) -> Option<SortField> {
    match name.to_ascii_lowercase().as_str() {
        "name" => Some(SortField::Name),
        "path" => Some(SortField::Path),
        "size" => Some(SortField::Size),
        "created" | "ctime" => Some(SortField::Created),
        "modified" | "mtime" => Some(SortField::Modified),
        "accessed" | "atime" => Some(SortField::Accessed),
        "extension" | "ext" => Some(SortField::Extension),
        "category" | "cat" => Some(SortField::Category),
        "usage" => Some(SortField::Usage),
        "depth" => Some(SortField::Depth),
        "score" => Some(SortField::Score),
        _ => None,
    }
}

fn default_sort_order(field: SortField) -> SortOrder {
    match field {
        SortField::Name
        | SortField::Path
        | SortField::Extension
        | SortField::Category
        | SortField::Usage => SortOrder::Asc,
        _ => SortOrder::Desc,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const NOW: u32 = 1_735_689_600; // 2025-01-01 00:00:00 UTC-ish

    #[test]
    fn parses_keyword() {
        let query = parse_search_query("report", NOW).unwrap();
        assert_eq!(query.expr, Expr::Term(Term::Keyword("report".to_string())));
    }

    #[test]
    fn parses_boolean_comparison_and_not() {
        let query =
            parse_search_query("(ext:mp4 OR ext:mkv) size>500MB NOT path:Temp", NOW).unwrap();

        assert!(matches!(query.expr, Expr::And(_)));
    }

    #[test]
    fn parses_full_width_colon_field_query() {
        let query = parse_search_query("ext：exe", NOW).unwrap();

        assert_eq!(
            query.expr,
            Expr::Term(Term::Field {
                field: Field::Extension,
                op: MatchOp::Contains,
                value: Value::Text("exe".to_string())
            })
        );
    }

    #[test]
    fn parses_size_range() {
        let query = parse_search_query("size:100MB..1GB", NOW).unwrap();

        assert!(matches!(
            query.expr,
            Expr::Term(Term::Range {
                field: Field::Size,
                ..
            })
        ));
    }

    #[test]
    fn parses_time_within() {
        let query = parse_search_query("modified:within(7d)", NOW).unwrap();

        assert!(matches!(
            query.expr,
            Expr::Term(Term::Range {
                field: Field::Modified,
                ..
            })
        ));
    }

    #[test]
    fn parses_sort_and_limit() {
        let query = parse_search_query("sort:size desc limit:100", NOW).unwrap();

        assert_eq!(
            query.sort,
            vec![SortSpec {
                field: SortField::Size,
                order: SortOrder::Desc
            }]
        );
        assert_eq!(query.limit, Some(100));
        assert_eq!(query.expr, Expr::True);
    }

    #[test]
    fn malformed_comparison_reports_position() {
        let err = parse_search_query("size>", NOW).unwrap_err();

        assert!(err.position > 0);
        assert!(err.hint.is_some());
    }

    #[test]
    fn unclosed_quote_reports_hint() {
        let err = parse_search_query("name:\"report", NOW).unwrap_err();

        assert!(err.message.contains("引号"));
        assert!(err.hint.is_some());
    }
}
