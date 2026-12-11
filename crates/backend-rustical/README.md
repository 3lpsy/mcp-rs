# rustical

Calendars and tasks in a Rustical server, limited per credential to the calendars, kinds
and levels the operator chose at consent.

Set `enabled = true` in `[backends.rustical]` and `auth.link_key_file` to register its tools
on `/mcp` and `/mcp-rustical/`. The caller needs the `rustical` scope and a resource scope:
when an operator issues a key or approves a grant with this scope, the page asks them to
connect Rustical. Rustical's login flow mints an app token for the account they approve
with their own Rustical session, then the page lists that account's calendars with the
most each allows. The operator picks none, read or write for events and for tasks.

| TOML field | Default | Purpose |
| --- | --- | --- |
| `url` | none | Rustical HTTPS origin, the same name browsers open |
| `default_timezone` | `"UTC"` | IANA zone for inputs and output when a call names none |
| `timeout_seconds` | 30 | Deadline for each upstream request |
| `max_results` | 200 | Largest page a list returns |
| `max_range_days` | 366 | Widest `list_events` range |
| `max_response_bytes` | 8388608 | Largest upstream response, and the sum across calendars in one list |

Tools: `list_calendars`, `list_events`, `get_event`, `create_event`, `update_event`,
`delete_event`, `list_tasks`, `get_task`, `create_task`, `update_task`,
`set_task_completed`, `delete_task`.

Authorization comes from the grant on every call. A calendar outside it reads as not found,
events and tasks are checked separately, and a write needs write for that kind. Writes
re-read the object first, so a task never changes through an event tool, and send
`If-Match`. Each call authenticates as the linked account, so it never exceeds that
account's own Rustical rights.

The app token covers the whole Rustical account, contacts included, and can approve
further logins; only this server's checks narrow it to the chosen calendars. Each link
names its token `MCP server <tag>`, and the credential row shows the same name. Revoking
the key or grant, its expiry, or an authorization code that is never exchanged deletes the
sealed copy here, but the token stays valid in Rustical until the user deletes it there.

`list_events` sends a CalDAV time-range REPORT with `expand`, a day wider on each side
because Rustical compares floating and all-day values as UTC; the backend then keeps the
occurrences that overlap the range in the call's zone. Rustical expands at most 1024
occurrences of one series; a page lists such series under `capped`. New timed events are
stored with an IANA `TZID` reference, all-day events as dates. Changing only an event's end
leaves its start as stored. Updates and deletes act on a whole series; a series with edited
occurrences keeps its start and rule.
