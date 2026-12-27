# Audio and media

[All areas](README.md)

## Sources

| ID | Feature | Unreal | Unity | Farwake | Evidence or gap |
| --- | --- | --- | --- | --- | --- |
| aud-001 | [Positional sound sources](https://docs.unity.com/en-us/engine/6000.0/manual/audio/reference/class-audio-source/source-reference). Emitters attached to world objects play clips with per-source volume, pitch, loop and playback control. | Audio Component, Ambient Sound actor | Audio Source | present | crates/engine-project-core/src/acoustics/audio_components.rs:80 (engine.AudioEmitter); crates/engine-project/src/audio.rs:259; crates/engine-audio/src/sources.rs:196 |
| aud-002 | [Listener placement control](https://dev.epicgames.com/documentation/unreal-engine/spatialization-overview-in-unreal-engine). A listener, usually on the camera, defines the point and orientation from which sounds are heard. | Audio listener; attenuation and panning can be split | Audio Listener | present | crates/engine-project-core/src/acoustics/audio_components.rs:219; crates/engine-project/src/audio.rs:230; crates/engine-audio/src/mixer/control.rs:243 |
| aud-003 | [Multichannel 2D playback and panning](https://dev.epicgames.com/documentation/unreal-engine/sound-attenuation-in-unreal-engine). Non-spatialized mono, stereo and surround sounds play flat, with stereo pan and channel up or downmixing. | Non-spatialized playback, mono upmix method | Stereo Pan, Spatial Blend | partial | No surround input or output, no explicit stereo pan control, no up/downmix beyond mono/stereo |
| aud-004 | [Audio file import](https://docs.unity.com/en-us/engine/6000.0/manual/audio/reference/class-audio-clip). Common audio formats are imported into engine sound assets with configurable sample rate and channel layout. | Sound Wave import | Audio Clip import | present | crates/engine-audio/Cargo.toml:15; crates/engine-audio/src/decode.rs:664 |
| aud-005 | [Compression format and quality selection](https://docs.unity.com/en-us/engine/6000.0/manual/audio/files/compression). Per-asset and per-platform choice of PCM, ADPCM or lossy codecs with adjustable quality. | Bink Audio, ADPCM, PCM and platform codecs | PCM, ADPCM, Vorbis, MP3 | missing | No per-asset or per-platform codec or quality choice |
| aud-006 | [Force-to-mono and peak normalization on import](https://docs.unity.com/en-us/engine/6000.0/manual/audio/reference/class-audio-clip). Import options downmix multichannel audio and normalize peaks to save memory and even loudness. | - | Force To Mono, Normalize | missing | No import options |
| aud-007 | [Waveform editing in editor](https://dev.epicgames.com/documentation/unreal-engine/waveform-editor-quick-start-in-unreal-engine). Trim, fade and process imported audio inside the editor without an external tool. | Waveform Editor | - | missing | No waveform view or editing |
| aud-008 | [Tracker module music playback](https://docs.unity.com/en-us/engine/6000.0/manual/audio/tracker-modules). Play XM, MOD, IT and S3M modules that sequence small samples into low-footprint music. | - | Tracker Modules | missing | No tracker playback |
| aud-009 | [Randomized sound playlists](https://docs.unity.com/en-us/engine/6000.0/manual/audio/random-container/ui). A container picks clips sequentially, shuffled or randomly, with repeat avoidance for footsteps and impacts. | Sound Cue random nodes, MetaSounds | Audio Random Container | missing | No clip containers or repeat avoidance |
| aud-010 | [Volume and pitch randomization](https://docs.unity.com/en-us/engine/6000.0/manual/audio/random-container/ui). Each trigger varies loudness and pitch within set ranges to avoid repetitive sounds. | Sound Cue Modulator, MetaSounds | Audio Random Container randomization | missing | No per-trigger variation |
| aud-011 | [Timed automatic retrigger](https://docs.unity.com/en-us/engine/6000.0/manual/audio/random-container/ui). A sound retriggers at fixed or randomized intervals or gaps, with finite or infinite loop counts. | MetaSounds triggers | Automatic trigger (Pulse, Offset), loop count | missing | Only infinite looping; no timed retrigger or finite counts |
| aud-012 | [Cue-style node graph sound logic](https://dev.epicgames.com/documentation/unreal-engine/sound-cues-in-unreal-engine). Designers combine, branch, loop and crossfade samples in a visual graph without code. | Sound Cue (legacy, superseded by MetaSounds) | - | missing | No sample-based cue graph (random, branch, loop, crossfade of clips) |

## Spatialization

| ID | Feature | Unreal | Unity | Farwake | Evidence or gap |
| --- | --- | --- | --- | --- | --- |
| aud-013 | [Distance attenuation curves](https://dev.epicgames.com/documentation/unreal-engine/sound-attenuation-in-unreal-engine). Volume falls off with distance using linear, logarithmic, inverse or custom curves and min or max ranges. | Sound Attenuation asset | Volume Rolloff, distance curves | partial | No logarithmic or custom curves (none, linear, inverse with min/max only) |
| aud-014 | [Non-spherical attenuation shapes](https://dev.epicgames.com/documentation/unreal-engine/sound-attenuation-in-unreal-engine). Falloff volumes shaped as capsules, boxes or cones suit pipes, rooms and directional emitters. | Attenuation Shape | - | missing | Sphere/point only; no capsule, box or cone |
| aud-015 | [Source width blend and spread over distance](https://docs.unity.com/en-us/engine/6000.0/manual/audio/reference/class-audio-source/source-reference). Close sounds widen or blend into all speakers, and stereo width can vary with distance. | Non-Spatialized Radius, 3D Stereo Spread | Spread, Spatial Blend curves | missing | No width or spread control |
| aud-016 | [Speaker panning for stereo and surround](https://dev.epicgames.com/documentation/unreal-engine/spatialization-overview-in-unreal-engine). Sources are panned by direction across stereo, quad, 5.1 or 7.1 layouts, with linear or equal-power laws. | Panning method | Speaker mode panning | partial | No quad, 5.1 or 7.1 output, no selectable linear law |
| aud-017 | [Binaural HRTF plugin spatialization](https://docs.unity.com/en-us/engine/6000.0/manual/audio/mixer-native-audio-plugin). A pluggable spatializer renders 3D positions for headphones using head-related transfer functions. | Binaural spatialization plugin | Audio Spatializer SDK | partial | No pluggable spatializer or measured HRTF sets; applies only to voices with acoustics enabled |
| aud-018 | [Ambisonic soundfield playback](https://docs.unity.com/en-us/engine/6000.0/manual/audio/ambisonic/ambisonic). Imported ambisonic beds rotate with listener orientation and decode to the output speaker layout. | Ambisonic Sound Waves, soundfield submixes | Ambisonic clips with decoder plugin | missing | No ambisonic assets or decoder |
| aud-019 | [Doppler shift](https://docs.unity.com/en-us/engine/6000.0/manual/unity-editor/editor-settings-reference/comp-manager-group/class-audio-manager). Pitch shifts according to relative velocity of source and listener. | Doppler node or MetaSounds Doppler | Doppler Level and Doppler Factor | present | crates/engine-audio/src/acoustic.rs:92-98 (doppler via propagation delay line); crates/engine-project-core/src/acoustics/components.rs:671 (AcousticSource.doppler) |
| aud-020 | [Air absorption filtering](https://dev.epicgames.com/documentation/unreal-engine/sound-attenuation-in-unreal-engine). Distance progressively applies low-pass and high-pass filtering to mimic frequency loss through air. | Attenuation Air Absorption | Low-Pass distance curve | present | crates/engine-audio/src/dsp/air.rs:38 (ISO 9613-1); crates/engine-audio/src/acoustic.rs:102; crates/engine-project-core/src/acoustics/components.rs:412 (air) |
| aud-021 | [Listener focus](https://dev.epicgames.com/documentation/unreal-engine/sound-attenuation-in-unreal-engine). Sounds in front of the listener get different distance scaling, priority and volume than off-axis ones. | Attenuation Focus | - | missing | No listener focus scaling of distance, priority or volume |
| aud-022 | [Third-party audio plugin interfaces](https://docs.unity.com/en-us/engine/6000.0/manual/audio/mixer-native-audio-plugin). Plugins can replace spatialization, occlusion, reverb or source data processing through defined extension points. | Spatialization, occlusion, reverb and source data override plugins | Native audio plug-in SDK | partial | No replaceable spatializer, occlusion, reverb or source-processing plugin points beyond bus effects and a parameter hook |

## Occlusion

| ID | Feature | Unreal | Unity | Farwake | Evidence or gap |
| --- | --- | --- | --- | --- | --- |
| aud-023 | [Raycast occlusion](https://dev.epicgames.com/documentation/unreal-engine/sound-attenuation-in-unreal-engine). Traces between source and listener detect blockers and smoothly apply low-pass filtering and volume reduction. | Attenuation Occlusion with trace channel | - | present | crates/engine-acoustics/src/direct.rs:56-124 (multi-ray occlusion, per-band transmission); crates/engine-project/src/acoustics/service.rs:642 |
| aud-024 | [Volume-based inside/outside muffling](https://dev.epicgames.com/documentation/unreal-engine/audio-gameplay-volumes-overview). Area volumes attenuate or filter sounds heard across their boundary to imitate wall muffling. | Audio Volume ambient zones; Audio Gameplay Volume filter and attenuation | - | present | crates/engine-project-core/src/acoustics/components/volume.rs:62 (Room/Solid AcousticVolume with materials); crates/engine-acoustics/src/direct.rs:110 |

## Reverb

| ID | Feature | Unreal | Unity | Farwake | Evidence or gap |
| --- | --- | --- | --- | --- | --- |
| aud-025 | [Zone-based reverb](https://docs.unity.com/en-us/engine/6000.0/manual/audio/reference/class-audio-reverb-zone). Entering a placed region blends in reverb for the sounds heard there, with distance-based transition. | Audio Volumes, Audio Gameplay Volumes | Audio Reverb Zone | partial | Reverb is derived from room geometry and materials; no designer-placed zone with chosen preset, priority or blend distance |
| aud-026 | [Algorithmic reverb with presets](https://docs.unity.com/en-us/engine/6000.0/manual/audio/reference/effects). Parametric artificial reverberation effect with tunable or preset room characteristics. | Reverb submix effect | SFX Reverb effect, Reverb Filter | present | crates/engine-audio/src/dsp/fdn.rs:173; crates/engine-audio/src/acoustic.rs:159 and :273 (per-band rt60/level); tuned by materials or AcousticPublisher (crates/engine-audio/src/mixer/control.rs:369) |
| aud-027 | [Convolution reverb](https://dev.epicgames.com/documentation/unreal-engine/convolution-reverb-in-unreal-engine). Impulse responses of real spaces are convolved with audio to reproduce their acoustics. | Convolution Reverb (Synthesis and DSP Effects plugin) | - | partial | No impulse-response asset or import, and no component or bus effect that selects a recorded IR. |
| aud-028 | [Distance-based reverb send](https://dev.epicgames.com/documentation/unreal-engine/sound-attenuation-in-unreal-engine). Per-source wet level sent to reverb varies with distance by curve or fixed value. | Attenuation Reverb Send | Reverb Zone Mix curve | partial | No authored distance curve for wet level |

## Mixing

| ID | Feature | Unreal | Unity | Farwake | Evidence or gap |
| --- | --- | --- | --- | --- | --- |
| aud-029 | [Hierarchical mix groups and submixes](https://docs.unity.com/en-us/engine/6000.0/manual/audio/mixer/overview). Sounds route into a tree of buses with shared volume, effects and a master output. | Sound Submix graph | Audio Mixer groups | partial | Fixed flat four buses; no user-defined tree, nesting or data-authored mix |
| aud-030 | [Send and return effect routing](https://docs.unity.com/en-us/engine/6000.0/manual/audio/mixer/overview). A share of any signal is sent to a shared effect bus at a set level. | Submix sends | Send and Receive effects | partial | No general sends to arbitrary effect buses |
| aud-031 | [Distance-driven bus sends](https://dev.epicgames.com/documentation/unreal-engine/overview-of-submixes-in-unreal-engine). Send levels to chosen buses change automatically with source distance from the listener. | Attenuation submix send, bus send control | - | missing | No distance-driven bus sends beyond reverb physics |
| aud-032 | [Source and audio buses](https://dev.epicgames.com/documentation/unreal-engine/audio-bus-overview). Several sources merge into one signal that can be reprocessed, positioned or used as modulation input. | Audio Bus, Source Bus | - | missing | Voices cannot be merged and reprocessed or used as modulators |
| aud-033 | [Sidechain ducking](https://docs.unity.com/en-us/engine/6000.0/manual/audio/mixer/overview). One signal's level automatically lowers another, such as music under dialogue. | Audio Bus sidechain, Audio Modulation | Duck Volume effect | missing | No ducking |
| aud-034 | [Mix snapshots and state transitions](https://docs.unity.com/en-us/engine/6000.0/manual/audio/mixer/overview). Stored sets of mix parameters are blended at runtime as game state changes. | Control Bus Mixes; Sound Class Mixes (legacy) | Audio Mixer Snapshots | missing | No stored mix snapshots or blending |
| aud-035 | [Category-based parameter settings](https://dev.epicgames.com/documentation/unreal-engine/audio-in-unreal-engine-5). Sounds are tagged into categories that share volume, pitch and routing settings. | Sound Classes (legacy) | Audio Mixer groups | partial | Category is one of three buses and shares gain only; no user categories with pitch or routing |
| aud-036 | [Runtime parameter modulation system](https://dev.epicgames.com/documentation/unreal-engine/audio-in-unreal-engine-5). Control signals from gameplay or generators drive volume, pitch, filters and custom parameters. | Audio Modulation | Exposed mixer parameters | partial | No modulators or parameter-to-volume/pitch/filter mapping; only graph parameters and manual per-voice setting |
| aud-037 | [Live mixer solo, mute, bypass and meters](https://docs.unity.com/en-us/engine/6000.0/manual/audio/mixer/overview). Live views show levels and let designers solo, mute or bypass sounds or groups during play. | Audio Insights mute and solo | Audio Mixer window with Edit in Play Mode | missing | No live mixer view, meters, solo or bypass |
| aud-038 | [Alternate hardware output endpoints](https://dev.epicgames.com/documentation/unreal-engine/API/Runtime/Engine/UEndpointSubmix). Selected buses are delivered to external outputs such as controller speakers or a second device. | Endpoint Submix | - | missing | No bus-to-device routing |
| aud-039 | [Routing into external audio middleware](https://dev.epicgames.com/documentation/unreal-engine/audiolink). Engine audio output is handed to another audio renderer that owns final playback. | AudioLink | - | partial | The desktop runner always owns the device; no middleware integration |

## Voices

| ID | Feature | Unreal | Unity | Farwake | Evidence or gap |
| --- | --- | --- | --- | --- | --- |
| aud-040 | [Concurrency limits with stealing rules](https://dev.epicgames.com/documentation/unreal-engine/sound-concurrency-reference-guide). Groups cap simultaneous instances and reject new ones or stop oldest, farthest, quietest or lowest priority. | Sound Concurrency | Priority-based voice stealing | missing | No groups or stealing rules |
| aud-041 | [Priority and voice budget](https://docs.unity.com/en-us/engine/6000.0/manual/unity-editor/editor-settings-reference/comp-manager-group/class-audio-manager). A global voice limit is enforced using per-sound priority and audibility. | Priority, Max Channels, priority attenuation | Priority, Max Real Voices | partial | Hard global voice cap that errors; no priority or audibility (priority exists only for acoustic ray ranking) |
| aud-042 | [Voice virtualization](https://docs.unity.com/en-us/engine/6000.0/manual/unity-editor/editor-settings-reference/comp-manager-group/class-audio-manager). Inaudible or over-budget sounds keep tracking playback silently and resume when audible again. | Virtualization modes, virtual loops | Virtual voices | missing | No silent tracking and resume |
| aud-043 | [Retrigger throttling and group volume scaling](https://dev.epicgames.com/documentation/unreal-engine/sound-concurrency-reference-guide). Rapid repeats are rate limited and older or distant group members are turned down. | Retrigger Time, concurrency Volume Scale | - | missing | No rate limiting or group volume scaling |

## Effects

| ID | Feature | Unreal | Unity | Farwake | Evidence or gap |
| --- | --- | --- | --- | --- | --- |
| aud-044 | [Low-pass, high-pass and band filtering](https://docs.unity.com/en-us/engine/6000.0/manual/audio/reference/filters). Frequency filters can be applied per source, per bus or at the listener. | Source and submix filter effects | Low Pass and High Pass filters and effects | partial | No authored low/high/band-pass per source, bus or listener; only procedural graph low-pass and custom code |
| aud-045 | [Parametric equalizer](https://docs.unity.com/en-us/engine/6000.0/manual/audio/reference/effects). Frequency bands are boosted or cut on a mix bus. | Submix EQ effect | Parametric EQ effect | missing | No EQ |
| aud-046 | [Dynamic range compressor](https://docs.unity.com/en-us/engine/6000.0/manual/audio/reference/effects). Reduces a signal's dynamic range to control loudness peaks. | Submix dynamics processor | Compressor effect | missing | No compressor or limiter |
| aud-047 | [Echo and delay](https://docs.unity.com/en-us/engine/6000.0/manual/audio/reference/effects). Repeats a signal after a set delay with decay. | Delay source effects, MetaSounds delay nodes | Echo filter and effect | partial | No echo effect for clips or buses |
| aud-048 | [Chorus and flange](https://docs.unity.com/en-us/engine/6000.0/manual/audio/reference/effects). Delayed modulated copies thicken or sweep a sound. | Chorus source effect | Chorus and Flange effects | missing | No chorus or flange |
| aud-049 | [Distortion](https://docs.unity.com/en-us/engine/6000.0/manual/audio/reference/effects). Deliberately saturates or clips a signal for radio, damage or aggressive tones. | Wave shaper source effect | Distortion effect and filter | missing | No distortion effect |
| aud-050 | [Pitch shifting and normalization](https://docs.unity.com/en-us/engine/6000.0/manual/audio/reference/effects). Effects change pitch without editing clips or apply make-up gain toward a target level. | MetaSounds pitch shift | Pitch Shifter and Normalize effects | missing | No pitch-shift effect or normalizer |
| aud-051 | [Per-source effect chains](https://dev.epicgames.com/documentation/unreal-engine/audio-glossary-in-unreal-engine). An ordered stack of DSP effects applies to individual sounds, with bypass options. | Source Effect Preset Chain | Audio filter components, Bypass Effects | missing | No per-source effect stack |
| aud-052 | [Custom native DSP effect plugins](https://docs.unity.com/en-us/engine/6000.0/manual/audio/mixer-native-audio-plugin). Developers write their own audio effects, with editor interfaces, and load them into the mixer. | Source and submix effect C++ API | Native audio DSP plug-in SDK | partial | Rust compile-time bus effects only; no editor UI, plugin loading or per-source insertion |

## Procedural

| ID | Feature | Unreal | Unity | Farwake | Evidence or gap |
| --- | --- | --- | --- | --- | --- |
| aud-053 | [Visual DSP graph sound synthesis](https://dev.epicgames.com/documentation/unreal-engine/metasounds-in-unreal-engine). A node graph generates and processes audio with sample-accurate triggers and gameplay inputs. | MetaSounds | - | partial | Ten basic mono nodes; no sample playback, event triggers or sample-accurate gameplay triggers |
| aud-054 | [Reusable graph patches and presets](https://dev.epicgames.com/documentation/unreal-engine/metasounds-reference-guide-in-unreal-engine). Subgraphs nest inside other sound graphs, and presets override only input defaults. | MetaSound Patches and Presets | - | missing | No nesting or presets |
| aud-055 | [Runtime sound graph construction](https://dev.epicgames.com/documentation/unreal-engine/metasounds-in-unreal-engine). Gameplay code assembles or edits sound synthesis graphs while the game runs. | MetaSound Builder API | - | present | crates/engine-audio/src/graph/compile.rs:94 (compile a GraphDocument built in code); crates/engine-audio/src/sources.rs:252 |
| aud-056 | [Per-platform sound graph scaling](https://dev.epicgames.com/documentation/unreal-engine/metasounds-in-unreal-engine). Alternate versions of a synthesis graph are selected to match platform performance budgets. | MetaSound Pages | - | missing | No per-platform variants |
| aud-057 | [Wavetable synthesis](https://dev.epicgames.com/documentation/unreal-engine/wavetables-overview-in-unreal-engine). Periodic wave data in lookup tables drives oscillators and modulation envelopes. | WaveTables | - | missing | No wavetables |
| aud-058 | [Script-generated audio streams](https://docs.unity.com/en-us/engine/6000.3/script-reference/unityengine/audioclip/pcmreadercallback). Code fills sample buffers at runtime to synthesize or stream audio into a source. | USoundWaveProcedural, MetaSounds C++ nodes | PCMReaderCallback, scriptable generators | present | crates/engine-audio/src/mixer/control.rs:73 (play_stream returns StreamWriter); StreamWriter::write in crates/engine-audio/src/stream.rs |
| aud-059 | [Scriptable audio-thread processors](https://docs.unity.com/en-us/engine/6000.6/manual/audio/scriptable-processors). High-performance user code plugs generators and output stages directly into the audio engine. | MetaSounds custom C++ nodes | Scriptable Audio Pipeline (Unity 6.3+) | partial | No user generator or output stage on the audio thread; generators feed queues from another thread |
| aud-060 | [Ambient soundscape generation](https://dev.epicgames.com/documentation/unreal-engine/soundscape-quick-start). Palettes of sounds are spawned around the player according to tagged game states. | Soundscape plugin | - | missing | No tag-driven ambient spawner |

## Music

| ID | Feature | Unreal | Unity | Farwake | Evidence or gap |
| --- | --- | --- | --- | --- | --- |
| aud-061 | [Sample-accurate scheduled playback](https://dev.epicgames.com/documentation/unreal-engine/overview-of-quartz-in-unreal-engine). Sounds start at exact audio-clock times so layers and transitions stay aligned. | Quartz PlayQuantized | PlayScheduled, DSP time | missing | No scheduled start on the audio clock |
| aud-062 | [Musical clock with quantized events](https://dev.epicgames.com/documentation/unreal-engine/overview-of-quartz-in-unreal-engine). A tempo and time-signature clock quantizes playback to beats or bars and notifies gameplay. | Quartz, Harmonix music clock | - | missing | No musical clock or beat events (no music system at all) |
| aud-063 | [MIDI file sequencing and sampler instruments](https://dev.epicgames.com/documentation/unreal-engine/harmonix-plugin-in-unreal-engine). MIDI files play through sampled instrument patches with note and velocity mapping. | Harmonix plugin (Fusion Sampler) | - | missing | No MIDI sequencing or sampler |
| aud-064 | [Live MIDI device input and output](https://dev.epicgames.com/documentation/unreal-engine/midi-in-unreal-engine). Messages from external controllers are received or sent to drive sound and gameplay. | MIDI Device Support plugin | - | missing | No MIDI device I/O |
| aud-065 | [Open Sound Control messaging](https://dev.epicgames.com/documentation/unreal-engine/osc-plugin-overview-for-unreal-engine). Network OSC messages let external tools control audio parameters live. | OSC plugin | - | missing | No OSC |

## Sequencing

| ID | Feature | Unreal | Unity | Farwake | Evidence or gap |
| --- | --- | --- | --- | --- | --- |
| aud-066 | [Cinematic timeline audio tracks](https://docs.unity3d.com/Packages/com.unity.timeline@1.8/manual/insp-trk-audio.html). Audio clips are placed, trimmed and blended on a cutscene timeline with volume and pitch. | Sequencer Audio Track | Timeline Audio Track | missing | No audio tracks, trimming or blending on timelines |

## Analysis

| ID | Feature | Unreal | Unity | Farwake | Evidence or gap |
| --- | --- | --- | --- | --- | --- |
| aud-067 | [Offline audio analysis metadata](https://dev.epicgames.com/documentation/unreal-engine/audio-synesthesia-in-unreal-engine). Precomputed loudness, spectrum or onset data from assets drives gameplay and visuals. | Audio Synesthesia NRT | - | missing | No offline analysis data |
| aud-068 | [Real-time spectrum and amplitude analysis](https://dev.epicgames.com/documentation/unreal-engine/audio-in-unreal-engine-5). Live signal levels and frequency content are read to drive visuals and gameplay. | Real-time audio analyzers, envelope followers, Harmonix analysis | GetSpectrumData, GetOutputData | missing | No live level or spectrum readout |

## Tools

| ID | Feature | Unreal | Unity | Farwake | Evidence or gap |
| --- | --- | --- | --- | --- | --- |
| aud-069 | [Audio profiler and live inspector](https://dev.epicgames.com/documentation/unreal-engine/audio-insights-in-unreal-engine). Runtime views show active voices, routing, CPU and memory to debug the mix. | Audio Insights | Audio Profiler module | partial | No live voice, routing, CPU or memory inspector |
| aud-070 | [Loudness metering and final mix analyzers](https://dev.epicgames.com/documentation/unreal-engine/audio-insights-in-unreal-engine). Meters check output loudness, waveform and frequency content against targets. | Audio Insights analyzers | - | missing | No output analyzers |
| aud-071 | [Audio output recording to file](https://dev.epicgames.com/documentation/unreal-engine/API/Runtime/AudioMixer/UAudioMixerBlueprintLibrary/StartRecordingOutput). The game or a bus mix is captured to a WAV file or sound asset. | Submix Start Recording Output | Recorder package (Editor only) | partial | No capture of live device output, no WAV writer or recording API |

## Streaming

| ID | Feature | Unreal | Unity | Farwake | Evidence or gap |
| --- | --- | --- | --- | --- | --- |
| aud-072 | [Streaming and load-on-demand audio](https://docs.unity.com/en-us/engine/6000.0/manual/audio/reference/class-audio-clip). Long or rarely used sounds are decoded in chunks from disk rather than held whole. | Audio Stream Caching | Streaming load type | present | crates/engine-audio/src/decode_worker.rs:43; crates/engine-audio/src/sources.rs:231; crates/engine-project-core/src/acoustics/audio_components.rs:80 (streamed) |
| aud-073 | [Load behaviour and priming control](https://docs.unity.com/en-us/engine/6000.0/manual/audio/reference/class-audio-clip). Per-asset choices control decompression, preloading, background loading and priming before playback. | Retain on Load, Prime on Load, PrimeSoundForPlayback | Load Type, Preload Audio Data, Load In Background | partial | Lazy synchronous decode on first use; no preload, background load or priming options |
| aud-074 | [Audio memory cache budget](https://dev.epicgames.com/documentation/unreal-engine/an-overview-of-audio-stream-caching-in-unreal-engine). A hard limit on compressed audio memory, with eviction and manual trimming. | Max Cache Size, Trim Audio Cache | - | partial | No eviction, trim API or compressed-memory budget |

## Platform

| ID | Feature | Unreal | Unity | Farwake | Evidence or gap |
| --- | --- | --- | --- | --- | --- |
| aud-075 | [Output device configuration at runtime](https://docs.unity.com/en-us/engine/6000.0/manual/audio/reference/class-audio-settings). Speaker mode, sample rate, buffer size and voice counts are configurable, with device change notifications. | Platform audio settings, device switching | AudioSettings, OnAudioConfigurationChanged | partial | Runner uses default rate and voice count; no speaker mode or buffer size; no device-change events |

## Voice chat

| ID | Feature | Unreal | Unity | Farwake | Evidence or gap |
| --- | --- | --- | --- | --- | --- |
| aud-076 | [Voice channels with join and leave](https://dev.epicgames.com/documentation/unreal-engine/voice-chat-interface-in-unreal-engine). Players log in to a voice service and join multiple channels for team or lobby talk. | Voice Chat Interface, EOS Voice | Vivox channels | partial | Project sessions give one channel per peer; no multi-channel join/leave in the project API; no hosted voice service |
| aud-077 | [Positional proximity voice](https://docs.unity.com/en-us/vivox-unity/developer-guide/channels/channel-types). Remote voices are panned and attenuated according to in-game positions. | EOS or Vivox positional channels | Vivox 3D positional channels | present | crates/engine-voice-audio/src/playback.rs:173-206 spatial playback at speaker position; proximity routing in engine-net-voice/src/router.rs:57 and engine.NetworkVoice |
| aud-078 | [Player mute and block](https://dev.epicgames.com/documentation/unreal-engine/voice-chat-interface-in-unreal-engine). Users silence or block specific participants and mute their own input. | BlockPlayers, player muting | Vivox local mute | present | crates/engine-project-net/src/networking/voice.rs:306; crates/engine-voice-audio/src/playback.rs:284; crates/engine-voice-audio/src/capture.rs:346 |
| aud-079 | [Voice device selection, volume and transmit control](https://dev.epicgames.com/documentation/unreal-engine/voice-chat-interface-in-unreal-engine). Choose input and output devices, set levels and select which channels receive the microphone. | Voice Chat User device and transmit functions | Vivox audio devices and transmission mode | partial | No input device choice or mic and per-speaker level control |
| aud-080 | [Echo cancellation, noise suppression and gain control](https://docs.unity.com/en-us/vivox-unity/release-notes). Microphone processing removes echo and noise and evens out speaking level. | - | Vivox audio processing settings | missing | No microphone processing |
| aud-081 | [In-channel text messaging](https://docs.unity.com/en-us/vivox-unity/developer-guide/messaging/messaging-toc). Players exchange text messages in channels or directly, alongside voice. | - | Vivox messaging | missing | No text chat channels |
| aud-082 | [Voice chat safety and moderation](https://docs.unity.com/ugs/en-us/manual/vivox-unity/manual/Unity/communications-safety). Tools help detect and act on abusive voice or text communication. | - | Vivox communications and safety | partial | No reporting, recording, detection or text filtering |

## Speech

| ID | Feature | Unreal | Unity | Farwake | Evidence or gap |
| --- | --- | --- | --- | --- | --- |
| aud-083 | [Speech-to-text transcription of voice chat](https://docs.unity.com/en-us/vivox-unity/speech-to-text/stt-audio-injection). Spoken voice chat is transcribed to text for accessibility. | - | Vivox speech-to-text | missing | No transcription |
| aud-084 | [Keyword and dictation speech recognition](https://docs.unity3d.com/ScriptReference/Windows.Speech.KeywordRecognizer.html). Microphone speech is matched to command phrases or transcribed, on supported desktop platforms. | - | KeywordRecognizer, DictationRecognizer (Windows) | missing | No speech recognition |
| aud-085 | [Text-to-speech synthesis](https://dev.epicgames.com/documentation/unreal-engine/text-to-speech-quickstart-in-unreal-engine). Text is spoken aloud by a system voice for accessibility or communication. | Text To Speech plugin | Vivox text-to-speech | missing | No speech synthesis API |
| aud-086 | [Microphone capture](https://docs.unity.com/en-us/engine/6000.0/manual/audio/overview). Game code records live input into audio data for gameplay, analysis or transmission. | Audio Capture component | Microphone class | partial | Returns only encoded Opus voice packets; no raw PCM access for gameplay or analysis |
| aud-087 | [Audio-driven lip sync animation](https://dev.epicgames.com/documentation/metahuman/audio-driven-animation). Facial animation is generated from recorded or live speech audio. | MetaHuman audio driven animation | - | missing | No lip sync |

## Dialogue

| ID | Feature | Unreal | Unity | Farwake | Evidence or gap |
| --- | --- | --- | --- | --- | --- |
| aud-088 | [Localized voice-over assets](https://dev.epicgames.com/documentation/unreal-engine/asset-localization-in-unreal-engine). Voice clips are swapped per language through localization data. | Asset Localization, Dialogue Waves | Localization asset tables | partial | Emitters do not resolve locale overrides; game code must look up the clip ID itself |
| aud-089 | [Timed subtitles and closed captions](https://dev.epicgames.com/documentation/unreal-engine/subtitles-and-closed-captions-plugin-in-unreal-engine). Timed captions with priority and categories accompany dialogue and sound effects. | Subtitles and Closed Captions plugin | - | present | crates/engine-project-core/src/captions/track.rs:37,:79; crates/engine-project-ui/src/captions/player.rs:250; crates/engine-project-ui/src/captions/present.rs:65 |

## Haptics

| ID | Feature | Unreal | Unity | Farwake | Evidence or gap |
| --- | --- | --- | --- | --- | --- |
| aud-090 | [Gamepad rumble motor control](https://docs.unity3d.com/Packages/com.unity.inputsystem@1.20/manual/gamepad-haptics.html). Code drives low and high frequency vibration motors, with pause, resume and reset. | Force Feedback | Input System gamepad haptics | missing | No gamepad rumble |
| aud-091 | [Authored multi-channel vibration curves](https://dev.epicgames.com/documentation/unreal-engine/force-feedback-in-unreal-engine). Vibration effect assets define per-motor intensity over time, with per-device overrides. | Force Feedback Effect asset | - | missing | No vibration effect assets |
| aud-092 | [Spatial force feedback in the world](https://dev.epicgames.com/documentation/unreal-engine/force-feedback-in-unreal-engine). Placed vibration emitters weaken with distance from the player. | Force Feedback Component with attenuation | - | missing | No spatial vibration |
| aud-093 | [Adaptive trigger effects](https://dev.epicgames.com/documentation/unreal-engine/force-feedback-in-unreal-engine). Resistance or vibration is applied to controller triggers on supporting hardware. | Trigger Feedback, Resistance and Vibration device properties | - | missing | No trigger effects |
| aud-094 | [Audio-based controller vibration](https://dev.epicgames.com/documentation/unreal-engine/force-feedback-in-unreal-engine). Audio signals are sent to controller actuators to produce detailed vibration. | Audio Based Vibration (PS5 DualSense only) | - | missing | No audio-driven vibration |
| aud-095 | [XR controller haptic impulses](https://docs.unity3d.com/Manual/xr_input.html). Tracked VR controllers receive vibration with chosen amplitude and duration. | Haptic feedback effects | XR haptic impulses | present | crates/engine-project/src/xr.rs:31,:329,:355; crates/engine-xr/src/bridge.rs:90 |

## Video

| ID | Feature | Unreal | Unity | Farwake | Evidence or gap |
| --- | --- | --- | --- | --- | --- |
| aud-096 | [In-game video playback component](https://docs.unity.com/en-us/engine/6000.0/manual/video/player/class). Video files play with play, pause, loop, seek and speed control. | Media Framework, Media Player | Video Player | partial | No loop or playback speed; host must insert RuntimeVideos and supply FFmpeg |
| aud-097 | [Video on materials, render textures and UI](https://docs.unity.com/en-us/engine/6000.0/manual/video/player/intro). Decoded frames feed world surfaces, render targets or interface widgets. | Media Texture, UMG | Render Texture and Material Override modes | partial | UI widgets cannot show a video stream; no general render-target output |
| aud-098 | [Fullscreen camera-plane video](https://docs.unity.com/en-us/engine/6000.0/manual/video/player/class). Video draws behind or in front of the scene for backgrounds and cutscenes, with aspect fitting. | UMG fullscreen media | Camera Near and Far Plane modes | partial | No camera-plane mode, aspect fitting or behind/in-front option; size a sprite by hand |
| aud-099 | [World-placeable media screen](https://dev.epicgames.com/documentation/unreal-engine/the-media-plate-actor-in-unreal-engine). A ready-made object plays video or image sequences on planes or spheres. | Media Plate | - | partial | No ready-made screen object, image sequences or automatic sphere |
| aud-100 | [Network and adaptive video streaming](https://dev.epicgames.com/documentation/unreal-engine/electra-media-player-in-unreal-engine). Remote media plays by URL, including adaptive DASH and HLS streams with quality switching. | Electra Media Player | Video Player URL source (http) | missing | No URL, HLS or DASH |
| aud-101 | [Hardware and software video decoding](https://docs.unity.com/en-us/engine/6000.0/manual/video/sources/video-files). Platform hardware codecs or software codecs decode common video containers. | Electra and platform media players | H.264 and H.265 hardware; VP8 software | partial | No hardware decoding; depends on external FFmpeg executables |
| aud-102 | [Cross-platform bundled video codec](https://dev.epicgames.com/documentation/unreal-engine/API/Plugins/BinkMediaPlayer). A bundled middleware codec plays the same video files across platforms. | Bink Media Player | - | partial | Engine bundles no codec; game must supply and license FFmpeg per platform |
| aud-103 | [Video transparency (alpha channel)](https://docs.unity.com/en-us/engine/6000.0/manual/video/sources/transparency). Videos with per-pixel alpha composite over scene content. | HAP Alpha | WebM VP8 or ProRes 4444 alpha | partial | Not tested or documented; no libvpx decoder selection so VP8/VP9 WebM alpha is likely lost |
| aud-104 | [Video transcoding on import](https://docs.unity.com/en-us/engine/6000.0/manual/video/sources/transcoding). Source clips are converted to target-platform formats at import or build time. | - | Video Clip Importer transcoding | missing | No conversion at import or build |
| aud-105 | [Multiple audio tracks and language selection](https://docs.unity.com/en-us/engine/6000.0/manual/video/player/class). Choose among a video's audio tracks and route them through game audio or directly. | Media Framework localized tracks, Media Sound component | Audio Output Mode, Track Number | missing | No track selection or routing choice |
| aud-106 | [Video clock sync options](https://docs.unity.com/en-us/engine/6000.0/manual/video/player/clock). Playback follows audio, game or unscaled time and can drop or hold frames to stay synced. | Media Plate sync, Sequencer media track | Update Mode, Skip On Drop | partial | No game-time or unscaled-time option, no configurable drop or hold |
| aud-107 | [Panoramic and stereoscopic 3D video](https://docs.unity.com/en-us/engine/6000.0/manual/video/player/panoramic). 360-degree or side-by-side and over-under video plays as skybox or surface for immersion. | Media Plate sphere mesh | Panoramic skybox, 3D Layout | partial | No skybox video, 360 projection or stereoscopic layouts |
| aud-108 | [Image sequence playback](https://dev.epicgames.com/documentation/unreal-engine/the-media-plate-actor-in-unreal-engine). Numbered image frames, including tiled high-dynamic-range sequences, play as video. | Img Media Source, tiled EXR | - | partial | Atlas flipbooks only; no numbered file or tiled HDR sequences |
| aud-109 | [HDR video playback](https://dev.epicgames.com/documentation/unreal-engine/media-framework-technical-reference-for-unreal-engine). High dynamic range media is sampled and rendered at higher precision. | Media Framework HDR support | - | missing | No HDR video |
| aud-110 | [Live camera and capture input](https://dev.epicgames.com/documentation/unreal-engine/playing-live-video-captures-in-unreal-engine). Webcam, mobile camera or capture card feeds appear as in-game textures. | Media Framework capture devices, capture cards | WebCamTexture | missing | No camera or capture card input |
| aud-111 | [Media playlists](https://dev.epicgames.com/documentation/unreal-engine/the-media-plate-actor-in-unreal-engine). Ordered collections of media sources play in sequence on one player. | Media Playlist | - | missing | No media playlists |

## Added in review

| ID | Feature | Unreal | Unity | Farwake | Evidence or gap |
| --- | --- | --- | --- | --- | --- |
| aud-112 | [Playback fade in, fade out and crossfade](https://dev.epicgames.com/documentation/en-us/unreal-engine/API/Runtime/Engine/UAudioComponent). Starts, stops or swaps sounds with a timed volume ramp. Engine: missing. No fade API; SourceAction is only Play, Pause, Resume and Stop (crates/engine-audio/src/sources.rs:35). | Audio Component FadeIn, FadeOut, AdjustVolume | Audio Mixer snapshot transitions or scripted volume | partial | Timed fade in, fade out, stop-with-fade and crossfade for clip playback and emitters, from project data or scripts |
| aud-113 | [Audio playback from visual scripting and gameplay scripts](https://dev.epicgames.com/documentation/en-us/unreal-engine/BlueprintAPI/Audio/PlaySoundatLocation). Play, stop and adjust sounds from the engine's scripting layer. Engine: missing. No audio or sound references in engine-script or engine-project-logic; emitters react only to events delivered through audio::notify (triggers, physics contacts, native code). | Blueprint Play Sound 2D / Play Sound at Location | Visual Scripting Audio Source nodes | missing | No built-in script or visual-script nodes to play, stop or adjust sounds. |
| aud-114 | [Pause-aware audio and global audio pause](https://docs.unity3d.com/ScriptReference/AudioListener-pause.html). Game pause or time dilation pauses or slows world sounds while UI sounds keep playing. Engine: missing. No global or bus pause in the mixer and no time-scale handling in crates/engine-project/src/audio.rs. | Set Game Paused with bIsUISound; global pitch modulation | AudioListener.pause, AudioSource.ignoreListenerPause | partial | No global or bus pause, no UI-exempt group and no time dilation handling. Game code must track and pause each voice. |
| aud-115 | [Playback completion events and seeking within resident clips](https://docs.unity3d.com/ScriptReference/AudioSource-time.html). Notifies gameplay when a sound finishes and sets the start offset or position of a loaded clip. Engine: partial. VoiceSnapshot exposes state and cursor (crates/engine-audio/src/mixer.rs:49); seek covers streamed and procedural sources only (crates/engine-project/src/audio.rs:532); no finished callback. | OnAudioFinished; Play with start time | AudioSource.time, timeSamples, isPlaying | partial | Finished event to gameplay, start offset and seek for resident clips |
| aud-116 | [Loop points and intro-plus-loop music](https://dev.epicgames.com/documentation/en-us/unreal-engine/metasounds-reference-guide-in-unreal-engine). Loops an authored region of a clip after a lead-in. Engine: missing. PlayOptions.looped is a whole-clip flag (crates/engine-audio/src/lib.rs, PlayOptions). | Sound Wave loop regions / MetaSounds Wave Player loop start and duration | AudioSource.PlayScheduled with SetScheduledEndTime | missing | Loop start and end points and intro-then-loop playback |
| aud-117 | [Push-to-talk and voice activity detection](https://docs.unity.com/en-us/vivox-unity/developer-guide). Gates microphone transmission by a key or by detected speech. Engine: partial. Capture can be muted for push-to-talk (crates/engine-voice-audio/src/capture.rs:346); VAD is stated absent (docs/voice-audio.md:16). | Voice Chat Interface transmit controls / EOS Voice | Vivox transmission mode and voice activity detection settings | partial | No voice activity detection. Push-to-talk is mute toggling wired by the game. |
| aud-118 | [Speaking indicators and participant audio level](https://docs.unity.com/en-us/vivox-unity). Per-participant talking state and energy for UI. Engine: missing as an API; only per-frame output and end_of_talkspurt (crates/engine-net-voice/src/receiver.rs:13-23). | Voice Chat OnPlayerTalkingUpdated | Vivox participant SpeechDetected and AudioEnergy | missing | No per-participant talking state or energy level API. |
| aud-119 | [Animation-synchronised sound triggers](https://dev.epicgames.com/documentation/en-us/unreal-engine/animation-notifies-in-unreal-engine). Animation frames fire sounds such as footsteps. Engine: not verified as wired; no audio consumer of animation events was found in engine-project-sim. | Play Sound animation notify | Animation Events | partial | Authored mapping from animation event names to sounds; native game code must handle animation.event and call audio |
| aud-120 | [Surface-dependent impact and footstep audio](https://dev.epicgames.com/documentation/en-us/unreal-engine/physical-materials-in-unreal-engine). Physical surface type selects which sound plays on contact. Engine: missing. Contact events restart the emitter's one clip (crates/engine-project/src/audio.rs:500-512). | Physical Materials surface types | - | missing | Surface type on contacts and a surface-to-sound table |
| aud-121 | [Multiple listeners for split screen](https://dev.epicgames.com/documentation/en-us/unreal-engine/audio-engine-overview-in-unreal-engine). Each local player hears from their own viewpoint. Engine: missing. The mixer has one listener and the first active authored listener wins (crates/engine-project/src/audio.rs:323-328). | Split-screen multiple audio listeners | - | missing | One listener; no per-player listeners for split screen. |

## Only in Farwake

Capabilities found in the source that the lists above do not name.

| Feature | Evidence |
| --- | --- |
| Geometry-traced early reflections and late field. Image-source early reflections and ray-traced reverb estimation from scene meshes and colliders with per-band materials, on CPU or GPU tiers. | crates/engine-acoustics/src/engine.rs:26; crates/engine-audio/src/acoustic.rs:232; crates/engine-project-core/src/acoustics/components.rs:70 |
| Acoustic diffraction. Sound bends around edges with knife-edge loss. | crates/engine-acoustics/src/diffraction.rs:572 |
| 2D-to-3D acoustic proxy. 2D scenes get occlusion and reverb through an authored proxy room built from 2D colliders. | crates/engine-project-core/src/acoustics/components.rs:412 (proxy2d); crates/engine-acoustics/src/proxy2d.rs:60 |
| Acoustic MCP inspect, query and bake tools. Tools inspect the acoustic world, trace sources to a listener and bake without running the game. | crates/engine-mcp/src/tools/acoustics.rs:30,:78,:206 |
| Occlusion-change gameplay events. acoustics.occlusion_changed events expose audibility to gameplay. | crates/engine-project/src/acoustics/service.rs:36,:642 |
| Data-driven event, trigger and contact playback. Emitters play or stop on named events, 2D triggers and 3D physics contacts. | crates/engine-project/src/audio.rs:478; crates/engine-project-core/src/acoustics/audio_components.rs:80 |
| Deterministic offline mixing and headless audio. Device-free reproducible mix for tests and headless runs. | crates/engine-audio/src/lib.rs AudioEngine::offline/mix; crates/engine-desktop/src/runner.rs:336 |
| Output device hot-swap and loss recovery. Switch outputs live while keeping voices, and reopen the default after device removal. | crates/engine-audio/src/output.rs:165,:191; crates/engine-desktop/src/outputs.rs:33 |
| Server-authoritative voice transport. Built-in voice routing over game sessions with jitter buffer, loss concealment and rate limits, without a third-party service. | crates/engine-net-voice/src/router.rs:140; crates/engine-net-voice/src/jitter.rs:92 |
| Captions locked to the video clock and WebVTT/SRT import. Caption tracks follow video pause and seek; subtitle files can be imported. | crates/engine-project/src/video.rs:49; crates/engine-project-ui/src/captions/import.rs |
| Procedural weather thunder. Synthesised thunder tied to lightning pulses. | crates/engine-project/src/runtime/weather/thunder.rs:24,:57 |
