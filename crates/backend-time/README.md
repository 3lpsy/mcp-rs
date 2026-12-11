# time

Use `get_current_time` for the current time in an IANA zone. Use `convert_time`
to convert a wall-clock time on the source zone’s current date to a target zone.

Set `enabled = true` in `[backends.time]` to register its tools on `/mcp` and
`/mcp-time/`. The caller needs the `time` scope.

| TOML field | Default | Purpose |
| --- | --- | --- |
| `default_timezone` | `"UTC"` | IANA time zone used when the caller omits the source zone |
