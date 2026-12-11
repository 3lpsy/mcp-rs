use mcp_trace_context::{Operation, operation_result};
use sea_orm::sqlx::{
    ConnectOptions, Connection,
    sqlite::{SqliteConnectOptions, SqliteJournalMode, SqlitePoolOptions, SqliteSynchronous},
};
use sea_orm::{DatabaseConnection, DbErr, SqlxSqliteConnector};
use sea_orm_migration::MigratorTrait;
use std::{path::Path, time::Duration};

pub async fn connect(path: &Path) -> Result<DatabaseConnection, DbErr> {
    let memory = path == Path::new(":memory:");
    #[cfg(unix)]
    if !memory {
        use std::os::unix::fs::OpenOptionsExt;
        std::fs::OpenOptions::new()
            .write(true)
            .create(true)
            .truncate(false)
            .mode(0o600)
            .open(path)
            .map_err(|e| DbErr::Custom(format!("Create private credential database: {e}")))?;
    }
    // Under WAL, NORMAL syncs at checkpoints instead of every commit: a power loss can drop the
    // last commits but never corrupts the file, and audit writes stop paying an fsync each.
    let mut options = SqliteConnectOptions::new()
        .foreign_keys(true)
        .synchronous(SqliteSynchronous::Normal)
        .busy_timeout(Duration::from_secs(5))
        .disable_statement_logging();
    options = if memory {
        options.in_memory(true)
    } else {
        let options = options.filename(path).create_if_missing(true);
        ensure_wal(&options).await?;
        options
    };
    let pool = SqlitePoolOptions::new()
        .max_connections(if memory { 1 } else { 4 })
        .min_connections(1)
        .idle_timeout(None)
        .max_lifetime(None)
        .connect_with(options)
        .await
        .map_err(|e| DbErr::Custom(e.to_string()))?;
    let mut db = SqlxSqliteConnector::from_sqlx_sqlite_pool(pool);
    // Every statement on every path: a span under the unit that ran it and the slow warning.
    db.set_metric_callback(|info| mcp_trace_context::database_query(info.elapsed));
    let migrated = async {
        let tx = mcp_orm::begin_write(&db).await?;
        crate::Migrator::up(&tx, None).await?;
        tx.commit().await
    };
    operation_result(Operation::StartupMigrations, migrated).await?;
    Ok(db)
}

/// Switches the file to WAL on one connection, which the pool's connections then inherit.
/// Two connections switching at once take an exclusive lock the busy timeout never waits on.
async fn ensure_wal(options: &SqliteConnectOptions) -> Result<(), DbErr> {
    let failed = |e: sea_orm::sqlx::Error| DbErr::Custom(e.to_string());
    let conn = options
        .clone()
        .journal_mode(SqliteJournalMode::Wal)
        .connect()
        .await
        .map_err(failed)?;
    conn.close().await.map_err(failed)
}
