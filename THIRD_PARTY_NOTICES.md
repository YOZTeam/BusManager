# Third-party notices

Bus Manager itself is under the [Bus Manager licence](LICENSE). It is built from the work of many
other people. Each part below stays under its own licence, and the Bus Manager licence takes away
none of the rights those licences give you for that part.

## Data

- Map data © [OpenStreetMap contributors](https://www.openstreetmap.org/copyright), available under
  the [Open Database Licence (ODbL)](https://opendatacommons.org/licenses/odbl/). Cities are
  downloaded from OpenStreetMap servers while you play and are kept in your cache folder.

## Fonts (SIL Open Font License 1.1)

| Font | Files and licence text |
|---|---|
| Inter | `game/assets/fonts/Inter-*.otf`, `game/assets/fonts/LICENSE.txt` |
| Noto Sans Arabic | `game/assets/fonts/NotoSansArabic-*.ttf`, `game/assets/fonts/LICENSE-NotoSansArabic.txt` |
| Dancing Script | `game/assets/fonts/DancingScript-Bold.ttf`, `game/assets/fonts/LICENSE-DancingScript.txt` |

## Rust crates

The game and the installer are written in Rust with the [Bevy](https://bevyengine.org) engine
(MIT or Apache-2.0). Every crate they are built from, with its licence (generated from
`Cargo.lock` by `tools/third_party.py`):

575 crates in total.

### MIT OR Apache-2.0 (306)

accesskit 0.18.0, accesskit_consumer 0.27.0, accesskit_macos 0.19.0, accesskit_windows 0.25.0, ahash 0.8.12, android-activity 0.6.1, android_log-sys 0.3.2, android_system_properties 0.1.6, anyhow 1.0.104, arboard 3.7.0, arrayvec 0.7.8, as-raw-xcb-connection 1.0.1, ash 0.38.0+1.3.281, assert_type_match 0.1.1, async-broadcast 0.7.2, atomicow 1.2.0, base64 0.21.7, base64 0.22.1, bevy 0.16.1, bevy_a11y 0.16.1, bevy_app 0.16.1, bevy_asset 0.16.1, bevy_asset_macros 0.16.1, bevy_color 0.16.2, bevy_core_pipeline 0.16.1, bevy_derive 0.16.1, bevy_diagnostic 0.16.1, bevy_ecs 0.16.1, bevy_ecs_macros 0.16.1, bevy_encase_derive 0.16.1, bevy_gizmos 0.16.1, bevy_gizmos_macros 0.16.1, bevy_gltf 0.16.1, bevy_image 0.16.1, bevy_input 0.16.1, bevy_input_focus 0.16.1, bevy_internal 0.16.1, bevy_log 0.16.1, bevy_macro_utils 0.16.1, bevy_math 0.16.1, bevy_mesh 0.16.1, bevy_pbr 0.16.1, bevy_platform 0.16.1, bevy_ptr 0.16.1, bevy_reflect 0.16.1, bevy_reflect_derive 0.16.1, bevy_render 0.16.1, bevy_render_macros 0.16.1, bevy_scene 0.16.1, bevy_sprite 0.16.1, bevy_state 0.16.1, bevy_state_macros 0.16.1, bevy_tasks 0.16.1, bevy_text 0.16.1, bevy_time 0.16.1, bevy_transform 0.16.1, bevy_ui 0.16.1, bevy_utils 0.16.1, bevy_window 0.16.1, bevy_winit 0.16.1, bit-set 0.5.3, bit-vec 0.6.3, bitflags 1.3.2, bitflags 2.13.2, block-buffer 0.10.4, bumpalo 3.20.4, cc 1.11.3, cfg-if 1.0.5, const_soft_float 0.1.4, constgebra 0.1.4, core-foundation 0.9.4, core-foundation-sys 0.8.7, core-graphics 0.23.2, core-graphics-types 0.1.3, cosmic-text 0.13.2, cpufeatures 0.2.17, cpufeatures 0.3.1, crc32fast 1.5.5, critical-section 1.2.0, crossbeam-channel 0.5.17, crossbeam-queue 0.3.14, crossbeam-utils 0.8.23, crypto-common 0.1.7, ctrlc 3.5.3, digest 0.10.7, dirs 6.0.0, dirs-sys 0.5.0, displaydoc 0.2.7, disqualified 1.1.0, document-features 0.2.12, downcast-rs 1.2.1, downcast-rs 2.0.2, ecolor 0.31.1, eframe 0.31.1, egui 0.31.1, egui-wgpu 0.31.1, egui-winit 0.31.1, egui_glow 0.31.1, either 1.19.0, emath 0.31.1, epaint 0.31.1, erased-serde 0.4.11, errno 0.3.15, euclid 0.22.14, fdeflate 0.3.7, filetime 0.2.30, find-msvc-tools 0.1.15, fixedbitset 0.4.2, fixedbitset 0.5.9, flate2 1.1.11, font-types 0.12.7, foreign-types 0.5.0, foreign-types-macros 0.2.4, foreign-types-shared 0.3.1, form_urlencoded 1.2.3, futures 0.1.31, futures-channel 0.3.34, futures-core 0.3.34, futures-cpupool 0.1.8, futures-io 0.3.34, futures-task 0.3.34, futures-util 0.3.34, getrandom 0.2.17, getrandom 0.3.4, getrandom 0.4.3, glam 0.29.3, glob 0.3.4, gltf 1.4.1, gltf-derive 1.4.1, gltf-json 1.4.1, gpu-alloc 0.6.2, gpu-alloc-types 0.3.1, gpu-allocator 0.27.0, gpu-descriptor 0.3.2, gpu-descriptor-types 0.2.0, guillotiere 0.6.2, half 2.7.1, hash32 0.3.1, hashbrown 0.15.5, hashbrown 0.17.1, heapless 0.8.0, heck 0.5.0, hermit-abi 0.5.3, hexasphere 15.1.0, home 0.5.12, idna 1.1.0, image 0.25.10, itertools 0.11.0, itertools 0.13.0, itertools 0.14.0, itoa 1.0.19, jni 0.22.4, jni-macros 0.22.4, jni-sys 0.3.1, jni-sys 0.4.1, jni-sys-macros 0.4.1, jobserver 0.1.35, js-sys 0.3.107, khronos-egl 6.0.0, lazy_static 1.5.1, libc 0.2.191, litrs 1.0.1, lock_api 0.4.14, log 0.4.35, memmap2 0.9.12, metal 0.31.0, minimal-lexical 0.2.1, naga 24.0.0, naga_oil 0.17.1, ndk 0.9.0, ndk-context 0.1.1, ndk-sys 0.5.0+25.2.9519653, ndk-sys 0.6.0+11769913, nonmax 0.5.5, num-traits 0.2.19, num_cpus 1.17.0, once_cell 1.21.4, parking_lot 0.12.5, parking_lot_core 0.9.12, paste 1.0.15, percent-encoding 2.3.2, petgraph 0.6.5, piper 0.2.5, pkg-config 0.3.34, plain 0.2.3, png 0.18.1, ppv-lite86 0.2.21, presser 0.3.1, prettyplease 0.2.37, proc-macro-crate 3.5.0, proc-macro2 1.0.107, profiling 1.0.18, quick-error 2.0.1, quote 1.0.47, radsort 0.1.1, rand 0.8.8, rand_chacha 0.3.1, rand_core 0.6.4, rand_distr 0.4.3, range-alloc 0.1.5, rangemap 1.8.0, read-fonts 0.41.0, rectangle-pack 0.4.2, regex 1.13.2, regex-automata 0.4.19, regex-syntax 0.8.12, renderdoc-sys 1.1.0, ron 0.8.1, roxmltree 0.20.0, rustc_version 0.4.1, rustls-pki-types 1.16.0, rustversion 1.0.23, scoped-tls 1.0.1, scopeguard 1.2.0, semver 1.0.28, send_wrapper 0.6.0, serde 1.0.229, serde_core 1.0.229, serde_derive 1.0.229, serde_json 1.0.154, serde_repr 0.1.21, serde_spanned 1.1.3, sha2 0.10.9, shlex 1.3.0, shlex 2.0.1, simdutf8 0.1.5, skrifa 0.44.0, smallvec 1.16.6, smol_str 0.2.2, stable_deref_trait 1.2.1, static_assertions 1.1.0, svg_fmt 0.4.5, syn 2.0.119, syn 3.0.10, sys-locale 0.3.2, tar 0.4.46, tempfile 3.27.0, thiserror 1.0.69, thiserror 2.0.21, thiserror-impl 1.0.69, thiserror-impl 2.0.21, thread_local 1.1.10, toml 1.2.2+spec-1.1.0, toml_datetime 0.6.11, toml_datetime 1.1.3+spec-1.1.0, toml_edit 0.22.27, toml_edit 0.25.19+spec-1.1.0, toml_parser 1.1.6+spec-1.1.0, toml_writer 1.2.0+spec-1.1.0, tracing-wasm 0.2.1, ttf-parser 0.20.0, ttf-parser 0.21.1, ttf-parser 0.25.1, type-map 0.5.1, typed-path 0.13.0, typeid 1.0.3, typenum 1.20.1, unicode-bidi 0.3.18, unicode-bidi-mirroring 0.2.0, unicode-ccc 0.2.0, unicode-script 0.5.9, unicode-segmentation 1.13.3, unicode-width 0.1.14, unicode-xid 0.2.6, ureq 2.12.1, url 2.5.9, variadics_please 1.1.0, version_check 0.9.5, wasm-bindgen 0.2.130, wasm-bindgen-futures 0.4.80, wasm-bindgen-macro 0.2.130, wasm-bindgen-macro-support 0.2.130, wasm-bindgen-shared 0.2.130, web-sys 0.3.107, web-time 1.1.0, webbrowser 1.2.7, weezl 0.1.12, wgpu 24.0.5, wgpu-core 24.0.5, wgpu-hal 24.0.4, wgpu-types 24.0.0, winapi 0.3.9, winapi-i686-pc-windows-gnu 0.4.0, winapi-x86_64-pc-windows-gnu 0.4.0, windows 0.58.0, windows-core 0.58.0, windows-implement 0.58.0, windows-interface 0.58.0, windows-link 0.2.1, windows-result 0.2.0, windows-strings 0.1.0, windows-sys 0.52.0, windows-sys 0.59.0, windows-sys 0.61.2, windows-targets 0.52.6, windows_aarch64_gnullvm 0.52.6, windows_aarch64_msvc 0.52.6, windows_i686_gnu 0.52.6, windows_i686_gnullvm 0.52.6, windows_i686_msvc 0.52.6, windows_x86_64_gnu 0.52.6, windows_x86_64_gnullvm 0.52.6, windows_x86_64_msvc 0.52.6, x11rb 0.13.2, x11rb-protocol 0.13.2, xattr 1.7.0

### MIT (110)

android-properties 0.2.2, block 0.1.6, block2 0.5.1, block2 0.6.2, bytes 1.12.2, calloop 0.13.0, calloop 0.14.5, calloop-wayland-source 0.3.0, calloop-wayland-source 0.4.1, cfg_aliases 0.2.2, combine 4.6.9, const-fnv1a-hash 1.1.0, crunchy 0.2.4, data-encoding 2.11.1, derive_more 1.0.0, derive_more-impl 1.0.0, discord-rich-presence 1.1.0, dispatch 0.2.0, dlib 0.5.3, fax 0.2.7, fontconfig-parser 0.5.8, fontdb 0.16.2, generic-array 0.14.7, glutin-winit 0.5.0, grid 0.15.0, inflections 1.1.1, libm 0.2.16, libredox 0.1.25, malloc_buf 0.0.6, matchers 0.2.0, memoffset 0.9.1, nix 0.32.0, nom 7.1.3, nu-ansi-term 0.50.3, objc 0.2.7, objc-sys 0.3.5, objc2 0.5.3, objc2 0.6.5, objc2-app-kit 0.2.2, objc2-cloud-kit 0.2.2, objc2-contacts 0.2.2, objc2-core-data 0.2.2, objc2-core-image 0.2.2, objc2-core-location 0.2.2, objc2-encode 4.1.0, objc2-foundation 0.2.2, objc2-foundation 0.3.2, objc2-link-presentation 0.2.2, objc2-metal 0.2.2, objc2-quartz-core 0.2.2, objc2-symbols 0.2.2, objc2-ui-kit 0.2.2, objc2-uniform-type-identifiers 0.2.2, objc2-user-notifications 0.2.2, offset-allocator 0.2.0, orbclient 0.3.55, ordered-float 4.6.0, protobuf 3.7.2, protobuf-codegen 3.7.2, protobuf-parse 3.7.2, protobuf-support 3.7.2, quick-xml 0.41.0, redox_syscall 0.4.1, redox_syscall 0.5.18, redox_syscall 0.9.5, redox_users 0.5.3, rustybuzz 0.14.1, sctk-adwaita 0.10.1, sharded-slab 0.1.7, simd-adler32 0.3.10, slab 0.4.12, smithay-client-toolkit 0.19.2, smithay-client-toolkit 0.20.0, smithay-clipboard 0.7.3, spin 0.9.9, stackfuture 0.3.1, strict-num 0.1.1, strum 0.26.3, strum_macros 0.26.4, synstructure 0.14.0, taffy 0.7.7, tiff 0.11.3, tokio 1.54.1, tracing 0.1.44, tracing-attributes 0.1.31, tracing-core 0.1.36, tracing-log 0.2.0, tracing-subscriber 0.3.23, valuable 0.1.1, wayland-backend 0.3.17, wayland-client 0.31.15, wayland-csd-frame 0.3.0, wayland-cursor 0.31.14, wayland-protocols 0.32.13, wayland-protocols-experimental 20250721.0.1, wayland-protocols-misc 0.3.12, wayland-protocols-plasma 0.3.12, wayland-protocols-wlr 0.3.12, wayland-scanner 0.31.11, wayland-sys 0.31.11, which 4.4.2, winnow 0.7.15, winnow 1.0.5, winresource 0.1.34, x11-dl 2.21.0, xcursor 0.3.11, xkbcommon-dl 0.4.2, xml-rs 0.8.29, zip 9.8.2, zmij 1.0.23

### Apache-2.0 OR MIT (41)

async-channel 2.5.0, async-executor 1.14.1, async-fs 2.2.0, async-lock 3.5.0, async-task 4.7.1, atomic-waker 1.1.2, autocfg 1.5.1, bit-set 0.8.0, bit-vec 0.8.0, blocking 1.7.0, cexpr 0.6.0, concurrent-queue 2.5.0, console_error_panic_hook 0.1.7, equivalent 1.0.3, event-listener 5.4.2, event-listener-strategy 0.5.4, fastrand 2.5.0, futures-lite 2.6.1, idna_adapter 1.2.2, immutable-chunkmap 2.1.5, indexmap 2.14.2, nohash-hasher 0.2.0, parking 2.2.1, pin-project 1.2.0, pin-project-internal 1.2.0, pin-project-lite 0.2.18, polling 3.11.0, portable-atomic 1.15.0, portable-atomic-util 0.2.8, rustc-hash 1.1.0, rustc-hash 2.1.3, simd_cesu8 1.2.0, swash 0.2.10, utf8_iter 1.1.0, utf_types 1.0.0, uuid 0.8.2, uuid 1.29.3, yazi 0.2.2, zeno 0.3.3, zeroize 1.9.2, zeroize_derive 1.5.0

### Apache-2.0 (19)

ab_glyph 0.2.32, ab_glyph_rasterizer 0.1.10, accesskit_winit 0.25.0, approx 0.5.1, clang-sys 1.9.1, codespan-reporting 0.11.1, flat_map 0.0.10, gethostname 1.1.0, gl_generator 0.14.0, glutin 0.32.3, glutin_egl_sys 0.7.1, glutin_glx_sys 0.6.1, glutin_wgl_sys 0.6.1, khronos_api 3.1.0, owned_ttf_parser 0.25.1, spirv 0.3.0+sdk-1.3.268.0, unicode-linebreak 0.1.5, winit 0.30.13, zopfli 0.8.4

### Unicode-3.0 (18)

icu_collections 2.4.0, icu_locale_core 2.4.0, icu_normalizer 2.4.0, icu_normalizer_data 2.4.0, icu_properties 2.4.0, icu_properties_data 2.4.0, icu_provider 2.4.0, litemap 0.8.3, potential_utf 0.1.6, tinystr 0.8.5, writeable 0.6.4, yoke 0.8.4, yoke-derive 0.8.4, zerofrom 0.1.8, zerofrom-derive 0.1.8, zerotrie 0.2.5, zerovec 0.11.9, zerovec-derive 0.11.7

### Unlicense OR MIT (8)

aho-corasick 1.1.5, byteorder 1.5.0, byteorder-lite 0.1.0, memchr 2.8.3, same-file 1.0.6, termcolor 1.4.1, walkdir 2.5.0, winapi-util 0.1.11

### Zlib OR Apache-2.0 OR MIT (8)

bytemuck 1.25.2, bytemuck_derive 1.12.1, dispatch2 0.3.1, objc2-app-kit 0.3.2, objc2-core-foundation 0.3.2, objc2-core-graphics 0.3.2, objc2-io-surface 0.3.2, tinyvec 1.13.3

### Apache-2.0 WITH LLVM-exception OR Apache-2.0 OR MIT (7)

linux-raw-sys 0.12.1, linux-raw-sys 0.4.15, rustix 0.38.44, rustix 1.1.6, wasi 0.11.1+wasi-snapshot-preview1, wasip2 1.0.4+wasi-0.2.12, wit-bindgen 0.57.1

### MIT OR Apache-2.0 OR Zlib (6)

cursor-icon 1.2.0, glow 0.16.0, raw-window-handle 0.6.2, xkeysym 0.2.1, zune-core 0.5.3, zune-jpeg 0.5.15

### Zlib (6)

const_panic 0.2.17, foldhash 0.1.5, slotmap 1.1.1, tracing-oslog 0.2.0, typewit 1.15.2, zlib-rs 0.6.8

### BSD-3-Clause (5)

bindgen 0.70.1, pp-rs 0.2.1, subtle 2.6.1, tiny-skia 0.11.4, tiny-skia-path 0.11.4

### ISC (4)

earcutr 0.4.3, libloading 0.8.9, rustls-webpki 0.103.17, untrusted 0.9.0

### MIT-0 (3)

encase 0.10.0, encase_derive 0.10.0, encase_derive_impl 0.10.0

### WTFPL (3)

osmpbfreader 0.19.1, par-map 0.1.4, pub-iterator-type 0.1.1

### (MIT OR Apache-2.0) AND Unicode-3.0 (2)

unicode-ident 1.0.27, unicode-properties 0.1.5

### BSD-2-Clause OR Apache-2.0 OR MIT (2)

zerocopy 0.8.63, zerocopy-derive 0.8.63

### BSD-3-Clause OR Apache-2.0 (2)

moxcms 0.8.1, pxfm 0.1.30

### BSD-3-Clause OR MIT OR Apache-2.0 (2)

num_enum 0.7.6, num_enum_derive 0.7.6

### BSL-1.0 (2)

clipboard-win 5.4.3, error-code 3.4.0

### CC0-1.0 OR MIT-0 OR Apache-2.0 (2)

constant_time_eq 0.4.2, constant_time_eq 0.6.2

### CDLA-Permissive-2.0 (2)

webpki-roots 0.26.11, webpki-roots 1.0.12

### MIT OR Apache-2.0 OR LGPL-2.1-or-later (2)

r-efi 5.3.0, r-efi 6.0.0

### MIT OR Zlib OR Apache-2.0 (2)

miniz_oxide 0.8.9, miniz_oxide 0.9.1

### (MIT OR Apache-2.0) AND OFL-1.1 AND Ubuntu-font-1.0 (1)

epaint_default_fonts 0.31.1

### 0BSD OR MIT OR Apache-2.0 (1)

adler2 2.0.1

### Apache-2.0 AND ISC (1)

ring 0.17.14

### Apache-2.0 AND MIT (1)

dpi 0.1.2

### Apache-2.0 OR GPL-2.0-only (1)

self_cell 1.3.0

### Apache-2.0 OR ISC OR MIT (1)

rustls 0.23.46

### BSD-2-Clause (1)

arrayref 0.3.9

### CC0-1.0 (1)

hexf-parse 0.2.1

### CC0-1.0 OR Apache-2.0 OR Apache-2.0 WITH LLVM-exception (1)

blake3 1.8.7

### MIT  OR  Apache-2.0 (1)

cgl 0.3.2

### MPL-2.0 (1)

option-ext 0.2.0

### MPL-2.0+ (1)

smartstring 1.0.1

### Zlib AND (MIT OR Apache-2.0) (1)

bevy_mikktspace 0.16.1
