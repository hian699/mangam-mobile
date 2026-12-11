---
name: Hiên Truyện Mobile
description: Sơn Mài Khảm Trai for native discovery and reading.
colors:
  pearl-ground: "#f4f2f8"
  plum-ink: "#1a1426"
  pearl-surface: "#ece8f4"
  royal-plum: "#542f96"
  light-on-primary: "#ffffff"
  light-muted: "#564d6b"
  light-border: "#d4cddd"
  light-inlay: "#b3915f"
  obsidian-ground: "#100c18"
  night-ink: "#f1eef6"
  night-surface: "#191326"
  amethyst: "#7a55d1"
  dark-on-primary: "#faf8fd"
  dark-muted: "#b6aec6"
  dark-border: "#32293d"
  dark-inlay: "#997b50"
  spotlight-coral: "#d93430"
  spotlight-gold: "#d8b36a"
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

Pearl by day, obsidian-plum by night. The guest home follows the supplied narrow web reference: original mark and menu, a dark featured stage, quick topics, two-column shelves, comments, rankings, and footer. Real covers supply most of the color.

**Key Characteristics:**
- OS-driven light and dark themes; the featured stage stays dark in both.
- Native home controls and only public gateway data.
- Reader images keep their aspect ratio and are not cropped.

## Colors

Royal plum and amethyst are the same interactive role in different appearances. Tone separates unloaded covers from the ground; muted ink carries secondary facts. The inlay is decorative, never the only indicator of a state.

## Typography

Use Parallax's system font and OS text scaling. Keep Vietnamese diacritics legible and let title and chapter rows grow with text. The web's Bricolage Grotesque and Be Vietnam Pro are not bundled in the native app.

## Layout

Home keeps the reference's 12-unit column gap and 16-unit side insets, with two columns on narrow phones and three, four, or five columns from content widths of 480, 640, and 960. The latest and tag results keep the catalog breakpoints at 540, 720, and 960. The reader uses the available safe-area width up to 700 logical points. Parallax Scaffold handles safe-area and keyboard insets.

## Elevation & Depth

Do not add shadows to the cover shelf. Use tonal separation for empty art and a hairline between chapter rows.

## Components

- **Top bar:** original mark and a labeled menu at home; Back on pushed screens.
- **Spotlight:** a dark cover/panorama stage, 11:16 portrait, coral “Đọc ngay” action, and manual arrows and dots. The action opens manga details, not a chapter directly. The stage is omitted if fewer than three titles meet the web's featured criteria.
- **Cards:** the supplied screenshot's two-column cover layout takes precedence over the current committed web editorial lead/list treatment. Home posters use 11:16; catalog results use 2:3. A full card opens details.
- **Controls:** native buttons and text fields. Plum marks primary navigation outside the spotlight; outlines mark secondary actions.
- **Chapter pages:** art in gateway order, including virtual pages, with progress and chunk navigation outside the artwork.

## Do's and Don'ts

- **Do** use the same semantic colors in both appearances.
- **Do** keep real covers and chapter art visually primary.
- **Don't** use the inlay as a warning, selection, or focus indicator.

Documented from `src/ui.rs`. Phone and tablet render validation remains outstanding.
