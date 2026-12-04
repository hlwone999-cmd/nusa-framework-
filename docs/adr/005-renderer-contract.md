# ADR-005: Kontrak renderer

Status: **Proposed**

Saat ini dua renderer (web, native) berbagi interpreter JS dan format wire, tanpa trait
Rust bersama. Handoff 4.1 meminta agar crate/trait tidak dibuat sebelum abstraksinya
terbukti perlu.

Usulan: tunda trait `Renderer` sampai ada renderer ketiga (mis. renderer uji/mock di
`nusa-testing`). Sementara itu kontraknya adalah protokol wire (ADR-003) dan
`Runtime::{mount, dispatch, update_if_dirty}`.
