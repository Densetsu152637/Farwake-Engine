# Platforms and XR

[All areas](README.md)

## Desktop

| ID | Feature | Unreal | Unity | Farwake | Evidence or gap |
| --- | --- | --- | --- | --- | --- |
| plt-001 | [Windows player target](https://docs.unity.com/en-us/engine/6000.0/manual/platform-specific/windows). Build and ship games as native Windows desktop applications. | Windows platform | Windows Standalone | present | crates/engine-platform/src/lib.rs:73; crates/engine-tooling/src/packaging.rs:124 |
| plt-002 | [Windows on Arm](https://dev.epicgames.com/documentation/en-us/unreal-engine/sharing-and-releasing-projects-for-unreal-engine). Build and run projects natively on Arm64 Windows machines. | Windows ARM64 Support | - | partial | Never built or tested on Windows Arm64; no CI, no Steam library |
| plt-003 | [macOS target](https://docs.unity.com/en-us/engine/6000.0/manual/platform-specific). Build and ship games for Apple Mac computers. | Mac platform | macOS platform | present | crates/engine-tooling/src/packaging.rs:279 package_app; .github/workflows/ci.yml:594 |
| plt-004 | [Linux target](https://dev.epicgames.com/documentation/unreal-engine/linux-development-requirements-for-unreal-engine). Build and ship games that run natively on Linux distributions. | Linux platform | Linux platform | present | crates/engine-platform/src/lib.rs:75; crates/engine-tooling/src/packaging/appimage.rs; .github/workflows/ci.yml:529 |
| plt-005 | [Linux cross-compilation from Windows](https://dev.epicgames.com/documentation/unreal-engine/linux-development-requirements-for-unreal-engine). Compile Linux builds on a Windows machine using a downloadable toolchain. | Cross-compile toolchain | - | missing | Packages are host-native only |
| plt-006 | [Universal Windows Platform](https://docs.unity.com/en-us/engine/6000.0/manual/platform-specific). Package applications for the Universal Windows Platform. | - | Universal Windows Platform | missing | No UWP host or packaging |
| plt-007 | [Selectable graphics APIs per platform](https://docs.unity.com/en-us/engine/6000.0/manual/platform-specific/cross-platform-features/graphics-apis). Choose or override which native graphics API each target platform renders with. | Platform RHI settings | Graphics API settings | present | crates/engine-desktop/src/runner.rs:158-229 ENGINE_RENDER_BACKEND; --render-backend in crates/engine-tooling/src/cli.rs |

## Mobile

| ID | Feature | Unreal | Unity | Farwake | Evidence or gap |
| --- | --- | --- | --- | --- | --- |
| plt-008 | [Android target](https://dev.epicgames.com/documentation/unreal-engine/android-support-for-unreal-engine). Build, sign and publish games for Android phones and tablets. | Android support | Android platform | missing | No mobile host, lifecycle, touch, packaging or signing |
| plt-009 | [iOS and iPadOS target](https://docs.unity.com/en-us/engine/6000.0/manual/platform-specific/iphone). Build and publish games for iPhone and iPad. | iOS, iPadOS support | iOS platform | missing | No iOS host, lifecycle, packaging or signing |
| plt-011 | [Mobile renderer paths](https://dev.epicgames.com/documentation/unreal-engine/mobile-rendering-features-in-unreal-engine). Choose forward, deferred or desktop-class rendering paths suited to mobile GPUs. | Mobile Forward and Deferred shading | URP | missing | No mobile-tuned render path |
| plt-012 | [Mobile frame pacing](https://dev.epicgames.com/documentation/unreal-engine/mobile-rendering-features-in-unreal-engine). Deliver frames at an even cadence on mobile displays. | Frame Pacing for Mobile | - | missing | No mobile host |
| plt-013 | [Thermal and power adaptation](https://docs.unity3d.com/Packages/com.unity.adaptiveperformance@5.1/manual/index.html). Read device thermal and power state and lower quality before the device throttles. | - | Adaptive Performance | missing | No thermal or power adaptation |
| plt-014 | [Split asset delivery for store size limits](https://docs.unity.com/en-us/engine/6000.3/manual/platform-specific/android/developing/application-size-restrictions/play-asset-delivery/asset-packs-in-unity). Split application content into packs so stores' download size limits are met. | Cooking and Chunking | Play Asset Delivery, asset packs | missing | No store asset splitting |
| plt-015 | [On-demand resources](https://docs.unity3d.com/6000.0/Documentation/Manual/ios-ondemand-resources.html). Host assets on the Apple store and download them only when needed. | - | On-demand resources | missing | No on-demand resources |
| plt-016 | [Native platform plug-ins](https://docs.unity.com/en-us/engine/6000.0/manual/platform-specific/android/developing). Call Java, Kotlin, Objective-C or C++ platform code from game code. | Unreal Plugin Language | Android and iOS native plug-ins | partial | Rust/C FFI on desktop only; no Java, Kotlin or Objective-C bridge or plug-in library packaging |
| plt-017 | [Runtime permissions](https://docs.unity.com/en-us/engine/6000.0/manual/platform-specific/android/developing). Declare and request operating-system permissions for protected device features. | - | Android permissions, iOS authorizations | missing | No permission declaration or request API |
| plt-018 | [Deep linking](https://docs.unity.com/en-us/engine/6000.0/manual/platform-specific/cross-platform-features). Open the game at a specific place from a URL or link. | - | Deep linking | missing | No URL handler registration or launch-link delivery |
| plt-019 | [Mobile accessibility support](https://docs.unity.com/en-us/engine/6000.0/manual/platform-specific/cross-platform-features). Make game interfaces usable with mobile operating-system accessibility features. | - | Mobile accessibility | missing | A mobile host and a mobile screen-reader bridge. |

## Living room

| ID | Feature | Unreal | Unity | Farwake | Evidence or gap |
| --- | --- | --- | --- | --- | --- |
| plt-010 | [Apple TV target](https://docs.unity.com/en-us/engine/6000.0/manual/platform-specific). Build and publish games for tvOS set-top devices. | tvOS support | tvOS platform | missing | No tvOS host |

## Device iteration

| ID | Feature | Unreal | Unity | Farwake | Evidence or gap |
| --- | --- | --- | --- | --- | --- |
| plt-020 | [In-editor mobile preview](https://dev.epicgames.com/documentation/unreal-engine/development-tools-for-mobile-applications). Preview how the game looks on a chosen mobile device without building. | Mobile Previewer | Device Simulator | missing | No device resolution or notch preview |
| plt-021 | [Live play to device](https://docs.unity.com/en-us/engine/6000.0/manual/platform-specific/cross-platform-features). Run from the editor while viewing and sending input from a connected device. | Unreal Remote with Remote Session | Unity Remote | missing | No device link |
| plt-022 | [One-click deploy to devices](https://dev.epicgames.com/documentation/en-us/unreal-engine/sharing-and-releasing-projects-for-unreal-engine). Cook, install and launch the current project on a connected target device. | Launching to Devices, Project Launcher | Build And Run | missing | No device deploy |

## Build

| ID | Feature | Unreal | Unity | Farwake | Evidence or gap |
| --- | --- | --- | --- | --- | --- |
| plt-023 | [Per-platform content cooking](https://dev.epicgames.com/documentation/en-us/unreal-engine/sharing-and-releasing-projects-for-unreal-engine). Convert assets into formats optimised for each target platform when packaging. | Content Cooking | Platform build pipeline | missing | No per-target texture or audio conversion at packaging time |
| plt-024 | [Saved per-platform build configurations](https://docs.unity3d.com/6000.0/Documentation/Manual/build-profiles.html). Store several named platform build setups with their own settings and switch between them. | Project Launcher profiles | Build Profiles | missing | Named, saved per-platform package configurations that can be selected. |

## Web

| ID | Feature | Unreal | Unity | Farwake | Evidence or gap |
| --- | --- | --- | --- | --- | --- |
| plt-025 | [Browser target via WebAssembly](https://docs.unity.com/en-us/engine/6000.0/manual/platform-specific/webgl). Build games that run inside a web browser without plug-ins. | Web Platform (WebAssembly) | Web platform | missing | No browser host, input, audio or web packaging |
| plt-026 | [WebGPU rendering](https://dev.epicgames.com/documentation/unreal-engine/unreal-engine-5-9-release-notes). Render browser builds through the modern WebGPU graphics API. | Web Platform (WebGPU) | WebGPU | missing | No browser rendering |
| plt-027 | [Browser scripting interop](https://docs.unity.com/en-us/engine/6000.0/manual/platform-specific/webgl/develop). Call JavaScript from game code and receive calls back from the page. | - | Browser scripting interaction | missing | No JavaScript interop |
| plt-028 | [Browser asset caching](https://docs.unity.com/en-us/engine/6000.0/manual/platform-specific/webgl/develop). Cache downloaded web build data in the browser for faster later loads. | - | Web caching | missing | No browser asset cache |
| plt-029 | [Social instant-game publishing](https://docs.unity3d.com/6000.3/Documentation/Manual/instant-games.html). Publish web builds as instant games inside a social network. | - | Facebook Instant Games | missing | No web builds |

## Consoles

| ID | Feature | Unreal | Unity | Farwake | Evidence or gap |
| --- | --- | --- | --- | --- | --- |
| plt-030 | [PlayStation targets](https://docs.unity3d.com/6000.0/Documentation/Manual/PlatformSpecific.html). Ship games on Sony consoles, for registered developers only. | PlayStation platform support | PlayStation platform modules | missing | No console host or SDK integration |
| plt-031 | [Xbox targets](https://dev.epicgames.com/documentation/en-us/unreal-engine/xbox-development-in-unreal-engine). Ship games on Microsoft consoles, for registered developers only. | Xbox Development | Xbox platform modules (GDK) | missing | No console host or SDK integration |
| plt-032 | [Nintendo Switch targets](https://dev.epicgames.com/documentation/unreal-engine/development-for-nintendo-switch-in-unreal-engine). Ship games on Nintendo Switch hardware, for registered developers only. | Nintendo Switch Development | Nintendo Switch platform module | missing | No console host or SDK integration |
| plt-033 | [TV safe zone preview](https://dev.epicgames.com/documentation/en-us/unreal-engine/sharing-and-releasing-projects-for-unreal-engine). Visualise television title-safe areas to keep interface elements on screen. | TV Safe Zone Debugging | - | missing | No safe-zone overlay or safe-area API |

## Embedded targets

| ID | Feature | Unreal | Unity | Farwake | Evidence or gap |
| --- | --- | --- | --- | --- | --- |
| plt-034 | [Embedded Linux and QNX](https://docs.unity.com/en-us/engine/6000.0/manual/platform-specific/embedded-systems). Deploy to embedded and automotive operating systems. | - | Embedded Linux, QNX | missing | No embedded targets or KMS/DRM host |

## Server

| ID | Feature | Unreal | Unity | Farwake | Evidence or gap |
| --- | --- | --- | --- | --- | --- |
| plt-035 | [Dedicated server build](https://docs.unity.com/en-us/engine/6000.0/manual/platform-specific/dedicated-server). Build a server executable stripped of rendering and client content for hosting multiplayer. | Server build target | Dedicated Server platform | partial | No dedicated-server package target that strips renderer and client content |
| plt-036 | [Headless run mode](https://docs.unity.com/en-us/engine/6000.0/manual/platform-specific/dedicated-server). Run a normal desktop build without a window or graphics for automation or servers. | - | Desktop headless mode | partial | An unbounded headless run paced to real time, stopped by a signal or shutdown request, usable as a server. |

## Embedding

| ID | Feature | Unreal | Unity | Farwake | Evidence or gap |
| --- | --- | --- | --- | --- | --- |
| plt-038 | [Shared engine instance across surfaces](https://dev.epicgames.com/documentation/unreal-engine/android-single-instance-service-overview-for-unreal-engine). One engine service renders multiple views into several host app surfaces at once. | Android Single Instance Service | - | missing | No one-runtime multi-surface hosting |

## Remote streaming

| ID | Feature | Unreal | Unity | Farwake | Evidence or gap |
| --- | --- | --- | --- | --- | --- |
| plt-039 | [Stream rendered game to browsers](https://dev.epicgames.com/documentation/unreal-engine/pixel-streaming-in-unreal-engine). Run the game remotely and send video and audio to web browsers over WebRTC. | Pixel Streaming | Unity Render Streaming | missing | No streaming of a running game |
| plt-040 | [Remote input from streaming viewers](https://docs.unity3d.com/Packages/com.unity.renderstreaming@3.1/manual/index.html). Accept mouse, keyboard, touch and gamepad input sent back from browser viewers. | Pixel Streaming | Render Streaming remote control | missing | No streamed-viewer input |
| plt-041 | [Streaming signalling and matchmaking servers](https://dev.epicgames.com/documentation/unreal-engine/pixel-streaming-in-unreal-engine). Ready-made signalling, matchmaking and forwarding servers for hosting streamed sessions. | Pixel Streaming Infrastructure | - | missing | No streaming signalling or forwarding servers |
| plt-042 | [Remote editor streaming](https://dev.epicgames.com/documentation/unreal-engine/pixel-streaming-in-unreal-engine). Stream and control the editor itself from a remote browser. | Pixel Streaming in Editor | - | missing | No remote editor streaming |

## XR core

| ID | Feature | Unreal | Unity | Farwake | Evidence or gap |
| --- | --- | --- | --- | --- | --- |
| plt-043 | [OpenXR runtime support](https://docs.unity3d.com/Packages/com.unity.xr.openxr@1.14/manual/index.html). Target many headsets through the vendor-neutral OpenXR standard. | OpenXR plugin | OpenXR Plugin | partial | Standalone crate, not in the facade or desktop runner; game scene not rendered in headset; unverified on hardware |
| plt-044 | [XR provider plug-in architecture](https://docs.unity.com/en-us/engine/6000.0/manual/xr/support/support-packages). Swap device-specific XR backends behind one engine interface. | OpenXR vendor extension plugins | XR Plug-in Management | missing | No swappable XR backend interface |
| plt-045 | [Apple Vision Pro support](https://docs.unity3d.com/Packages/com.unity.polyspatial.visionos@2.0/manual/index.html). Build immersive and windowed applications for visionOS headsets. | Apple Vision Pro support | visionOS XR, PolySpatial | missing | No visionOS target |
| plt-046 | [Android XR support](https://docs.unity3d.com/Packages/com.unity.xr.androidxr-openxr@1.5/manual/index.html). Target Android XR headsets with their device-specific features. | - | Unity OpenXR: Android XR | missing | No Android host |
| plt-047 | [Console VR headsets](https://dev.epicgames.com/documentation/unreal-engine/supported-xr-devices-in-unreal-engine). Develop for console-attached virtual reality headsets under platform agreements. | PSVR and PSVR2 support | PlayStation VR plug-in | missing | No console support |

## XR input

| ID | Feature | Unreal | Unity | Farwake | Evidence or gap |
| --- | --- | --- | --- | --- | --- |
| plt-048 | [Motion controller tracking and input](https://dev.epicgames.com/documentation/unreal-engine/making-interactive-xr-experiences-in-unreal-engine). Track handheld controllers and map their buttons through per-device interaction profiles. | Motion Controller Component | OpenXR interaction profiles | partial | Game must drive its own XrSession; no engine host attaches it; four profiles only |
| plt-049 | [Runtime controller models](https://dev.epicgames.com/documentation/unreal-engine/unreal-engine-5-9-release-notes). Load and display the correct 3D model of the connected controller. | OpenXR Render Model plugin | - | missing | No runtime controller meshes |
| plt-050 | [Extra body trackers](https://dev.epicgames.com/documentation/unreal-engine/developing-for-headmounted-experiences-with-openxr-in-unreal-engine). Read poses from additional wearable or object trackers. | OpenXRViveTracker | - | missing | No extra tracker poses |
| plt-051 | [Hand joint tracking](https://docs.unity3d.com/Packages/com.unity.xr.hands@1.5/manual/index.html). Track each hand's joint positions and use bare hands as input. | OpenXRHandTracking | XR Hands | missing | No hand joints |
| plt-052 | [Hand pose gesture recognition](https://docs.unity3d.com/Packages/com.unity.xr.hands@1.5/manual/index.html). Detect pinches and authored static hand poses as game actions. | - | XR Hands gestures | missing | No hand gesture actions |
| plt-053 | [Eye gaze tracking](https://docs.unity3d.com/Packages/com.unity.xr.openxr@1.14/manual/index.html). Read where the player is looking for interaction or rendering. | OpenXREyeTracker | OpenXR Eye Gaze Interaction | missing | No gaze pose |

## XR interaction

| ID | Feature | Unreal | Unity | Farwake | Evidence or gap |
| --- | --- | --- | --- | --- | --- |
| plt-054 | [Grab, hover and select framework](https://docs.unity3d.com/Packages/com.unity.xr.interaction.toolkit@3.0/manual/index.html). Reusable interactor and interactable components for picking up and using virtual objects. | VR Template grab components | XR Interaction Toolkit | missing | No grab, hover or select components |
| plt-055 | [VR locomotion](https://docs.unity3d.com/Packages/com.unity.xr.interaction.toolkit@3.0/manual/index.html). Built-in movement methods for travelling through virtual spaces. | VR Template locomotion | XR Interaction Toolkit locomotion | missing | No VR movement methods or comfort options |
| plt-056 | [XR controller haptics](https://docs.unity3d.com/Packages/com.unity.xr.interaction.toolkit@3.0/manual/index.html). Vibrate controllers to give touch feedback for interactions. | Force feedback on motion controllers | XR Interaction Toolkit haptics | partial | Needs a game-written XR host to drain requests; unverified on hardware |
| plt-057 | [World-space XR user interface](https://dev.epicgames.com/documentation/unreal-engine/design-user-interfaces-for-xr-experiences-in-unreal-engine). Place interactive UI panels in the 3D world and operate them with controllers. | Widget Interaction, XR UI | XR Interaction Toolkit UI | partial | No XR controller ray pointer to operate panels and no headset scene rendering |

## XR tooling

| ID | Feature | Unreal | Unity | Farwake | Evidence or gap |
| --- | --- | --- | --- | --- | --- |
| plt-058 | [XR device simulation in editor](https://docs.unity3d.com/Packages/com.unity.xr.interaction.toolkit@3.0/manual/index.html). Test headset and AR interactions with keyboard and mouse, without hardware. | - | XR Device Simulator, XR Simulation | partial | No simulated headset or controller poses from keyboard and mouse; no AR simulation |
| plt-059 | [Desktop spectator view](https://dev.epicgames.com/documentation/unreal-engine/sharing-xr-experiences-in-unreal-engine). Show onlookers a separate monitor view of what the headset wearer does. | VR Spectator Screen | - | partial | One-eye mirror in a custom XR host only; no separate spectator camera |
| plt-060 | [In-VR scene scouting](https://dev.epicgames.com/documentation/en-us/unreal-engine/developing-for-xr-experiences-in-unreal-engine). Explore and arrange scenes from inside a headset during content creation. | Virtual Scouting | - | missing | No in-headset editing |

## XR rendering

| ID | Feature | Unreal | Unity | Farwake | Evidence or gap |
| --- | --- | --- | --- | --- | --- |
| plt-064 | [Compositor layers](https://docs.unity3d.com/Packages/com.unity.xr.compositionlayers@2.0/manual/index.html). Composite quads or video separately from the scene for sharper text and UI. | Stereo Layers | XR Composition Layers | missing | No compositor quad or video layers |
| plt-065 | [Application frame synthesis](https://docs.unity3d.com/Packages/com.unity.xr.androidxr-openxr@1.5/manual/index.html). Render at reduced rate while the runtime synthesises intermediate headset frames. | - | Application SpaceWarp | missing | No application space warp |
| plt-066 | [Skip hidden stereo screen regions](https://docs.unity3d.com/Packages/com.unity.xr.androidxr-openxr@1.5/manual/index.html). Avoid shading parts of the eye buffers that the wearer cannot see. | - | Multiview Render Regions | missing | No hidden-area stencil |
| plt-067 | [Headset refresh rate selection](https://docs.unity3d.com/Packages/com.unity.xr.meta-openxr@2.1/manual/index.html). Query supported display refresh rates and request one at runtime. | - | Display Utilities | missing | No headset refresh rate query or request |

## Passthrough

| ID | Feature | Unreal | Unity | Farwake | Evidence or gap |
| --- | --- | --- | --- | --- | --- |
| plt-068 | [Passthrough mixed reality](https://dev.epicgames.com/documentation/unreal-engine/BlueprintAPI/OpenXR/Passthrough/SetEnvironmentBlendMode). Blend virtual content over a camera view of the player's real surroundings. | OpenXR Environment Blend Mode | AR Foundation camera on headsets | missing | No passthrough or alpha blend selection |
| plt-069 | [Play boundary control](https://docs.unity3d.com/Packages/com.unity.xr.meta-openxr@2.1/manual/index.html). Suppress or manage the headset's safety boundary display in mixed reality. | - | Boundary visibility | missing | No boundary control |

## AR

| ID | Feature | Unreal | Unity | Farwake | Evidence or gap |
| --- | --- | --- | --- | --- | --- |
| plt-070 | [Cross-platform AR framework](https://dev.epicgames.com/documentation/unreal-engine/developing-for-handheld-augmented-reality-experiences-in-unreal-engine). One API for handheld augmented reality on both major mobile AR systems. | Handheld AR (ARCore, ARKit) | AR Foundation | missing | No AR support |
| plt-071 | [Plane detection](https://docs.unity3d.com/Packages/com.unity.xr.arfoundation@6.0/manual/index.html). Find flat real surfaces to place virtual objects on. | AR Plane Detection | AR Plane Manager | missing | No AR support |
| plt-072 | [AR ray casting](https://docs.unity3d.com/Packages/com.unity.xr.arfoundation@6.0/manual/index.html). Cast rays against detected real-world features for placement and picking. | AR hit testing | AR Raycast Manager | missing | No AR support |
| plt-073 | [World anchors](https://dev.epicgames.com/documentation/unreal-engine/sharing-xr-experiences-in-unreal-engine). Pin virtual content to fixed real-world points that stay stable as tracking updates. | ARPins | Anchors | missing | No anchors |
| plt-074 | [Persistent and shared cloud anchors](https://dev.epicgames.com/documentation/unreal-engine/sharing-xr-experiences-in-unreal-engine). Save anchors and share them so several devices see content in one place. | ARPins cloud anchors, OpenXR persistent spatial anchors | - | missing | No shared anchors |
| plt-075 | [Geographic location anchors](https://dev.epicgames.com/documentation/unreal-engine/developing-for-handheld-augmented-reality-experiences-in-unreal-engine). Place content at real GPS locations using imagery-assisted positioning. | ARKit Geotracking | - | missing | No geographic anchors |
| plt-076 | [Image tracking](https://docs.unity3d.com/Packages/com.unity.xr.arfoundation@6.0/manual/index.html). Recognise known 2D images and attach content to them. | Augmented Images | AR Tracked Image Manager | missing | No image tracking |
| plt-077 | [3D object tracking](https://docs.unity3d.com/Packages/com.unity.xr.arfoundation@6.0/manual/index.html). Recognise and follow known physical objects. | - | AR Tracked Object Manager | missing | No object tracking |
| plt-078 | [Face tracking](https://dev.epicgames.com/documentation/unreal-engine/developing-for-handheld-augmented-reality-experiences-in-unreal-engine). Detect faces and their feature points for effects or performance capture. | AR Facial Tracking, Live Link Face | AR Face Manager | missing | No face tracking |
| plt-079 | [Body tracking](https://docs.unity3d.com/Packages/com.unity.xr.arfoundation@6.0/manual/index.html). Detect and follow a real person's body skeleton. | - | AR Human Body Manager | missing | No body tracking |
| plt-080 | [Environment occlusion](https://docs.unity3d.com/Packages/com.unity.xr.arfoundation@6.0/manual/index.html). Let real objects and people hide virtual content behind them. | Object and People Occlusion | AR Occlusion Manager | missing | No real-world occlusion |
| plt-081 | [Environment meshing](https://docs.unity3d.com/Packages/com.unity.xr.arfoundation@6.0/manual/index.html). Generate geometry of the surrounding room for physics and rendering. | - | AR Mesh Manager | missing | No room meshing |
| plt-082 | [Real-world lighting estimation](https://docs.unity3d.com/Packages/com.unity.xr.arfoundation@6.0/manual/index.html). Estimate real lighting and reflections so virtual objects blend in. | AR Environment Probe | Light estimation, Environment Probes | missing | No lighting estimation |
| plt-083 | [Point clouds and 3D bounding boxes](https://docs.unity3d.com/Packages/com.unity.xr.arfoundation@6.0/manual/index.html). Expose tracked feature points and boxes around detected real objects. | - | AR Point Cloud and Bounding Box Managers | missing | No tracked points or boxes |

## Platform services

| ID | Feature | Unreal | Unity | Farwake | Evidence or gap |
| --- | --- | --- | --- | --- | --- |
| plt-084 | [Unified online services interface](https://dev.epicgames.com/documentation/unreal-engine/online-services-in-unreal-engine). One game-side API over several platform and store online backends. | Online Services, Online Subsystem | Platform Toolkit | partial | Only lobbies are bridged; no single API over achievements, identity and other services across stores |
| plt-085 | [Player sign-in and identity](https://docs.unity.com/ugs/manual/overview/manual/unity-gaming-services-home). Authenticate players with platform, anonymous or custom accounts. | Auth Interface | Unity Authentication | partial | Steam or self-supplied identity only; no anonymous or custom account service |
| plt-087 | [Leaderboards](https://docs.unity.com/ugs/manual/overview/manual/unity-gaming-services-home). Submit scores and query global or friend rankings. | Leaderboards Interface | Unity Leaderboards | missing | No leaderboard upload or query |
| plt-089 | [Friends and presence](https://dev.epicgames.com/documentation/unreal-engine/online-services-in-unreal-engine). Manage friends and blocks and show what others are currently playing. | Social and Presence Interfaces | Unity Friends | partial | No friends list, blocks or presence queries; no public runtime rich presence setter on SteamSession |
| plt-090 | [Lobbies, sessions and matchmaking](https://docs.unity.com/ugs/manual/overview/manual/unity-gaming-services-home). Create, find and join multiplayer sessions through platform or cloud services. | Lobbies and Sessions Interfaces | Lobby, Matchmaker | present | crates/engine-online/src/lobby.rs, matchmaking.rs, bin/engine-online-server.rs; crates/engine-steam/src/lobby.rs:134, real_lobby.rs |
| plt-091 | [Voice and text chat](https://docs.unity.com/ugs/manual/overview/manual/unity-gaming-services-home). In-game voice and text communication through a hosted service. | EOS Voice Chat | Vivox | partial | Voice over the game session only; no text chat or hosted chat service |
| plt-092 | [Cloud saves](https://docs.unity.com/ugs/manual/overview/manual/unity-gaming-services-home). Store player save files or data online and share them across devices. | User File Interface | Cloud Save | present | crates/engine-steam/src/cloud.rs:99 sync_all, :145 push_slot (Steam Cloud) |
| plt-093 | [Cross-platform local save API](https://docs.unity3d.com/Packages/com.unity.platformtoolkit@1.0/manual/index.html). Read and write save data through each platform's required storage system. | Save Game system | Platform Toolkit save systems | present | crates/engine-project-core/src/persistence/mod.rs:67 PersistenceStore, :479 save, :567 save_settings |
| plt-094 | [User privilege checks](https://dev.epicgames.com/documentation/unreal-engine/online-services-in-unreal-engine). Ask whether an account may play online, cross-play or chat. | Privileges Interface | - | missing | No account privilege checks |
| plt-095 | [Platform overlay UI](https://dev.epicgames.com/documentation/unreal-engine/online-services-in-unreal-engine). Open the platform's built-in friends, profile or store screens from the game. | External UI Interface | - | partial | No public SteamSession method for game code to open the overlay; Steam only |

## Live operations

| ID | Feature | Unreal | Unity | Farwake | Evidence or gap |
| --- | --- | --- | --- | --- | --- |
| plt-096 | [Server-hosted title files and remote config](https://docs.unity.com/ugs/manual/overview/manual/unity-gaming-services-home). Change game configuration or files from a backend without shipping an update. | Title File Interface | Remote Config, Game Overrides | missing | No backend-hosted files or configuration |
| plt-097 | [Serverless game logic](https://docs.unity.com/ugs/manual/overview/manual/unity-gaming-services-home). Run trusted server-side game code on hosted infrastructure, on events or schedules. | - | Cloud Code, Triggers | missing | No hosted server logic |

## Monetization

| ID | Feature | Unreal | Unity | Farwake | Evidence or gap |
| --- | --- | --- | --- | --- | --- |
| plt-098 | [In-app purchases](https://dev.epicgames.com/documentation/unreal-engine/mobile-platform-integrations-in-unreal-engine). Sell consumables, unlocks and subscriptions through platform stores with one API. | In-App Purchases, Commerce Interface | Unity IAP | missing | No purchase or DLC ownership API |
| plt-099 | [Virtual economy backend](https://docs.unity.com/ugs/manual/overview/manual/unity-gaming-services-home). Manage currencies, inventory and virtual purchases on a server. | - | Unity Economy | missing | No server-side economy |
| plt-100 | [In-game advertising](https://dev.epicgames.com/documentation/unreal-engine/mobile-platform-integrations-in-unreal-engine). Show banner, interstitial and other adverts to earn revenue. | In-Game Ads (AdMob, Android) | Unity Ads SDK | missing | No advertising |
| plt-101 | [Ad mediation](https://docs.unity.com/en-us/grow/levelplay/sdk/unity/mediation-networks). Let several ad networks compete to fill each advert slot. | - | LevelPlay | missing | No ad mediation |

## Notifications

| ID | Feature | Unreal | Unity | Farwake | Evidence or gap |
| --- | --- | --- | --- | --- | --- |
| plt-102 | [Local notifications](https://docs.unity3d.com/Packages/com.unity.mobile.notifications@2.3/manual/index.html). Schedule one-off or repeating device notifications from the game. | Local Notifications | Mobile Notifications | missing | No OS notification scheduling |
| plt-103 | [Remote push notifications](https://docs.unity.com/ugs/manual/overview/manual/unity-gaming-services-home). Register devices and receive server-sent messages while the game is closed. | Register for Remote Notifications | Push Notifications | missing | No push registration or delivery |

## Mobile sensors

| ID | Feature | Unreal | Unity | Farwake | Evidence or gap |
| --- | --- | --- | --- | --- | --- |
| plt-104 | [Motion sensors](https://docs.unity3d.com/Packages/com.unity.inputsystem@1.11/manual/Sensors.html). Read accelerometer, gyroscope, gravity and orientation data for tilt controls. | Input Motion State | Input System sensors | missing | No motion sensor data, including gamepad gyro |
| plt-105 | [Environmental and activity sensors](https://docs.unity3d.com/Packages/com.unity.inputsystem@1.11/manual/Sensors.html). Read compass field, light, pressure, proximity, temperature, humidity and step counts. | - | Input System sensors | missing | No sensor access |
| plt-106 | [Foldable hinge angle](https://docs.unity3d.com/Packages/com.unity.inputsystem@1.11/manual/Sensors.html). Read the hinge angle of folding devices to adapt the layout. | - | HingeAngle | missing | No foldable support |

## Threading

| ID | Feature | Unreal | Unity | Farwake | Evidence or gap |
| --- | --- | --- | --- | --- | --- |
| plt-107 | [Task graph with dependencies](https://dev.epicgames.com/documentation/unreal-engine/tasks-systems-in-unreal-engine). Schedule small work units across worker threads with prerequisites and priorities. | Tasks System | C# Job System | partial | No ad hoc task graph with per-task prerequisites and priorities for game code; dependencies only via system ordering |
| plt-108 | [Parallel for loops](https://dev.epicgames.com/documentation/en-us/unreal-engine/API/Runtime/Core/ParallelFor). Split a loop's iterations across worker threads with a tunable batch size. | ParallelFor | IJobParallelFor | present | Cargo.toml:15,18 bevy multi_threaded (Query::par_iter batching); crates/engine-core/src/swarm.rs:68-85 |
| plt-109 | [Serialised task pipes](https://dev.epicgames.com/documentation/unreal-engine/tasks-systems-in-unreal-engine). Chain tasks so they use a shared resource one at a time without locks. | Tasks System Pipes | - | missing | No serialised task chain primitive |
| plt-110 | [Async and await in game code](https://docs.unity.com/en-us/engine/6000.0/manual/scripting/programming-distribute-work-threads/async-await-support). Write non-blocking code that hops between main and background threads. | - | Awaitable | partial | No helper to await and resume on the main thread; bevy_tasks not re-exported by the facade |
| plt-111 | [Coroutines across frames](https://docs.unity.com/en-us/engine/6000.0/manual/scripting/programming-distribute-work-threads). Split long work over several frames with resumable functions. | - | Coroutines | present | crates/engine-script/src/graph/vm.rs:509,654 latent wait node |

## Compilers

| ID | Feature | Unreal | Unity | Farwake | Evidence or gap |
| --- | --- | --- | --- | --- | --- |
| plt-112 | [Optimising compiler for gameplay code](https://docs.unity3d.com/Packages/com.unity.burst@1.8/manual/index.html). Compile a restricted high-performance language subset to fast vectorised native code. | - | Burst | present | gameplay is a native Rust crate built by LLVM: crates/engine-tooling/src/compiler/cargo.rs BASELINE_TRIPLES; .cargo/config.toml x86-64-v3 |
| plt-113 | [Explicit SIMD intrinsics](https://docs.unity3d.com/Packages/com.unity.burst@1.8/manual/csharp-burst-intrinsics-processors.html). Write processor vector instructions directly or through portable vector types. | VectorRegister math | Burst intrinsics, Unity.Mathematics | present | native Rust game crates can use std::arch and glam (re-exported at crates/engine-core/src/lib.rs:31); baseline crates/engine-cpu/src/baseline.rs:20 |
| plt-114 | [Ahead-of-time native script builds](https://docs.unity3d.com/6000.7/Documentation/Manual/il2cpp-introduction.html). Convert managed game code to native code for platforms and performance. | Native C++ compilation | IL2CPP | present | game code is ahead-of-time native Rust: crates/engine-tooling/src/compiler.rs; docs/desktop-packaging.md packaged runtime needs no Cargo |

## Scalability

| ID | Feature | Unreal | Unity | Farwake | Evidence or gap |
| --- | --- | --- | --- | --- | --- |
| plt-115 | [Quality level presets](https://dev.epicgames.com/documentation/unreal-engine/scalability-reference-for-unreal-engine). Named quality tiers, set per platform, that players or code can switch. | Scalability Settings | Quality Settings | missing | No named graphics tiers switchable by player or code |
| plt-116 | [Per-feature scalability groups](https://dev.epicgames.com/documentation/unreal-engine/scalability-reference-for-unreal-engine). Independently tune view distance, shadows, textures, effects and foliage density tiers. | Scalability groups | - | partial | Per-component options only; no grouped tiers for view distance, shadows, textures, effects, foliage density or a single runtime switch |
| plt-117 | [Device profiles](https://dev.epicgames.com/documentation/en-us/unreal-engine/sharing-and-releasing-projects-for-unreal-engine). Apply settings automatically according to the detected device model or hardware. | Device Profiles | - | missing | No hardware-based settings selection |
| plt-118 | [Resolution scaling](https://docs.unity.com/en-us/engine/6000.5/manual/cameras/resolution-scale/dynamic-resolution/control). Render the 3D scene below display resolution, fixed or dynamically, then upscale. | Screen Percentage | Dynamic Resolution | partial | Preset scales only; no arbitrary percentage or dynamic resolution; 3D only |
| plt-119 | [Significance and animation budgeting](https://dev.epicgames.com/documentation/unreal-engine/performance-and-optimization-for-mobile-in-unreal-engine). Throttle less important objects and animation to stay within a CPU budget. | Significance Manager, Animation Budget Allocator | - | partial | No significance manager, animation update throttling or CPU budget |

## Added in review

| ID | Feature | Unreal | Unity | Farwake | Evidence or gap |
| --- | --- | --- | --- | --- | --- |
| plt-120 | [Application lifecycle events](Unity Scripting API: MonoBehaviour.OnApplicationPause; Unreal API: FCoreDelegates). Notify game code of suspend, resume, focus loss, low memory and termination. | Application lifecycle delegates (FCoreDelegates) | OnApplicationPause, OnApplicationFocus, Application.lowMemory | partial | No game-facing suspend, resume, low-memory or termination events, and no close-request veto or hook. Focus loss is only a polled flag. |
| plt-121 | [Screen safe area and orientation API](Unity Scripting API: Screen). Query notches and cutouts and control device orientation at runtime. | Safe Zone widget, mobile orientation settings | Screen.safeArea, Screen.orientation, Screen.cutouts | missing | Safe area and orientation queries; of little use for desktop |
| plt-122 | [On-screen virtual keyboard](Unity Scripting API: TouchScreenKeyboard; Unreal UMG text input docs). Open the platform's software keyboard for text entry on mobile and consoles. | Platform virtual keyboard for text widgets | TouchScreenKeyboard | missing | Software keyboard request (Steam gamepad text input or OS keyboard) |
| plt-123 | [Mobile device vibration and haptics](Unity Scripting API: Handheld.Vibrate). Vibrate a phone or tablet for feedback. | Mobile haptics / force feedback | Handheld.Vibrate | missing | No phone or tablet vibration. |
| plt-124 | [Frame rate cap and VSync control](Unity Scripting API: Application.targetFrameRate; Unreal Game User Settings). Set a target frame rate and presentation mode per platform or at runtime. | t.MaxFPS, r.VSync, frame rate limit user setting | Application.targetFrameRate, QualitySettings.vSyncCount | partial | No target frame rate cap. |
| plt-125 | [Downloadable content delivery and patching](Unreal docs: ChunkDownloader; Unity Gaming Services: Cloud Content Delivery). Host content on a CDN and download updated or optional packs at runtime. | ChunkDownloader plugin | Cloud Content Delivery with Addressables | missing | Hosted pack download, versioning and patching (Steam depots cover Steam titles) |
| plt-126 | [Crash reporting](Unreal docs: Crash Reporting; Unity docs: Cloud Diagnostics). Capture crashes on players' machines with stack data and send them for diagnosis. | Crash Reporter | Cloud Diagnostics | missing | Crash capture with stack data and sending it for diagnosis (same gap as net-124) |
| plt-127 | [Gameplay analytics](Unreal docs: In-Game Analytics; Unity Gaming Services: Analytics). Record custom events and send them to an analytics backend. | Analytics providers interface | Unity Analytics | missing | No custom event recording or analytics backend sending. |
| plt-128 | [Anti-cheat integration](Epic Online Services: Anti-Cheat interfaces). Protect multiplayer games with a platform anti-cheat service. | Online Services anti-cheat (Easy Anti-Cheat via EOS) | - | not-applicable | Third-party vendor service; no integration. |
| plt-129 | [User-generated content and mod sharing](Unity Gaming Services: User Generated Content; Steamworks: Workshop). Publish, browse and download player-made content through a platform service (the engine has Steam Workshop code in crates/engine-steam/src/workshop.rs). | Platform SDK plugins such as Steam UGC | UGC service | present | crates/engine-steam/src/workshop.rs:395-598 UgcService create/submit/query/subscribe/download; docs/steam.md:586-634; content mounts docs/asset-pipeline.md:217,326 |
| plt-130 | [XR depth submission for reprojection](Unity OpenXR Plugin manual: project configuration; OpenXR XR_KHR_composition_layer_depth). Submit eye depth buffers so the headset compositor can reproject more accurately (docs/xr.md:297 says it is absent). | OpenXR depth layer submission | OpenXR Depth Submission Mode | missing | Eye depth swapchains and depth layer submission |

## Only in Farwake

Capabilities found in the source that the lists above do not name.

| Feature | Evidence |
| --- | --- |
| Hybrid-core thread affinity. Project and player selectable task pool affinity (auto, performance, efficiency, physical, count) with CPU topology detection | crates/engine-cpu/src/plan.rs; crates/engine-project-core/src/threading.rs:16,76; docs/threading.md |
| Optional render thread. Manifest threading.render_thread runs rendering on its own thread | crates/engine-desktop/src/runner/render_thread.rs; crates/engine-project-core/src/threading.rs:101-120 |
| CPU baseline start-up check. Rejects CPUs without AVX2/FMA with a clear message | crates/engine-cpu/src/baseline.rs:107 |
| Distribution package formats. dir, zip, tar.gz, AppImage, universal signed macOS app and SteamPipe depot output | crates/engine-tooling/src/packaging.rs:124-279; crates/engine-tooling/src/packaging/depot.rs; packaging/appimage.rs |
| Steam Input. Controller action sets and layouts through Steam | crates/engine-steam/src/input.rs:45,120; real_input.rs |
| Steam Workshop and content roots. UGC publishing, subscription and mounting subscribed content | crates/engine-steam/src/workshop.rs; real_ugc.rs |
| Steam Networking Sockets transport. Game transport over Steam | crates/engine-steam/src/transport.rs; net.rs |
| Self-hosted online control plane and NAT relay. Own lobby, matchmaking and host migration server plus NAT traversal and relay without a vendor service | crates/engine-online/src/bin/engine-online-server.rs; crates/engine-online/src/migration.rs; crates/engine-net-nat/src |
| Agent and CI headless automation. JSON CLI and MCP server with headless runs, scripted input and events, offscreen screenshots | crates/engine-tooling/src/cli.rs; crates/engine-tooling/src/mcp_tools/run.rs:20; crates/engine-tooling/src/runtime_entry/screenshot.rs:20 |
| Platform capability report. engine platform command and HostPlatform::require report implemented host paths and limitations | crates/engine-platform/src/lib.rs |
