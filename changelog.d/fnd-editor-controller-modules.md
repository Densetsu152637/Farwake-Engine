---
section: Added
---
- Split the editor controller into one module per command group, and let a `PlayHost` offer further optional capabilities through `PlayHost::capability` and `EditorController::host_capability`. Existing hosts need no change.
