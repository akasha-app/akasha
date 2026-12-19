use rusqlite::ToSql;
use rusqlite::types::{Assign, FromSql, FromSqlResult, ValueRef};

/// Text that need not be valid UTF-8: note contents and file names.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct RawText(pub Vec<u8>);

impl ToSql for RawText {
    fn to_sql(&self, target: Assign) -> rusqlite::Result<()> {
        ValueRef::Text(&self.0).to_sql(target)
    }
}

impl FromSql for RawText {
    fn column_result(value: ValueRef) -> FromSqlResult<Self> {
        Ok(Self(value.as_bytes()?.to_vec()))
    }
}
