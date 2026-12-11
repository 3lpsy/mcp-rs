# litellm

Inspect LiteLLM virtual keys and their spend using `list_my_keys`, `get_key_info`,
`get_spend_logs`, `get_daily_summary` and `get_monthly_summary`.

Set `enabled = true` in `[backends.litellm]` to register its tools on `/mcp` and
`/mcp-litellm/`. The caller needs the `litellm` scope.

| TOML field | Default | Purpose |
| --- | --- | --- |
| `url` | required | LiteLLM base URL |
| `master_key_file` | required | Absolute path to the private upstream master key |
| `seed_grants_file` | unset | Private JSON grant map for seeded API keys |
| `credential_grants_file` | unset | Private JSON grant map indexed by credential ID |
| `timeout_seconds` | 60 | Upstream request deadline |
| `max_logs` | 2000 | Maximum rows per spend query |

Each grant file is a JSON object mapping keys to arrays of 64-character lowercase hex
LiteLLM virtual-key hashes. The seed file is keyed by the exact seed bearer and must be
protected as a secret. The credential file is keyed by the 32-character lowercase hex
credential ID. Its entry takes precedence, including an explicit empty array.

The `litellm` scope makes the tools available. Each credential can query only its own
assigned upstream hashes, regardless of whether another credential shares a workspace.
An unmapped credential sees an empty key list. Restart after editing the files.
