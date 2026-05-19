use std::fmt;

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct SearchQuery {
    pub(crate) expr: Expr,
    pub(crate) sort: Vec<SortSpec>,
    pub(crate) limit: Option<usize>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Expr {
    True,
    Term(Term),
    Not(Box<Expr>),
    And(Vec<Expr>),
    Or(Vec<Expr>),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Term {
    Keyword(String),
    Field {
        field: Field,
        op: MatchOp,
        value: Value,
    },
    Compare {
        field: Field,
        op: CompareOp,
        value: Value,
    },
    Range {
        field: Field,
        start: Option<Value>,
        end: Option<Value>,
    },
    Is(IsFlag),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub(crate) enum Field {
    Name,
    Path,
    Extension,
    Drive,
    Size,
    Depth,
    FileId,
    Created,
    Modified,
    Accessed,
    Category,
    Group,
    Family,
    Usage,
    Confidence,
    Hidden,
    System,
    Readonly,
    Directory,
    Metadata,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum MatchOp {
    Contains,
    Equals,
    NotEquals,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum CompareOp {
    Eq,
    Ne,
    Gt,
    Gte,
    Lt,
    Lte,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Value {
    Text(String),
    StringList(Vec<String>),
    Number(i64),
    SizeBytes(u64),
    Timestamp(u32),
    Bool(bool),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub(crate) enum IsFlag {
    File,
    Dir,
    Hidden,
    System,
    Readonly,
    Metadata,
    Unknown,
    NoExt,
    Empty,
    Large,
    Huge,
    Cleanable,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct SortSpec {
    pub(crate) field: SortField,
    pub(crate) order: SortOrder,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum SortOrder {
    Asc,
    Desc,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum SortField {
    Name,
    Path,
    Size,
    Created,
    Modified,
    Accessed,
    Extension,
    Category,
    Usage,
    Depth,
    Score,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct SearchError {
    pub(crate) message: String,
    pub(crate) position: usize,
    pub(crate) hint: Option<String>,
}

impl SearchError {
    pub(crate) fn new(message: impl Into<String>, position: usize, hint: Option<String>) -> Self {
        Self {
            message: message.into(),
            position,
            hint,
        }
    }
}

impl fmt::Display for SearchError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match &self.hint {
            Some(hint) => write!(f, "{} (位置 {})，{}", self.message, self.position, hint),
            None => write!(f, "{} (位置 {})", self.message, self.position),
        }
    }
}

impl std::error::Error for SearchError {}
