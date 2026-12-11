# mcp-migrations

The credential store's SQLite schema as SeaORM migrations, one file per change, named
`mYYYYMMDD_HHMMSS_*`. A shipped migration never changes; a schema change is a new file. The
baseline applies the 0.4.0 schema (`v0_4_0.sql`) with `IF NOT EXISTS`, so a 0.4.0 database
is adopted as it is, with its credentials untouched.

`connect` opens or creates the database file with mode 0600, in WAL mode with foreign keys on,
and runs pending migrations inside one writer transaction.
