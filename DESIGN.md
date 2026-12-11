---
name: Hiên Truyện Mobile
description: Sơn Mài Khảm Trai for a cover-first native reader.
colors:
  pearl-ground: "#f2eff7"
  plum-ink: "#23192f"
  pearl-surface: "#e8e1f0"
  royal-plum: "#57318b"
  light-on-primary: "#ffffff"
  light-muted: "#5b4f68"
  light-border: "#cfc4da"
  light-inlay: "#b3915f"
  obsidian-ground: "#15101c"
  night-ink: "#f3edf9"
  night-surface: "#241b30"
  amethyst: "#c9a4f5"
  dark-on-primary: "#2c153e"
  dark-muted: "#c5b7d1"
  dark-border: "#493a56"
  dark-inlay: "#997b50"
spacing:
  shelf-gutter: "12px"
  screen-inset: "16px"
components:
  button-primary:
    backgroundColor: "{colors.royal-plum}"
    textColor: "{colors.light-on-primary}"
  button-primary-dark:
    backgroundColor: "{colors.amethyst}"
    textColor: "{colors.dark-on-primary}"
  cover-placeholder:
    backgroundColor: "{colors.pearl-surface}"
  inlay-rule:
    backgroundColor: "{colors.light-inlay}"
    height: "1px"
---

# Design System: Hiên Truyện Mobile

## Overview

**Creative North Star: "Sơn Mài Khảm Trai"**

Pearl by day, obsidian-plum by night. Hiên Truyện keeps its original mark and a single warm inlay line below the discovery bar. Manga artwork provides the color and detail; the surrounding interface stays quiet.

**Key Characteristics:**
- OS-driven light and dark themes.
- Cover-first browsing with title and chapter count outside the image.
- Reader images keep their aspect ratio and are not cropped.

## Colors

Royal plum and amethyst are the same interactive role in different appearances. Tone separates unloaded covers from the ground; muted ink carries secondary facts. The inlay is decorative, never the only indicator of a state.

## Typography

Use Parallax's OS-scaled heading, body, muted, and caption roles. Keep Vietnamese diacritics legible and let title and chapter rows grow with text. Vietnamese copy names the action directly.

## Layout

The shelf uses a 12-unit column gap and 16-unit side insets, with two columns at phone widths. At content widths of 540, 720, and 960, it expands to three, four, and five columns. The reader uses the available safe-area width up to 700 logical points. Parallax Scaffold handles safe-area and keyboard insets.

## Elevation & Depth

Do not add shadows to the cover shelf. Use tonal separation for empty art and a hairline between chapter rows.

## Components

- **Top bar:** original mark and a labeled search action at the root; Back on pushed screens.
- **Covers:** 2:3 slots, clipped rounded corners, and a neutral fallback when the cover is unavailable. The entire title tile opens details.
- **Controls:** Parallax buttons and text input, with labeled icon actions. Use plum for search submission and forward reading; use an outline for secondary actions.
- **Chapter pages:** art in gateway order, including virtual pages, with progress and chunk navigation outside the artwork.

## Do's and Don'ts

- **Do** use the same semantic colors in both appearances.
- **Do** keep real covers and chapter art visually primary.
- **Don't** use the inlay as a warning, selection, or focus indicator.

Documented from `src/ui.rs`. Phone and tablet render validation remains outstanding.
