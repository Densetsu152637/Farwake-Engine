---
section: Fixed
---
- Animation graphs capture foot locks only in timed updates, leave unplaced feet in place when the pelvis drops, emit the exit event of a state that is restarted or left at load, keep spring joints outside overlapping colliders and ground feet in the first update.
- Navigation: a navmesh that fails to load no longer stops the simulation, a controller whose route is sealed stops, new routes are planned before replans and the oldest replan first, scene bakes leave out children of moving entities, link generation is charged to the bake work budget and navmesh loads are timed.
- Rendering: distant meshes cast the shadow level their `MeshLods` shadow bias allows, and lit sprite shaders compose again.
