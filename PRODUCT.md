# Product

<!-- impeccable:product-schema 1 -->

## Platform

adaptive

## Stack

One shared Rust and GPUI application for iOS and Android. Parallax supplies the patched GPUI mobile backends and host packaging.

## Users

Vietnamese manga readers using a phone to discover and read Hiên Truyện titles.

## Product Purpose

Bring the public and signed-in reader experience of Hiên Truyện to Android and iOS. Use the web as the reference and render the reader experience in GPUI, not an embedded site.

## Capabilities and Constraints

- Vietnamese-first UI. Preserve the gateway's access decisions and signed image delivery; do not bypass sign-in, human verification, or content eligibility.
- Target public discovery, creators, groups and profiles, manga and chapter reading, and the ordinary account features exposed by the web, including follows, reading history, ratings, comments, notifications, and account settings. A surface is complete only when its actual gateway behavior is wired up.
- Admin and group management panels are outside the reader experience. The current native app uses guest access until an approved sign-in handoff is implemented.
- The app is developed in a separate repository.

## Brand Commitments

Hiên Truyện is the public name. Inherit the existing Sơn Mài Khảm Trai identity and the original brand mark, while using mobile-safe layout and typography. Cover and chapter artwork take precedence over interface ornament.

## Evidence on Hand

The sibling web repository documents the existing reader scope and design, and the adjacent Rust gateway contains the public API contracts. No invented catalog content is mixed into the live reader.
