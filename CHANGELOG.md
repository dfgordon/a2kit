# Changelog

All notable changes to this project will be documented in this file.

The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.1.0/),
and this project adheres to [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

## [4.5.0] - 2026-11-29

### Fixes

* better address hovers
* fix race that could lead to displaced folds
* fix race that could spoil semantic highlights

### New Features

* Interleaving of mixed fold-types is better handled

### Dependencies

* a2-memory-map, binrw, clap, clap_complete
* lsp-server, serde, serde_json
* Set the MSRV to 1.85

## [4.4.2] - 2026-05-03

### Fixes

* more robust record length detection

## [4.4.1] - 2026-04-19

### Fixes

* smart copy improvements
    - CiderPress suffix works for DOS 3.x
    - fix some issues with filename mapping
    - skip Apple language detection on non-Apple disks
* better detection of random access text files

## [4.4.0] - 2026-04-11

### Fixes

* make use of path segments in chain analysis
* update github workflow dependencies
* BASIC workspace symbols are more complete

### New Features

* smart copy `--suffix` option
* provide CHAIN backlinks to LSP client

## [4.3.1] - 2026-03-29

### Fixes

* fix issue where BASIC workspace scan would fail to register changes
* ProDOS smart copy handles custom file types as `any` rather than aborting
* more robust handling of CP/M user prefix and related matters

## [4.3.0] - 2026-03-15

### Fixes

* smart copy fixes
    - reconcile CP/M and Windows (user prefix and drive prefix)
    - path parsing is a little smarter
    - suppress a misleading warning
* REM following ONERR GOTO no longer hangs the Applesoft server
* move lines no longer adds new-lines to the end unnecessarily
* where possible, line labels are gathered even if there is an error on the line

### New Features

* Applesoft and Integer BASIC expression evaluation
* Workspace scan for Applesoft and Integer BASIC
    - detects DOS or ProDOS CHAIN commands
    - identifies CHAIN links between files
    - analysis accounts for chained variables

## [4.2.0] - 2026-02-15

### Fixes

* fix regression in hover formatting

### New Behaviors

* leading underscore suppresses unreferenced label warnings
* baseline scan will try a half-track and guess a format if necessary

## [4.1.2] - 2026-01-17

### Fixes

* patches to smart copy
    - fix some issues with paths and error handling
    - make the language detection a little smarter
* add tests and update test code

## [4.1.1] - 2026-01-11

### Fixes

* BASIC servers respond to window activation event
* Integer BASIC line reference hovers trigger on the number itself

## [4.1.0] - 2026-01-10

### Fixes

* fix a few misleading error messages
* fix an issue where some unlikely Applesoft syntax errors could be passed over
* Applesoft minifier handles removing REM statements at the end of a program
* eliminate a panic that could happen during Merlin macro expansion

### New Behaviors

* the `-t auto` option works in more cases

### New Features

* "smart copy" subcommand `cp`
* Merlin language support is improved
    - hovering on an ENT label will list the modules that use it
    - `go to references` on an ENT finds corresponding EXT labels in other modules
    - error checking of macro arguments allows for conditionals

## [4.0.1] - 2025-10-04

### Fixes

* fix handling of 400K Apple disks
* remove interleave restriction on 3.5 inch Apple disks
* eliminate unnecessary elements from disk identification matrix

## [4.0.0] - 2025-09-20

### Fixes

* fix an issue where minifier level 3 could break valid code
* fix some issues with handling of unusual WOZ layouts
* correct various docstrings and log strings
* register LSP commands (will be required by Neovim 0.13)

### New Features

* create, read, and write with proprietary formats
    - from CLI use `--pro` argument with any disk image subcommand
* WOZ handling enhancements
    - flux tracks
    - optional emulation to deeper levels (LSS, fake bits)
    - CLI access of quarter tracks, e.g. `17.25..19.25` selects two quarter tracks
* support AppleSingle format (PR #2)
* minify and renumber can be guarded by external references
* CLI `mkdsk` supports creating blank or empty disks (issue #3)
* CLI `mkdsk` supports creating flux tracks
* add long help for certain CLI arguments
* CLI `geometry` output is enhanced
    - will return fractional cylinder numbers if necessary
    - distinguishes nibble codes used in address vs. data fields
    - returns better sector addresses and description thereof
    - includes a summary object
    - optionally return abstract format information
* CLI `get` can be coerced into formatting output for the console
* Merlin improvements
    - macro expansions handle `]0` (Merlin 16 or higher)
    - additional diagnostics and settings
* more fine grained control of permissions
* sector search by explicit address

### Breaking Changes (CLI)

* The `mkdsk --kind` values are changed
    - ambiguous kinds such as `5.25in` are no longer allowed
    - every floppy kind is in the form of a triple `<PKG-VEND-FMT>`
* Subcommands `lock`, `unlock`, `protect`, and `unprotect` are replaced by `access`
* Scripts that depend on `geometry` output will need to be rewritten
* If there are tag bytes they are included in sector data (but not in blocks)
* Error return types have changed in some cases

### Breaking Changes (Crate)

* eliminate modules `disk35`, `disk525`
* eliminate trait `TrackBits`
* eliminate various public entities from `img::woz`
* eliminate enumerations `img::NibbleCode`, `img::DataRate` 
* eliminate functions `parse_escaped_ascii`, `lang::merlin::eval_if`, `img::imd::cpm_blocking`
* moved `Block` enumeration to `bios` module, things moved around within `bios`
* renamed: `cpm::types::ExtentType` to `cpm::types::EntryType`
* changes to `DiskImage` trait
    - arguments to many functions use abstract `Track` and `Sector` in place of CHS indices
* changes to `DiskFS` trait
    - permissions are controlled by `set_attrib`, while `lock`, `unlock`, `protect`, and `unprotect` are eliminated
* changed interfaces: `create_fs_*`, `escaped_ascii_to_bytes`, `Packing::get_load_address`, `Woz1::create`, `Woz2::create`
* changed structures: `merlin::settings::Flag`, `img::TrackSolution`
* changed enumerations: various error enumerations
* public became private: `lang::linenum`
* dependencies: language parsers use tree-sitter 0.25, lsp-types 0.97 URI type is different

## [3.7.0] - 2025-03-22

### Fixes

* Multiple hex escapes in a string are correctly highlighted
* Format on type while entering `PMC` arguments is repaired

### New Features

* More powerful Applesoft minifier
* Spot assembler accepts equivalences

## [3.6.0] - 2025-02-17

Most of the changes pertain to Merlin components.

### Fixes

* Docstrings are handled more consistently
* Nested conditionals are handled more accurately
* Variables are tracked more accurately
* Various minor fixes

### New Features

* Macro expansions resolve `IF` and `DO` in many cases
* Tracking of macro dependencies to maximum allowed depth

### New Behaviors

* `a2kit verify` returns an error if handed an empty string
* Duplicate labels in a macro trigger a warning rather than multiple errors
* Conditional macro definitions are handled differently
    - they are always discouraged by a warning
    - they will be dimmed if the conditional evaluates false

## [3.5.1] - 2025-01-09

### Fixes

* Fix error in disassembly with label substitution
* Account for label substitution in unit testing

## [3.5.0] - 2024-12-29

### Fixes

* Eliminate possible panics due to missing WOZ tracks
* Allow for repeated address fields when solving nibble tracks
* CLI multi-sector `put` strictly seeks in angle order
    - this matters for tracks with repeated sector addresses
    - non-contiguous sequences can be used to resolve ambiguities

### New Behaviors

* CLI multi-sector `put` may resolve differently (see above)

## [3.4.0] - 2024-11-17

### Fixes

* Correct an issue with the assember's addressing-mode matcher
* Correct some issues that could come up in disassembly
* Various forms of `RUN` can end an Applesoft relocation flow

### New Features

* Support converting data to code in Merlin source files

### New Behaviors

* Prevent excessively long workspace scans
    - Limit the directory count and recursion depth
    - Skip `build`, `node_modules`, and `target` directories

## [3.3.3] - 2024-10-26

### Fixes

* Detokenizing from RAM image works for Integer programs ending at $C000
* More bounds checking of RAM images

## [3.3.2] - 2024-10-06

### Fixes

* Servers advertise the `executeCommand` capability (required by Neovim)
* Applesoft server complies with elevated minification request
* Prevent certain truncations in level 3 minifier
* Refine blank line handling in a few places

## [3.3.1] - 2024-09-29

### Fixes

* Consistent case control settings in `lang` module

## [3.3.0] - 2024-09-21

### New Features

* Language server arguments to ease integration with Neovim
* Subcommand to generate shell completions

### Removed Features

* Shell completions will not be packaged with each release since they can be generated on the fly

## [3.2.0] - 2024-09-15

### Fixes

* Repairs to BASIC renumbering
    - updates all references
    - moves can handle blank lines

### New Behaviors

* The `LineNumberTool` trait is deprecated, use the `Renumber` trait instead.
* Improved LSP symbol manipulations and checks
* LSP declarations, definitions, and references do not overlap.

## [3.1.0] - 2024-09-08

### New Features

* Handles Teledisk 1.x in addition to 2.x
* Responds to a client's workspace symbols request
* Make some use of backup FATs

### Fixes

* Formatting preserves blank lines
* Correct a bug in rename symbol
* Correct a bug in address hovers
* Always zero high word of cluster1 for FAT12/16

## [3.0.2] - 2024-08-24

### Fixes

* Better handling of Merlin conditionals
* Disassembler identifies out of bounds branches as data
* Automatic unpacking uses both file system hints and actual data

## [3.0.1] - 2024-08-18

### Fixes

* More complete handling of Merlin folding ranges
* ProDOS and FAT glob patterns are automatically prefixed when necessary
* CP/M generic catalog includes user numbers when there are users other than user 0
* Disk server write operations will actually write
* Fix an issue with the head map in IMD and TD0 images

## [3.0.0] - 2024-08-11

### New Features

* Language servers for Applesoft, Integer BASIC, and Merlin
    - these can be used to support any editor that implements the LSP
* `a2kit verify` performs a much deeper language analysis
* Disassembler for 6502, 65c02, and 65816
* Limited assembler for Merlin 8, 16, 16+, 32
* new CLI subcommands
    - `mget` and `mput` for efficient multi-file handling
    - `pack` and `unpack` for direct manipulation of file images
    - `glob` allows you to glob (search) any solvable disk image
* new CLI subcommand options
    - `get -t auto` will automatically select an unpacking strategy
    - `catalog --generic` will produce the same columns no matter the FS
    - some subcommands have `--indent` option to control JSON formatting
* Applesoft optionally accepts extended CALL syntax
* Integer optionally accepts immediate mode commands
* Renumbering optionally allows for movement of lines

### Fixes

* Eliminate some possible panics
* Better handling of 16 bit Merlin syntax
* Better ProDOS Y2K handling
* Better handling of CP/M files with no extension

### New Behaviors

Most of the JSON outputs will now default to a minified format.  This is optimal when `a2kit` is being called as a subprocess or library.  Users of the raw CLI can recover pretty formatting using the `--indent` option.

### Breaking Changes

CLI scripts written for v2 should still work with v3, *unless* a user's JSON parser is checking the *length* of certain arrays, or checking for unknown keys.

Users of the `a2kit` library crate will have to consider the following before upgrading to v3:

* Extracting files from a disk image works differently
    - The `FileImage` object handles packing or unpacking various data types, while `DiskFS` works only with `FileImage`.
    - `DiskFS` has convenience functions similar to the old `save`, `bsave`, etc., but some arguments and return values have changed.
    - `TextConversion` trait replaces `TextEncoder` trait
* Enumerations that are extended: `ItemType`, some `Error` enumerations scoped by module
* Syntax tree walker is different
    - `Visit` and `WalkerChoice` are replaced by `Navigate` and `Navigation`
* FileImage 2.1.0 is the default, this adds two root level keys
    - `full_path` key which is mainly useful for `mput`
    - `accessed` key which can be used by FAT file systems
* Function calls that will need to be revised
    - `a2kit_macro::DiskStruct::from_bytes`
    - `a2kit_macro::DiskStruct::update_from_bytes`
    - `img::DiskImage::from_bytes`
    - `fs::<>::Disk::from_img`
    - `crate::try_img`
* Sector sizes are included in track solutions as a fourth element in the CHS map subarrays
    - The outward facing `geometry` subcommand still uses the `chs_map` key, so user parsers will still succeed if they ignore extra array elements.
* `FileImage::desequence` clears the chunk map before updating chunks, while `Records::update_fimg` does so optionally
