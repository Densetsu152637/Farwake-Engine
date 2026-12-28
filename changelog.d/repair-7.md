---
section: Fixed
---
- Online services: LAN discovery frees idle source entries instead of refusing new addresses for good, quick join moves past a session that removed the player, and `join_by_code` no longer guesses a relay by latency: with several relays the session must name its `region`.
- Rendering: the GL backend creates pipelines on one thread, a shader module rejected in a feature is reported with its own diagnostic, and the shared lit material composes for sprites again.
