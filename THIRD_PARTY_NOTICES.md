# Third-party notices

WorldForge itself is MIT-licensed. It bundles the following third-party material for spell-checking.

## en_US Hunspell dictionary (`src-tauri/src/spell/dict/en_US.aff`, `en_US.dic`)

Taken unmodified from the `dictionary-en` 4.0.0 npm package (en_US, SCOWL version 2020.12.07, size 60).
Derived from SCOWL (Spell Checker Oriented Word Lists), Copyright 2000-2018 by Kevin Atkinson, with
the Ispell word lists (Copyright 1993 Geoff Kuenning, BSD-style licence) and other public-domain and
permissively licensed sources. The licence is permissive (no-fee use, copy, modify and distribute,
provided the copyright and permission notices are kept) and is compatible with an MIT application.
The full text, including all attribution and warranty notices, is in
`src-tauri/src/spell/dict/en_US.LICENSE.txt` and must ship with any redistribution.

## spellbook (Rust crate, 0.4.2)

Hunspell-compatible spell-checker used to load and query the dictionary. Licensed MPL-2.0
(file-level copyleft). WorldForge uses it unmodified as a dependency; source:
https://github.com/helix-editor/spellbook
