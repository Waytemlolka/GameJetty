# Sources for the Windows notices

Run the following commands in PowerShell 7 from the source directory. Use [cargo-about 0.9.3](https://github.com/EmbarkStudios/cargo-about/releases/tag/0.9.3). The first command fills Cargo’s registry cache for all platforms. The generator and the verification step then run offline.

```powershell
cargo fetch --locked
./tools/notices.ps1
./tools/notices.ps1 -Check
```

If cargo-about is outside PATH, pass its executable path with `-CargoAbout`. The generator reads the Windows x64 GNU build graph, checks the package/version pairs against `cargo tree` and includes the attribution documents below. It excludes private workspace code and development-only dependencies. Recheck pinned notices, nested components and font metadata on dependency or asset updates.

## Supplemental license texts

For crates whose package omits a workspace license, the following files were taken from the upstream revisions listed in the published packages’ `.cargo_vcs_info.json`. License bodies are stored locally for reproducibility. Line endings and trailing whitespace are normalized.

| Sources | Origin |
| --- | --- |
| gpu-alloc.txt | [gpu-alloc 0.6.2](https://github.com/zakarumych/gpu-alloc/blob/61020bdcb4eb04fca6bbf748aeb9570e859236e0/license/MIT) and [gpu-alloc-types 0.3.1](https://github.com/zakarumych/gpu-alloc/blob/7ddd1fe576fcfc503347eb97e476a47581479f22/license/MIT) share this text |
| gpu-descriptor.txt | [gpu-descriptor 0.3.2](https://github.com/zakarumych/gpu-descriptor/blob/bb28b4e55b742e0ea3e7a0968e7ee6287ba0e06a/license/MIT) and [gpu-descriptor-types 0.2.0](https://github.com/zakarumych/gpu-descriptor/blob/9f2fb9546591322e7b77ee1e79385e01effd85e4/license/MIT) share this text |
| profiling.txt | [profiling 1.0.18](https://github.com/aclysma/profiling/blob/8271551172eb6fa4cba47369aedd93790c623df9/LICENSE-MIT) |
| svg_fmt.txt | [svg_fmt 0.4.5](https://github.com/nical/rust_debug/blob/93f414cd572b5c2781df93dbdc068ed13443d05a/LICENSE) |
| zune-zlib.txt | Zlib option in the package manifests. [Copyright line](https://github.com/etemesi254/zune-image/blob/f8fbb123d5ed04441e8324a555bfcda0cb1bd28f/LICENSE.md) and shared Zlib text for [zune-core 0.4.12](https://github.com/etemesi254/zune-image/blob/f8fbb123d5ed04441e8324a555bfcda0cb1bd28f/LICENSE-ZLIB) and [zune-jpeg 0.4.21](https://github.com/etemesi254/zune-image/blob/fa2c767a01d7d9373911d0bf63e0588553d67e0e/LICENSE-ZLIB) |
| rust-mit.txt | [Rust standard library MIT text](https://github.com/rust-lang/rust/blob/4fe83d837d4fb63f0c49e9bf5c74ea07cb8ced25/LICENSE-MIT). Distribute the matching toolchain’s `share/doc/rust/COPYRIGHT-library.html` alongside the Windows executable. |
| nsis-zlib.txt | Copyright, component overview and zlib/libpng terms from the beginning of `COPYING` in the [NSIS 3.13 distribution](https://sourceforge.net/projects/nsis/files/NSIS%203/3.13/). The installer uses zlib. |

The remaining workspace fallbacks come from the locked Cargo registry packages. Iced components use the [Iced workspace license](https://github.com/iced-rs/iced/blob/3997291f318a8bc06fa522f5579836fb3feb94df/LICENSE) in the iced package. Windows bindings include their own `license-mit` files. For libm and dpi the report preserves `LICENSE.txt` and `LICENSE-LIBM-MIT` including the notices for individual contributions. The standard Apache, Boost and CC0 texts supplied by cargo-about cover gl_generator, khronos_api, spirv, clipboard-win and hexf-parse where those packages omit a text.

## Fonts and nested components

The font copyright lines in the report reflect the name tables of the distributed Geist Sans, Inter and Iced-Icons files. The accompanying OFL documents are read from `assets`. Iced-Icons comes with [iced_graphics](https://github.com/iced-rs/iced/tree/3997291f318a8bc06fa522f5579836fb3feb94df/graphics/fonts). The optional Fira Sans feature is disabled in this build. The report also includes available package copyright and notice files, the Druid layout license in iced_core, the nested spin license in tracing-core, and the ms-use notices in harfrust and rustybuzz.
