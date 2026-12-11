# mcp-grants

Backend-defined resource scopes. A backend scope such as `rustical` admits a credential to
that backend's tools; a resource scope narrows what those tools may reach: which upstream
resources (for Rustical, calendars) and, for each kind of object in them, read or write.

A backend that needs a per-credential upstream account implements `Linker`. At consent or
key creation the operator links that account, the linker lists the resources it can grant
as `Offer`s, and `select` turns the operator's choices into stored `Item`s. A choice can
never exceed what the offer allows. At call time the backend reads the credential's
`Grant`, which carries the items and the linked secret, and denies anything not granted.
