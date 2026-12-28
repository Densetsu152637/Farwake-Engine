---
section: Added
---
- Add a bounded message channel between the editor and the game it plays, over the game's standard streams. A game answers requests with `runtime_entry::play_channel::register` and sends events with `emit`; the editor uses `EditorController::send_play_message` and `receive_play_message`. Plain runs and packaged games have no channel, and existing `PlayHost` implementations need no change.
- Expose `EditorFeature`, `PlayRequestId` and `PlayMessage` through `engine_editor`. The native editor keeps request numbers unique across game reloads and preserves the rest of a console line when Windows rejects an invalid UTF-8 byte.
