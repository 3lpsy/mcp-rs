use std::ops::ControlFlow;

use mcp_backend_shared::errors::tool_invalid;
use rmcp::ErrorData;
use sqlparser::{
    ast::{Query, SetExpr, Statement, Visit, Visitor},
    dialect::PostgreSqlDialect,
    parser::Parser,
};

// Match the upstream SQL grammar without exposing its generic statement executor.
pub fn ensure_read_query(sql: &str) -> Result<(), ErrorData> {
    crate::validate::text(sql, "sql", 128 * 1024)?;
    let statements = Parser::parse_sql(&PostgreSqlDialect {}, sql)
        .map_err(|_| tool_invalid("invalid PostgreSQL query syntax"))?;
    if statements.len() != 1 || statements[0].visit(&mut ReadOnly).is_break() {
        return Err(tool_invalid(
            "SQL must contain one read-only query; mutations, INTO and locking are forbidden",
        ));
    }
    Ok(())
}

struct ReadOnly;

impl Visitor for ReadOnly {
    type Break = ();

    fn pre_visit_statement(&mut self, statement: &Statement) -> ControlFlow<()> {
        match statement {
            Statement::Query(_) | Statement::Explain { .. } => ControlFlow::Continue(()),
            _ => ControlFlow::Break(()),
        }
    }

    fn pre_visit_query(&mut self, query: &Query) -> ControlFlow<()> {
        if !query.locks.is_empty() || !is_read_body(&query.body) {
            ControlFlow::Break(())
        } else {
            ControlFlow::Continue(())
        }
    }
}

fn is_read_body(body: &SetExpr) -> bool {
    match body {
        SetExpr::Select(select) => select.into.is_none(),
        SetExpr::Query(_) | SetExpr::Values(_) | SetExpr::Table(_) => true,
        SetExpr::SetOperation { left, right, .. } => is_read_body(left) && is_read_body(right),
        _ => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn accepts_advanced_reads_and_unbounded_historical_ranges() {
        for sql in [
            "WITH x AS (SELECT * FROM pods) SELECT count(*) FROM x",
            "SELECT p.*, row_number() OVER (PARTITION BY app ORDER BY _timestamp) FROM pods p JOIN access a ON p.app=a.service",
            "SELECT 'DELETE; DROP TABLE x' AS text, count(*) FROM \"_rumdata\" GROUP BY text",
            "SELECT * FROM logs UNION ALL SELECT * FROM archive",
            "EXPLAIN SELECT count(*) FROM audit",
            "VALUES (1), (2)",
        ] {
            assert!(ensure_read_query(sql).is_ok(), "{sql}");
        }
    }

    #[test]
    fn rejects_nested_and_multi_statement_writes() {
        for sql in [
            "DELETE FROM pods",
            "DROP TABLE pods",
            "CREATE TABLE p(x int)",
            "COPY (SELECT * FROM pods) TO '/tmp/leak'",
            "SELECT * INTO stolen FROM pods",
            "WITH x AS (DELETE FROM pods RETURNING *) SELECT * FROM x",
            "SELECT * FROM (SELECT * INTO stolen FROM pods) x",
            "SELECT * FROM pods FOR UPDATE",
            "SELECT 1; DROP TABLE pods",
            "EXPLAIN DELETE FROM pods",
            "EXPLAIN ANALYZE INSERT INTO pods VALUES (1)",
        ] {
            assert!(ensure_read_query(sql).is_err(), "{sql}");
        }
    }
}
