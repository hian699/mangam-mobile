# Product

<!-- impeccable:product-schema 1 -->

## Platform

adaptive

## Stack

One shared Rust and GPUI application for iOS and Android. Parallax supplies the patched GPUI mobile backends and host packaging.

## Users

Vietnamese manga readers using a phone to discover and read Hiên Truyện titles.

## Product Purpose

Ship a guest reader that supports discovery, keyword search, title details, chapter selection and reading on Android and iOS. Reuse the existing gateway, and leave the web app untouched.

## Capabilities and Constraints

- Vietnamese-first UI. Preserve the gateway's access decisions and signed image delivery; do not add a bypass to support guests.
- Sign-in, follows, synced progress, ratings, notifications, offline downloads, and administration are out of scope for this release.
- The app is developed in a separate repository.

## Brand Commitments

Hiên Truyện is the public name. Inherit the existing Sơn Mài Khảm Trai identity and the original brand mark, while using mobile-safe layout and typography. Cover and chapter artwork take precedence over interface ornament.

## Evidence on Hand

The sibling web repository documents the existing reader scope and design, and the adjacent Rust gateway contains the public API contracts. No invented catalog content is mixed into the live reader.
