# player-02-browser-play — Play a local project in a browser

A game developer wants to test First Project with a keyboard and mouse.
Start in a trusted Farwake checkout with the engine CLI built, a working
graphics adapter and a desktop browser on the same computer.

| Step | Action | Expected result |
| --- | --- | --- |
| 1 | Run `engine browser-play examples/first-project/project.json`. Open the printed URL privately. | First Project appears in the heading and tab. Ready appears after the first frame. Scene reads `scene:first-project`, with one native script and zero ticks. |
| 2 | Tab to Play and press Enter. | Playing is announced. Focus moves to the canvas. Ticks advance. |
| 3 | Tap Right twice quickly. Hold Right, then release and press again. Move and click the pointer in the canvas. | Last action reads `move_right`. The player moves once per press. A steady hold produces no repeats. Pointer coordinates follow the cursor. |
| 4 | Hold Right and Tab out of the canvas. Release Right, Tab back and tap Right immediately. | Focus leaves the canvas and held input clears. On return the first new tap moves the player once. |
| 5 | Activate Stop. | Stopped appears. Ticks freeze and active scripts drop to zero. |
| 6 | Activate Play, then Reload. | Each starts fresh with a single script, no stale input and advancing ticks. |
| 7 | Choose End session and confirm. | Session ended appears and the command exits. The old URL can no longer reach the server. |

If access fails at step 1, use the full URL from the terminal. After
refreshing the page, reopen that URL. At step 6 a failed load shows an
alert. Check that the screen reader announces the failure once while it
persists. Repair the scene and Reload to clear the alert. A later failure
should be announced again. Cancel the dialog at step 7
and check focus returns to End session before confirming.

For a pointer check at step 3 use a project with two clickable buttons.
Resize the canvas, click the first button and move immediately to the
second or off the canvas. Only the first button should activate. For an
interruption check at step 7, repeat the session and interrupt the launcher
with the page still open. Verify that the old address stops responding.

With separate actions bound to the left and right mouse buttons, hold a
keyboard key, press left, press right and release left. The right action
and keyboard action should stay active. Press and release left again, then
release right. The keyboard action should remain active until key release.

Repeat with keyboard only and a screen reader. Check visible focus,
readable text, control names and status announcements at each step.
Try 320 and 1440 CSS pixels, 200% text, light and dark system themes,
forced colours and reduced motion.

## What changed

2026-12-28. Added the browser companion journey and its shutdown check.

2026-12-28. Check the first tap after refocus in step 4. Last action now
reads the gameplay frame after device and UI filtering.

2026-12-28. Added checks for rapid input, pointer targets and launcher loss
in steps 3 and 7.

2026-12-28. Check overlapping mouse buttons and keyboard holds in step 3.

2026-12-28. Check that repeated status polls leave an unchanged alert alone
in step 6 and a new failure after recovery is announced.
