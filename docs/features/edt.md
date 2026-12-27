# Editor

[All areas](README.md)

## viewport

| ID | Feature | Unreal | Unity | Farwake | Evidence or gap |
| --- | --- | --- | --- | --- | --- |
| edt-001 | [Perspective and orthographic views](https://docs.unity.com/en-us/engine/6000.0/manual/unity-editor/editor-windows-views-reference/using-the-scene-view/scene-view-navigation). Switch the editing camera between perspective projection and axis-aligned orthographic top, side and front views. | Level Viewport perspective/orthographic views | Scene view orientation overlay | partial | Only a 3D perspective view and a 2D XY orthographic view; no top/side/front orthographic views of 3D scenes |
| edt-002 | [Fly, orbit and frame navigation](https://dev.epicgames.com/documentation/unreal-engine/viewport-controls-in-unreal-engine). Fly through the scene, orbit around a pivot and jump the camera to frame the current selection. | Viewport Controls | Scene view navigation | partial | Orbit, pan and zoom only; no fly mode; Frame selection recentres without fitting distance to bounds |
| edt-003 | [Multi-pane viewport layouts](https://dev.epicgames.com/documentation/unreal-engine/viewport-toolbar). Show several synchronised views of the level or asset side by side and maximise any one. | Viewport Layouts | Multiple Scene view tabs | missing | One viewport only; no multi-pane layouts |
| edt-004 | [Editor camera settings](https://dev.epicgames.com/documentation/unreal-engine/viewport-toolbar). Adjust editor camera speed, field of view and near and far clip planes independently of game cameras. | Viewport Toolbar camera options | Scene Camera settings | missing | No editor camera speed, FOV or near/far controls |
| edt-005 | [Camera bookmarks](https://dev.epicgames.com/documentation/unreal-engine/viewport-toolbar). Save viewport camera positions and jump back to them later. | Viewport bookmarks | - | present | crates/engine-editor-settings/src/lib.rs:436; crates/engine-editor/src/portable/panels.rs:69 |
| edt-006 | [Camera piloting and alignment](https://dev.epicgames.com/documentation/unreal-engine/viewport-toolbar). Drive a scene camera or object from the viewport to compose its placement by eye. | Piloting actors | - | missing | Cannot pilot a scene camera or object, or copy the view transform to it |
| edt-007 | [Debug view modes](https://dev.epicgames.com/documentation/unreal-engine/viewport-toolbar). Render the viewport as unlit, wireframe, lighting-only, buffer or cost visualisations to diagnose content. | Viewport View Modes | Scene view draw modes | missing | No unlit, wireframe, lighting-only, buffer or cost view modes |
| edt-008 | [Per-feature visibility toggles](https://dev.epicgames.com/documentation/unreal-engine/viewport-toolbar). Show or hide rendering features and debug overlays in the viewport without changing the scene. | Show Flags | Gizmos menu and Scene view overlays | partial | Only the grid can be toggled; no render feature or debug overlay toggles |
| edt-009 | [Preview platform and quality](https://docs.unity.com/en-us/engine/6000.0/manual/unity-editor/editor-windows-views-reference/game-view). Preview target-platform rendering, quality tier and render resolution inside the editor. | Preview Platform, Viewport Scalability, Screen Percentage | Device Simulator | missing | No platform, quality tier or render resolution preview; preview is fixed at 640x360 |
| edt-010 | [High resolution viewport capture](https://dev.epicgames.com/documentation/unreal-engine/viewport-toolbar). Capture stills from the editor viewport at resolutions above the window size, optionally cropped. | High Resolution Screenshot tool | - | partial | Captures the game camera via CLI/MCP (up to 4096), not the editor viewport; no crop or editor button |
| edt-011 | [Play inside the editor with stepping](https://docs.unity.com/en-us/engine/6000.0/manual/unity-editor/editor-windows-views-reference/game-view). Run the game in the editor, pause it and advance one frame at a time. | Play In Editor | Play mode, Game view | partial | Game runs in a separate process; no in-viewport play, pause or single-frame step |
| edt-012 | [Aspect ratio and resolution preview](https://docs.unity.com/en-us/engine/6000.0/manual/unity-editor/editor-windows-views-reference/game-view). Test the game view at chosen aspect ratios, resolutions and display targets. | - | Game view control bar | partial | Only a screenshot size; no aspect, resolution or display presets for the game view in the editor |

## gizmos

| ID | Feature | Unreal | Unity | Farwake | Evidence or gap |
| --- | --- | --- | --- | --- | --- |
| edt-013 | [Translate, rotate and scale gizmos](https://docs.unity.com/en-us/engine/6000.0/manual/working-with-scenes/scenes-manage-gameobjects). Manipulate selected objects with on-screen move, rotate and scale handles. | Transform tools and gizmo | Transform tools | present | crates/engine-editor/src/portable/gizmo.rs:196; crates/engine-editor/src/portable/panels.rs (settings_panel) |
| edt-014 | [World and local transform space](https://dev.epicgames.com/documentation/unreal-engine/viewport-toolbar). Toggle gizmo axes between world space and the object's own space. | Coordinate space toggle | Global/Local tool handle rotation | present | crates/engine-editor-settings/src/lib.rs:79; crates/engine-editor/src/portable/panels.rs (gizmo_combos) |
| edt-015 | [Grid, angle and scale snapping](https://docs.unity.com/en-us/engine/6000.0/manual/working-with-scenes/scenes-manage-gameobjects). Constrain transforms to configurable position, rotation and scale increments. | Snapping Tools | Grid snapping | present | crates/engine-editor/src/portable/gizmo.rs:96; crates/engine-editor/src/portable/gizmo.rs:265 |
| edt-016 | [Surface snapping](https://dev.epicgames.com/documentation/unreal-engine/viewport-toolbar). Drop or drag objects onto other geometry, optionally rotating them to the surface normal. | Snap to Surfaces | Surface snapping | missing | No drop or drag onto geometry, no normal alignment |
| edt-017 | [Editable pivot points](https://dev.epicgames.com/documentation/unreal-engine/modeling-tools-in-unreal-engine). Move an object's or mesh's pivot so rotation and placement happen about a chosen point. | Edit Pivot tool | - | partial | No custom persistent pivot for objects or meshes; only selection pivot choice and 2D sprite pivot |
| edt-018 | [Custom debug gizmos and handles](https://docs.unity.com/en-us/engine/6000.0/manual/unity-editor/editor-windows-views-reference/gizmos-and-handles). Draw project-specific icons, shapes and draggable handles in the editor view from code. | - | Gizmos and Handles APIs | missing | No public API to draw project icons, shapes or draggable handles in the editor view |

## selection

| ID | Feature | Unreal | Unity | Farwake | Evidence or gap |
| --- | --- | --- | --- | --- | --- |
| edt-019 | [Viewport picking and multi-select](https://docs.unity.com/en-us/engine/6000.0/manual/working-with-scenes/scenes-manage-gameobjects). Pick one or many objects in the viewport with modifier keys and selection filtering. | Select Mode | Scene view picking | partial | No selection filtering by type or layer, no selection lock |
| edt-020 | [Editor-only visibility control](https://docs.unity.com/en-us/engine/6000.0/manual/working-with-scenes/scenes-manage-gameobjects). Temporarily hide or show objects while editing without altering how the game runs. | Outliner visibility | Scene visibility | missing | No editor-only hide, show or isolate |

## scene organisation

| ID | Feature | Unreal | Unity | Farwake | Evidence or gap |
| --- | --- | --- | --- | --- | --- |
| edt-021 | [Hierarchical scene outliner](https://dev.epicgames.com/documentation/unreal-engine/outliner-in-unreal-engine). Browse all scene objects as a tree, parent them by dragging and focus them in the viewport. | Outliner | Hierarchy window | partial | Flat selectable list: no tree, drag parenting, create/delete/duplicate/rename buttons or focus from the outliner |
| edt-022 | [Outliner search, filters and columns](https://dev.epicgames.com/documentation/unreal-engine/outliner-in-unreal-engine). Filter the scene tree by text or saved filters and choose which information columns show. | Outliner search, custom filters and columns | Hierarchy search | missing | No text filter, saved filters or columns |
| edt-023 | [Layers and tags](https://docs.unity.com/en-us/engine/6000.0/manual/working-with-gameobjects/layers). Group objects so they can be selected, hidden or targeted together. | Layers panel | Layers and Tags | partial | Tags and layers are gameplay, draw-order and physics data; the editor cannot select, hide or lock by group |
| edt-024 | [Editing multiple levels at once](https://docs.unity.com/en-us/engine/6000.0/manual/working-with-scenes/multi-scene-editing). Open several scenes or sublevels together and move content between them. | Levels and level streaming | Multi-scene editing | missing | Editor cannot open other scenes or several at once, or move content between them |
| edt-025 | [Level and scene templates](https://docs.unity.com/en-us/engine/6000.0/manual/working-with-scenes/scene-templates). Create new levels from reusable starting setups. | Level templates | Scene templates | partial | Project template only; no new-scene command or scene templates |
| edt-026 | [Reusable object templates with overrides](https://docs.unity.com/en-us/engine/6000.0/manual/working-with-gameobjects/prefabs/override). Author an object hierarchy once, place instances, and override or revert properties per instance. | Blueprint classes | Prefabs | partial | Instances are detached copies: no source link, overrides, revert or apply; no editor UI to create or place prefabs |
| edt-028 | [Isolated and in-context template editing](https://docs.unity.com/en-us/engine/6000.0/manual/working-with-gameobjects/prefabs/editing-in-prefab-mode). Edit a template alone or inside the surrounding scene, with changes applied to all instances. | Blueprint Editor | Prefab Mode | missing | No isolated or in-context prefab editing, no propagation to instances |

## inspectors

| ID | Feature | Unreal | Unity | Farwake | Evidence or gap |
| --- | --- | --- | --- | --- | --- |
| edt-029 | [Property inspector](https://docs.unity.com/en-us/engine/6000.0/manual/unity-editor/editor-windows-views-reference/using-the-inspector). View and edit the properties of selected objects, components and assets in one panel. | Details panel | Inspector window | partial | Only Transform has widgets; other components are edited as raw JSON; no asset or multi-object inspector |
| edt-030 | [Property search and favourites](https://dev.epicgames.com/documentation/unreal-engine/level-editor-details-panel-in-unreal-engine). Filter inspector fields by name and pin the most used ones to the top. | Details search and Favorites | - | missing | No property filter or pinning |
| edt-031 | [Modified-value markers and reset](https://dev.epicgames.com/documentation/unreal-engine/level-editor-details-panel-in-unreal-engine). Highlight properties that differ from defaults and restore them individually. | Reset to Default | Prefab override revert | missing | No changed-from-default highlight or per-property reset |
| edt-032 | [Locked and multiple inspectors](https://docs.unity.com/en-us/engine/6000.0/manual/unity-editor/editor-windows-views-reference/using-the-inspector). Pin an inspector to one object so it stays visible while selection changes elsewhere. | Details panel lock | Focused Inspectors | missing | No locked or multiple inspectors |
| edt-033 | [Bulk property table editing](https://dev.epicgames.com/documentation/unreal-engine/property-matrix-in-unreal-engine). Compare and edit chosen properties across many objects or assets in a spreadsheet-like table. | Property Matrix | Unity Search results tables | missing | No property table across objects or assets (only scripted batch edits) |
| edt-034 | [Custom inspectors and property widgets](https://docs.unity.com/en-us/engine/6000.0/manual/uitoolkits/uielements/ui-imgui/extending-the-editor). Replace default property UI with project-specific editors for particular types. | Details panel customisation | Custom Editors and Property Drawers | missing | Custom components appear only as JSON; no way to register editors |
| edt-035 | [Property presets](https://docs.unity.com/en-us/engine/6000.0/manual/assets-and-media/presets). Save a set of settings and apply it to other components, assets or as import defaults. | - | Presets and Preset Manager | missing | No saved property presets |

## content browser

| ID | Feature | Unreal | Unity | Farwake | Evidence or gap |
| --- | --- | --- | --- | --- | --- |
| edt-036 | [Asset browser with thumbnails](https://docs.unity.com/en-us/engine/6000.0/manual/unity-editor/editor-windows-views-reference/project-view). Browse, create, move and rename project assets in folders with visual previews. | Content Browser | Project window | partial | No folders, thumbnails, create/move/rename, drag into scene or import button |
| edt-037 | [Quick-access asset drawer](https://dev.epicgames.com/documentation/unreal-engine/content-browser-in-unreal-engine). Summon a temporary asset browser that hides itself when focus leaves it. | Content Drawer | - | missing | No temporary asset drawer |
| edt-038 | [Asset type and state filters](https://dev.epicgames.com/documentation/unreal-engine/filters-and-collections-in-unreal-engine). Narrow the asset view by type, label or state and save custom filters. | Content Browser filters | Project window type and label search | partial | Editor has no filtering; no label or state filters, no saved filters |
| edt-039 | [Collections, favourites and labels](https://docs.unity.com/en-us/engine/6000.0/manual/assets-and-media/organizing-assets-with-labels). Group assets across folders by hand or by metadata and share those groups. | Collections | Asset labels and Favorites | missing | No collections, favourites or labels |
| edt-040 | [Safe rename and move with references](https://dev.epicgames.com/documentation/unreal-engine/asset-redirectors-in-unreal-engine). Move or rename assets without breaking the things that point at them. | Asset Redirectors | Asset Database metadata | missing | No rename or move operation that updates the manifest and referring files |
| edt-041 | [Cross-project asset transfer with dependencies](https://dev.epicgames.com/documentation/unreal-engine/migrating-assets-in-unreal-engine). Copy selected assets and everything they reference into another project. | Migrate tool | Asset packages | missing | No cross-project asset transfer |
| edt-042 | [Dependency and reference graph](https://dev.epicgames.com/documentation/unreal-engine/reference-viewer-in-unreal-engine). Show what an asset depends on and what references it as a navigable graph. | Reference Viewer | - | partial | Only direct used-by from scenes, prefabs and fonts; no forward dependency tree or graph view |
| edt-043 | [Asset size and audit reports](https://dev.epicgames.com/documentation/unreal-engine/reference-viewer-in-unreal-engine). Report disk and memory cost of assets and their dependencies for auditing. | Size Map and Asset Audit | Project Auditor | partial | No aggregate disk or memory report including dependencies |

## search

| ID | Feature | Unreal | Unity | Farwake | Evidence or gap |
| --- | --- | --- | --- | --- | --- |
| edt-044 | [Global editor search](https://docs.unity.com/en-us/engine/6000.0/manual/unity-editor/editor-navigating-managing/editor-searching/search-overview). Search assets, scene objects, menu commands and settings from one window and act on results. | - | Unity Search | partial | Only MCP text grep; no editor search window over assets, entities, commands and settings |
| edt-045 | [Structured query syntax and saved searches](https://dev.epicgames.com/documentation/unreal-engine/advanced-search-syntax-in-unreal-engine). Combine operators and property filters into queries that can be saved and reused. | Advanced Search Syntax | Unity Search queries and query builder | missing | No structured queries or saved searches |
| edt-046 | [Semantic asset search](https://dev.epicgames.com/documentation/unreal-engine/semantic-search-in-unreal-engine). Find assets by natural-language meaning or visual similarity using an AI index. | Semantic Search plugin | - | missing | No AI asset index |

## undo

| ID | Feature | Unreal | Unity | Farwake | Evidence or gap |
| --- | --- | --- | --- | --- | --- |
| edt-047 | [Multi-level undo and redo](https://docs.unity.com/en-us/engine/6000.0/manual/unity-editor/editor-navigating-managing/undo-window). Reverse and reapply editor actions, including brush strokes and property changes. | Editor undo/redo | Undo and redo | partial | Undo and redo work for scene edits and graph edits, and the scene view has toolbar buttons only. The item also covers brush strokes: terrain sculpt, foliage and tilemap paint go through MCP asset tools that are outside this history, which edt-090 already notes for terrain. |
| edt-048 | [Visual undo history](https://docs.unity.com/en-us/engine/6000.0/manual/unity-editor/editor-navigating-managing/undo-window). List recent actions and jump directly to any earlier or later state. | Undo History window | Undo History window | missing | No visible history list or jump to state |
| edt-049 | [Level state snapshots and selective restore](https://dev.epicgames.com/documentation/unreal-engine/level-snapshots-in-unreal-engine). Capture a level's object state and later restore chosen changes after reviewing differences. | Level Snapshots | - | missing | No snapshots with reviewable selective restore |

## editor shell

| ID | Feature | Unreal | Unity | Farwake | Evidence or gap |
| --- | --- | --- | --- | --- | --- |
| edt-050 | [Dockable panels and saved layouts](https://docs.unity.com/en-us/engine/6000.0/manual/unity-editor/editor-customize/customizing-your-workspace). Arrange, float and dock editor panels and save, export or reload the arrangement. | Editor layouts | Workspace layouts | missing | Panels resize only; no docking, floating or saved layouts |
| edt-051 | [Rebindable keyboard shortcuts](https://docs.unity.com/en-us/engine/6000.0/manual/unity-editor/editor-navigating-managing/shortcuts-manager). View, reassign and profile editor key bindings with conflict awareness. | Keyboard Shortcuts editor | Shortcuts Manager | missing | Shortcuts are fixed; scene view lacks undo/save keys; no rebinding UI |
| edt-052 | [Log console](https://docs.unity.com/en-us/engine/6000.0/manual/unity-editor/editor-windows-views-reference/console-window). Read filtered errors, warnings and messages with stack traces inside the editor. | Output Log and Message Log | Console window | partial | Editor status messages only; no game log streaming, severity filter or stack traces |
| edt-053 | [Command console with autocomplete](https://dev.epicgames.com/documentation/unreal-engine/level-editor-in-unreal-engine). Type engine commands and variables into the running editor with completion. | Console | - | missing | No command console or console variables |
| edt-054 | [Background task progress and cancel](https://docs.unity.com/en-us/engine/6000.0/manual/unity-editor/editor-windows-views-reference/background-tasks-window). Monitor long asynchronous editor jobs with progress, timing and cancellation. | Scoped slow task dialogs | Background Tasks window | partial | Only lightmap bake progress and reload cancel; no general task list or timing |

## custom tooling

| ID | Feature | Unreal | Unity | Farwake | Evidence or gap |
| --- | --- | --- | --- | --- | --- |
| edt-055 | [Custom editor windows and UI](https://dev.epicgames.com/documentation/unreal-engine/scripting-the-unreal-editor-using-blueprints). Build project-specific editor panels with the engine's UI system. | Editor Utility Widgets | Editor Windows | missing | Projects cannot add editor windows |
| edt-056 | [Custom interactive viewport tools](https://docs.unity.com/en-us/engine/6000.0/manual/unity-editor/editor-customize/using-custom-editor-tools). Write tools that take viewport input and sit beside the built-in manipulation tools. | Scriptable Tools System | EditorTool API | missing | No API for custom viewport tools |
| edt-057 | [Context menu scripted actions](https://dev.epicgames.com/documentation/unreal-engine/scripting-the-unreal-editor-using-blueprints). Run custom scripts from right-click menus on selected objects or assets and from inspector buttons. | Scripted Actions and Call in Editor | Custom menu items | missing | No context menus or scripted actions |
| edt-058 | [Editor scripting language and startup scripts](https://dev.epicgames.com/documentation/unreal-engine/scripting-the-unreal-editor-using-python). Automate asset and scene operations from scripts, including scripts that run at project load. | Python Editor Script Plugin and startup objects | C# editor scripting | partial | No scripting language in the editor and no startup scripts; automation needs an external MCP client |
| edt-059 | [Headless command-line automation](https://docs.unity.com/en-us/engine/6000.0/manual/unity-editor/command-line-arguments). Run editor tasks without the interface from the command line for batch and CI jobs. | Commandlets | Editor command-line arguments | present | crates/engine-tooling/src/cli.rs:114; crates/engine-tooling/src/cli/project.rs:22; crates/engine-mcp/src/server.rs |
| edt-060 | [Plugin and package management](https://docs.unity.com/en-us/engine/6000.0/manual/packages-list). Install, version, enable and author reusable editor and engine extensions. | Plugins | Package Manager | partial | Runtime extensions through Cargo only; no editor extensions, enable/disable or package UI |

## collaboration

| ID | Feature | Unreal | Unity | Farwake | Evidence or gap |
| --- | --- | --- | --- | --- | --- |
| edt-061 | [In-editor version control operations](https://dev.epicgames.com/documentation/unreal-engine/using-source-control-in-the-unreal-editor). Check out, submit, sync, add and delete files without leaving the editor. | Source Control integration | Unity Version Control | missing | No version control operations in the editor |
| edt-062 | [Third-party version control providers](https://dev.epicgames.com/documentation/unreal-engine/collaboration-and-version-control-in-unreal-engine). Connect the editor to external systems such as Perforce or Subversion. | Perforce, SVN and other providers | Version control settings | missing | No version control provider integration |
| edt-063 | [Artist-focused version control client](https://docs.unity.com/en-us/unity-version-control). Let artists lock, update and submit only the files they need through a simplified workflow. | - | Unity Version Control Gluon | missing | No artist lock and submit workflow |
| edt-064 | [Per-object scene files](https://dev.epicgames.com/documentation/unreal-engine/one-file-per-actor-in-unreal-engine). Store each scene object in its own file so teammates can edit one level without conflicts. | One File Per Actor | - | missing | One file per scene |
| edt-066 | [Text-serialised scene files](https://docs.unity.com/en-us/engine/6000.0/manual/working-with-scenes/text-scene-format). Save scenes as readable text so version control can inspect and merge changes. | - | Text-based scene files | present | crates/engine-project/src/document.rs:545 (JSON scene save); crates/engine-project-core/src/schema/model.rs:17 |
| edt-067 | [Web code review and permissions](https://docs.unity.com/en-us/unity-version-control). Review changes and manage repository users and roles from a web dashboard. | - | Unity Dashboard for Version Control | not-applicable | Vendor hosting service |

## asset validation

| ID | Feature | Unreal | Unity | Farwake | Evidence or gap |
| --- | --- | --- | --- | --- | --- |
| edt-068 | [Rule-based asset validation](https://dev.epicgames.com/documentation/unreal-engine/data-validation-in-unreal-engine). Define project rules and check selected assets, folders or the whole project against them. | Data Validation plugin | Project Auditor | partial | Built-in validation only; no project-defined rules or selection/folder scope |
| edt-069 | [Validation on save and in CI](https://dev.epicgames.com/documentation/unreal-engine/data-validation-in-unreal-engine). Run validation automatically when saving, before submission or from a command line. | Validate on Save and DataValidation commandlet | Project Auditor command line | present | crates/engine-project/src/document.rs:360 (edits validated before save); crates/engine-tooling/src/cli/project.rs:66 |
| edt-070 | [Static project analysis](https://docs.unity3d.com/Packages/com.unity.project-auditor@1.0/manual/index.html). Scan code, assets and settings for performance and correctness issues and group the findings. | - | Project Auditor | partial | Correctness only; no performance analysis of assets or settings, no grouped findings report |

## import

| ID | Feature | Unreal | Unity | Farwake | Evidence or gap |
| --- | --- | --- | --- | --- | --- |
| edt-071 | [Source file import and reimport](https://docs.unity.com/en-us/engine/6000.0/manual/assets-and-media/import-assets). Import external models, textures and audio and refresh them when the source changes. | Importing and reimporting assets | Asset importing | partial | No reimport on source change (import refuses existing files), no FBX, no editor import UI; textures and audio only as raw supported files |
| edt-072 | [Scriptable import pipeline](https://dev.epicgames.com/documentation/unreal-engine/interchange-framework-in-unreal-engine). Customise how files are converted into assets with project code. | Interchange Framework pipelines | Importer scripting | missing | Project code cannot customise the import pipeline |
| edt-073 | [Model and animation FBX export](https://docs.unity3d.com/Packages/com.unity.formats.fbx@5.1/manual/index.html). Export scene meshes and animation back out for editing in external content tools. | FBX export | FBX Exporter | missing | No mesh or animation export (glTF would be the open equivalent of FBX) |

## modelling

| ID | Feature | Unreal | Unity | Farwake | Evidence or gap |
| --- | --- | --- | --- | --- | --- |
| edt-074 | [Primitive and parametric shape creation](https://docs.unity3d.com/Packages/com.unity.probuilder@6.0/manual/toc.html). Create boxes, spheres, stairs, arches and similar meshes with adjustable parameters. | Modeling Mode Create shapes | ProBuilder Shape tool | missing | No parametric shape creation |
| edt-075 | [Polygon drawing and extrusion](https://docs.unity3d.com/Packages/com.unity.probuilder@6.0/manual/toc.html). Draw an outline or path in the level and turn it into solid geometry. | Extrude Polygon and Extrude Path | ProBuilder PolyShape | missing | No draw-and-extrude tool |
| edt-076 | [Grid blockout tool](https://dev.epicgames.com/documentation/unreal-engine/modeling-tools-in-unreal-engine). Rapidly block out level geometry by pushing and pulling cells on a repositionable grid. | CubeGrid | - | missing | No blockout tool |
| edt-077 | [Face, edge and vertex editing](https://docs.unity3d.com/Packages/com.unity.probuilder@6.0/manual/toc.html). Select mesh elements and extrude, inset, bevel, cut or insert edge loops in-editor. | PolyGroup Edit and Triangle Edit | ProBuilder mesh editing | missing | No mesh element editing |
| edt-078 | [Mesh booleans, cutting and trimming](https://dev.epicgames.com/documentation/unreal-engine/modeling-tools-in-unreal-engine). Combine, subtract, split or plane-cut meshes to make new shapes. | Boolean, Plane Cut, Mesh Cut, Trim | - | missing | No mesh boolean or cut tools |
| edt-079 | [Mesh repair](https://dev.epicgames.com/documentation/unreal-engine/modeling-tools-in-unreal-engine). Fill holes, weld edges and remove hidden or self-intersecting geometry. | Fill Holes, Weld, Jacket, Voxel Wrap | - | missing | No mesh repair |
| edt-080 | [Remeshing, subdivision and simplification](https://dev.epicgames.com/documentation/unreal-engine/modeling-tools-in-unreal-engine). Raise, lower or even out triangle density of a mesh inside the editor. | Subdivide, Remesh, Simplify | - | partial | Simplification as a library API only; no remesh or subdivide, no editor or CLI command |
| edt-081 | [Lattice and parametric deformers](https://dev.epicgames.com/documentation/unreal-engine/modeling-tools-in-unreal-engine). Reshape a whole mesh with lattices, bends, twists, flares or displacement maps. | Lattice, Warp and Displace | - | missing | No mesh deformers |
| edt-082 | [Mesh merge, mirror, pattern and align](https://dev.epicgames.com/documentation/unreal-engine/modeling-tools-in-unreal-engine). Combine, mirror, array and align meshes to assemble level geometry. | Merge, Mirror, Pattern, Align | - | missing | No merge, mirror, array, align or duplicate tools |
| edt-083 | [Scriptable geometry processing](https://docs.unity3d.com/Packages/com.unity.probuilder@6.0/manual/index.html). Generate and edit meshes procedurally through an editor and runtime scripting library. | Geometry Scripting | ProBuilder scripting API | missing | No mesh generation or editing library for editor or runtime scripts |
| edt-084 | [Collision shape authoring](https://dev.epicgames.com/documentation/unreal-engine/static-mesh-editor-ui-in-unreal-engine). Generate, edit and convert simplified collision shapes for a mesh. | Static Mesh Editor collision and Simple Collision Editor | - | partial | Convex hull and trimesh are authored as numbers; no generation from a mesh, decomposition or visual editing |
| edt-085 | [Level-of-detail authoring](https://dev.epicgames.com/documentation/unreal-engine/creating-and-using-lods-in-unreal-engine). Import or auto-generate reduced mesh levels and set the screen sizes where they switch. | Static Mesh LODs and AutoLOD | - | partial | LOD meshes and screen thresholds are hand-authored; auto-generation is library only; no LOD import or editor UI |
| edt-086 | [Mesh asset inspector and preview](https://dev.epicgames.com/documentation/unreal-engine/static-mesh-editor-ui-in-unreal-engine). Preview a mesh with overlays for normals, UVs, collision, bounds and triangle statistics. | Static Mesh Editor | Inspector asset preview | partial | No mesh preview or normal, UV, collision or bounds overlays |
| edt-087 | [Spline drawing and editing](https://docs.unity3d.com/Packages/com.unity.splines@2.8/manual/index.html). Draw and shape curves in the level to drive roads, paths, meshes and placement. | Blueprint Splines and Draw Spline | Splines | partial | River splines as component data only; no viewport drawing and no general spline for roads, meshes or placement |

## sculpting

| ID | Feature | Unreal | Unity | Farwake | Evidence or gap |
| --- | --- | --- | --- | --- | --- |
| edt-088 | [Mesh vertex sculpting](https://docs.unity3d.com/Packages/com.unity.polybrush@1.1/manual/index.html). Push, pull and smooth mesh vertices with adjustable, mirrorable brushes. | Vertex Sculpt | Polybrush Sculpt mode | missing | No mesh sculpting |
| edt-089 | [Dynamic topology sculpting](https://dev.epicgames.com/documentation/unreal-engine/modeling-tools-in-unreal-engine). Sculpt while the tool adds or removes triangles to keep detail where needed. | Dynamic Sculpt | - | missing | No dynamic topology sculpting |
| edt-091 | [Terrain erosion and noise](https://docs.unity3d.com/Packages/com.unity.terrain-tools@5.1/manual/index.html). Apply hydraulic or thermal erosion and procedural noise to terrain. | Landscape Erosion, Hydro and Noise | Terrain Tools erosion | partial | No hydraulic or thermal erosion |
| edt-092 | [Heightmap and terrain batch utilities](https://docs.unity3d.com/Packages/com.unity.terrain-tools@5.1/manual/index.html). Import and export heightmaps or weightmaps and change settings across many terrain tiles. | Landscape import and export | Terrain Toolbox | partial | Public API only; no PNG/RAW heightmap or weightmap import/export command, no multi-tile batch edits |

## painting

| ID | Feature | Unreal | Unity | Farwake | Evidence or gap |
| --- | --- | --- | --- | --- | --- |
| edt-093 | [Vertex colour and blend weight painting](https://dev.epicgames.com/documentation/unreal-engine/mesh-paint-mode-in-unreal-engine). Paint per-vertex colours or material blend weights directly onto meshes. | Mesh Paint mode | Polybrush Color and Texture modes | missing | No mesh vertex colour or blend painting |
| edt-094 | [Direct texture painting](https://dev.epicgames.com/documentation/unreal-engine/mesh-paint-mode-in-unreal-engine). Paint colour into a mesh's textures in the viewport. | Mesh Texture Color Painting | - | missing | No direct texture painting |
| edt-095 | [Object and foliage brush scattering](https://dev.epicgames.com/documentation/unreal-engine/foliage-mode-in-unreal-engine). Paint, erase and select many mesh or prefab instances over surfaces with density filters. | Foliage mode | Polybrush Prefab mode and Terrain trees and details | partial | No viewport brush or instance selection; foliage fields only, not arbitrary prefabs on any surface |

## uv and texture

| ID | Feature | Unreal | Unity | Farwake | Evidence or gap |
| --- | --- | --- | --- | --- | --- |
| edt-096 | [Automatic unwrap and projection](https://dev.epicgames.com/documentation/unreal-engine/uvs-category-in-unreal-engine). Generate UVs automatically or project them from box, plane or cylinder shapes. | AutoUV, Unwrap and Project | ProBuilder UV mapping | partial | Lightmap UV2 unwrap only; no box, plane or cylinder projection or UV0 generation |
| edt-097 | [Manual UV editor](https://dev.epicgames.com/documentation/unreal-engine/uv-editor-in-unreal-engine). Select, move, sew, split, align and pack UV islands in a dedicated 2D view. | UV Editor | ProBuilder UV Editor | missing | No UV editor |
| edt-098 | [UDIM and multiple UV channel management](https://dev.epicgames.com/documentation/unreal-engine/uv-editor-in-unreal-engine). Manage several UV channels and tiled UDIM layouts on one or more meshes. | UV Editor channels and UDIMs | - | partial | Two imported UV sets only; no channel management or UDIM |
| edt-099 | [Mesh-to-texture baking](https://dev.epicgames.com/documentation/unreal-engine/modeling-tools-in-unreal-engine). Bake detail from source meshes into textures or vertex colours of a target mesh. | Modeling Mode Bake tools | - | missing | No mesh detail baking |
| edt-100 | [Texture viewer and compression settings](https://dev.epicgames.com/documentation/unreal-engine/texture-asset-editor-in-unreal-engine). Preview channels, mips and array slices and set compression and per-platform results. | Texture Asset Editor | Texture Importer Inspector | missing | No texture viewer or per-platform compression settings |
| edt-101 | [Non-destructive texture adjustments](https://dev.epicgames.com/documentation/unreal-engine/texture-asset-editor-in-unreal-engine). Tweak brightness, saturation, hue, alpha range and chroma key without altering the source file. | Texture adjustment settings | - | missing | No non-destructive texture adjustments |

## 2d

| ID | Feature | Unreal | Unity | Farwake | Evidence or gap |
| --- | --- | --- | --- | --- | --- |
| edt-102 | [Sprite and tile level editing](https://docs.unity.com/en-us/engine/6000.0/manual/unity2d). Prepare sprites and paint 2D levels onto tile grids. | Paper 2D | Sprites and Tilemaps | partial | No visual tile palette or painting, no sprite slicing UI |

## animation editors

| ID | Feature | Unreal | Unity | Farwake | Evidence or gap |
| --- | --- | --- | --- | --- | --- |
| edt-103 | [Keyframe timeline and dope sheet](https://docs.unity.com/en-us/engine/6000.0/manual/animation-section/animation-mecanim/animation-clips/animation-editor-guide). Create clips by keying properties and move, scale or ripple keys on a timeline. | Sequencer and Animation Sequence Editor | Animation window Dopesheet | missing | Clips and timelines are imported or hand-written JSON; no timeline editor |
| edt-104 | [Automatic keyframing](https://dev.epicgames.com/documentation/unreal-engine/sequencer-cinematic-editor-unreal-engine). Record keys automatically as objects and properties are changed in the editor. | Sequencer Auto Key | Animation window record mode | missing | No automatic keyframing |
| edt-107 | [Animation events and notifies](https://docs.unity.com/en-us/engine/6000.0/manual/animation-section/animation-mecanim/animation-clips/animation-editor-guide). Mark times in a clip that trigger game code or effects. | Animation Notifies | Animation Events | present | crates/engine-animation/src/clip.rs:122; crates/engine-project-core/src/simulation/clip.rs:91 |
| edt-108 | [Visual animation state machine editor](https://docs.unity.com/en-us/engine/6000.0/manual/animation-section/animation-mecanim). Build states, transitions and blends that drive character animation in a graph. | Animation Blueprint Editor | Animator window | partial | Generic node canvas with JSON parameters; no live preview, runtime debugging, zoom or multi-select |
| edt-109 | [Skeleton and skinned mesh editors](https://dev.epicgames.com/documentation/unreal-engine/skeletal-mesh-animation-system-in-unreal-engine). Inspect bone hierarchies and configure skeletal meshes, sockets and preview settings. | Skeleton and Skeletal Mesh Editors | Avatar configuration | missing | No skeleton or skeletal mesh viewer, sockets or preview settings |
| edt-110 | [Animation retargeting tools](https://dev.epicgames.com/documentation/unreal-engine/ik-rig-animation-retargeting-in-unreal-engine). Map skeletons so animation made for one character plays correctly on another. | IK Rig and IK Retargeter | Humanoid Avatar | partial | Retarget maps are hand-written data; no mapping tool, auto-map or preview |
| edt-111 | [In-editor control rigging](https://dev.epicgames.com/documentation/unreal-engine/control-rig-in-unreal-engine). Build rigs with controls, constraints and IK and animate them without external software. | Control Rig | Animation Rigging | partial | Runtime two-bone IK node only; no control rigs, constraints or in-editor posing and animating |
| edt-112 | [Cinematic sequence editor](https://docs.unity3d.com/Packages/com.unity.timeline@1.8/manual/index.html). Arrange cameras, actors, audio and effects on tracks with nested shots. | Sequencer | Timeline | partial | Transform and FOV tracks, camera cuts and markers as JSON; no audio or effect tracks, nested shots or visual editor |
| edt-113 | [Gameplay and camera take recording](https://dev.epicgames.com/documentation/unreal-engine/take-recorder-in-unreal-engine). Record live character, object and camera motion into reusable animation takes. | Take Recorder | Recorder animation recording | missing | Cannot record live motion into reusable clips |

## curve editors

| ID | Feature | Unreal | Unity | Farwake | Evidence or gap |
| --- | --- | --- | --- | --- | --- |
| edt-105 | [Curve editor with tangent control](https://dev.epicgames.com/documentation/unreal-engine/animation-curve-editor-in-unreal-engine). Edit animation curves with auto, broken, weighted, linear and stepped tangents. | Curve Editor | Animation window Curves mode | missing | No curve editor |
| edt-106 | [Curve retime, filter and extrapolation tools](https://dev.epicgames.com/documentation/unreal-engine/animation-curve-editor-in-unreal-engine). Retime or filter many keys and set how curves behave beyond their ends. | Curve Editor Retime, Filter and Infinity settings | - | missing | No bulk key retime or filter tools and no extrapolation modes |

## Added in review

| ID | Feature | Unreal | Unity | Farwake | Evidence or gap |
| --- | --- | --- | --- | --- | --- |
| edt-114 | [Duplicate, copy and paste of scene objects](https://docs.unity3d.com/Manual/Hierarchy.html ; https://dev.epicgames.com/documentation/en-us/unreal-engine/placing-actors-in-unreal-engine). Duplicate selected objects or copy and paste them, with their children, within or between levels. No editor or document operation for this was found (searched duplicate, copy_entity, paste). | Level editor Duplicate, Copy and Paste actors | Hierarchy Duplicate, Copy, Paste and Paste As Child | missing | No duplicate, copy or paste of scene objects with their children, within or between levels. |
| edt-115 | [Autosave and crash recovery](https://dev.epicgames.com/documentation/en-us/unreal-engine/API/Editor/UnrealEd/IPackageAutoSaver). Periodically save unsaved work and offer to restore it after a crash. | Auto Save and Restore Packages | - | missing | Periodic save of unsaved work and restore after a crash |
| edt-116 | [Visual asset diff](https://dev.epicgames.com/documentation/en-us/unreal-engine/ue-diff-tool-in-unreal-engine). Compare two revisions of a level or asset in an editor-aware view. | UE Diff Tool | - | partial | Level and asset revision comparison and any visual diff view in the editor; only UI documents diff |
| edt-117 | [Semantic scene and template merge](https://docs.unity3d.com/Manual/SmartMerge.html). Three-way merge of scene and template files that understands their structure. | Blueprint merge tool | Smart Merge (UnityYAMLMerge) | missing | No structural three-way merge for scenes or templates. |
| edt-118 | [Keep changes made during play or simulation](https://dev.epicgames.com/documentation/unreal-engine/keep-simulation-changes). Copy property changes made while the game runs back into the authored level. | Keep Simulation Changes | - | missing | No way to copy runtime changes back into the authored level. |
| edt-119 | [Add and remove component picker](https://docs.unity3d.com/Manual/UsingComponents.html). Add, remove and search components on the selected object from the inspector. The engine inspector only offers raw JSON editing for this (panels.rs inspector). | Details panel Add button and Components tree | Add Component button | partial | Searchable add and remove component picker |
| edt-120 | [Persistent actor grouping](https://dev.epicgames.com/documentation/unreal-engine/grouping-actors-in-unreal-engine). Group objects so that they select and transform as one without reparenting them. | Grouping Actors | - | missing | Persistent editor groups that select and transform together |
| edt-121 | [Viewport measurement](https://dev.epicgames.com/community/learning/tutorials/70z/how-to-measure-distances-in-unreal-engine). Measure distances in the editor view. | Orthographic viewport measure tool | - | missing | No viewport distance measuring tool. |
| edt-122 | [Project settings window](https://docs.unrealengine.com/4.27/en-US/Basics/Projects/ProjectSettings). Edit project-wide engine settings in a searchable editor window instead of editing files. | Project Settings | Project Settings window | missing | No searchable project settings window. |

## Only in Farwake

Capabilities found in the source that the lists above do not name.

| Feature | Evidence |
| --- | --- |
| MCP authoring server. External tools and agents edit scenes, graphs, terrain, tilemaps, UI and locale with revision checks, dry runs and path confinement | crates/engine-mcp/src/tools/edit.rs:83; crates/engine-mcp/src/paths.rs:179 |
| Headless game run and screenshot with scripted input. Run a set number of ticks with scripted actions and capture frames from CLI or MCP | crates/engine-tooling/src/mcp_tools/run.rs; crates/engine-tooling/src/mcp_tools/screenshot.rs:20 |
| External-change conflict protection. Save is refused when the manifest or scene changed on disk, with reload or keep choices | crates/engine-editor/src/portable/disk.rs; crates/engine-project/src/document.rs:562 |
| Native game hot reload from the editor. Compiles new game code while the old game keeps running, with cancel and failure fallback | crates/engine-editor/src/controller.rs:510; crates/engine-editor/src/portable/panels.rs:188 |
| In-editor lightmap bake window. Background bake and removal with progress, cancel and stale-state detection | crates/engine-editor/src/portable/lightmap.rs:336 |
| Logic graph editing and validation. Shared node canvas and MCP tools for behaviour tree, state tree, material and visual script graphs, with coded diagnostics and incomplete-draft export | crates/engine-project-core/src/graphs.rs:91; crates/engine-editor-graph/src/file.rs:244 |
| UI and localization authoring tools. MCP UI tree inspect, edit and preview, and locale message editing with pseudo-locale preview | crates/engine-mcp/src/tools/ui.rs; crates/engine-mcp/src/tools/locale.rs |
| Project launcher with recent projects. Native open dialog and recent manifest list | crates/engine-editor/src/portable/launcher.rs; crates/engine-editor/src/portable/recent.rs |
