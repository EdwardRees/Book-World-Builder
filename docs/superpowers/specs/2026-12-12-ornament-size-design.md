# Scene-break image size — design

Last item of the author's feedback list ("Edit image size for page breaks"). The author clarified: they mean the **image ornament at a scene break / section divider**, which today is drawn at a fixed small size everywhere and cannot be changed. (There is no forced page-break node in the app; adding one is not part of this work.)

## Why

Authors import manuscripts whose dividers are pictures, or add their own ornament. The ornament is always about 2.5 lines tall (at most 60% of the text width) in the editor and Read page, 1 in × 0.4 in in Word/ODT and 2.5 em in EPUB. The author wants to make it bigger or smaller, the way they would in a word processor, and have the finished book match.

## Goals

- Resize a scene-break image ornament by dragging in the editor, with a number field and keyboard control giving the same result.
- A size can be set for one break or as the book's default, the same way the break's style and image already work (a break follows the book default unless it has its own).
- The size is honoured everywhere the ornament is drawn: editor, Read page (book and reference views), print/preview, Word, ODT and EPUB.
- Existing books look exactly as they do today until a size is set.

## Non-goals / anti-goals

- No resizing of ordinary Image blocks, no forced page-break node, no change to how imports detect ornaments or carry their original size (an imported ornament starts at the standard size).
- Must not become mouse-only: the number field and the handle's keyboard control are required, not optional.
- Must not let an ornament overflow a page, whatever size is typed.

## Constraints

- Rust owns the data; the WASM build shares the same command table, so any command or field change works in both.
- No DB migration: the break's size is a node attribute in the chapter document, and the book default lives in the existing `book_styles.config` JSON (`scene_break`), which already preserves unknown keys.
- Size is a **percentage of the text width** (whole number 10–100), aspect ratio kept. The height is capped at one third of the text height (this keeps tall pictures on the page). "No size set" means the current fixed rendering, unchanged.

## Approaches considered

- **A. Preset sizes** (S/M/L/XL): simplest, least control.
- **B. A number field** (percent of text width) with per-break and book-default values: precise, accessible, consistent across outputs.
- **C. Drag handles** on the picture in the editor.
- **Chosen: C, with B underneath.** The author picked drag handles. Dragging sets the same percentage the number field sets, so every output has one definition of size, and the number field is the keyboard and screen-reader route.

## Design

### Data

- Scene-break node gets an optional attribute `size` (integer percent, or null = follow the book default). Absent or null in old documents.
- `book_styles.config.scene_break` gets an optional `size` (integer percent; absent = standard fixed size). Validated 10–100 on save, as other style settings are; invalid values are rejected with a message, never stored.
- Effective size of a break = its own `size`, else the book default, else "standard". It applies only when the break's effective style is the image ornament.

### Editor

- When a scene break showing an image ornament is selected, it shows a resize handle at the corner. Dragging changes the width live (as a percentage of the editor's text column, capped by the height cap) and is committed as one undo step on release; a drag that moves less than a few pixels does nothing.
- The handle is also keyboard-operable: it is focusable with `role="slider"` (value, min 10, max 100, label "Ornament size, percent of text width"); arrow keys change it by 1, Shift+arrows by 10, Home/End jump to 10/100.
- The options bar for a selected scene break gets a **Size** number field (percent) plus **Use default size** (clears the break's own size). Next to "Choose default image…" there is a **Default size** number field and **Standard** (clears the default).
- Live announcement on commit: "Ornament size 40 percent of text width".

### Outputs

- Read page and print/preview: the ornament image gets `width: N%` (of the text column) and the height cap; with no size set, the existing CSS applies.
- Word (docx) and ODT: the drawing's extent is N% of the text width in EMU/inches with the aspect ratio of the picture and the height cap, replacing the fixed 914 400 × 365 760 EMU / 1 in × 0.4 in values only when a size is set.
- EPUB: `img.ornament` gets `width: N%` (and the cap) only when a size is set; otherwise the existing `max-height: 2.5em`.
- The export audit / alt-text warnings are unaffected.

## Left to the builder

The exact shape of the cap (a third of the text height) in each output's units, the handle's look, where the number fields sit in the options bar, how the live drag throttles, and test fixtures.

## Needs a real-window look afterwards

The drag feel and handle visibility in light and dark themes, the ornament at 10% and 100% on a real page in Word/ODT/EPUB (opened in actual apps), and the Read page at different zoom levels.
