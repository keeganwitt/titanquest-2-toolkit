# AGENTS.md — Titan Quest II Toolkit

Engineering guide for AI agents and contributors working on **Titan Quest II Toolkit**, a local-first Windows desktop application (Rust + Tauri v2 + React/TypeScript) for Titan Quest II character inspection, editing, respec, inventory & shared caravan management, local game databases, and save safety.

---

## 1. Repository Layout

```text
titanquest-2-toolkit/
├── Cargo.toml                         # Rust workspace (tq2-core + ui/src-tauri)
├── crates/tq2-core/                   # Pure Rust library (no UI dependencies)
│   ├── src/
│   │   ├── gvas.rs                    # Lossless UE 5.2–5.7+ GVAS v3 parser & serializer
│   │   ├── grimsave.rs                # GrimSaveGameData sections, TQ2 character & caravan models
│   │   ├── saving_manifest.rs         # Saving.sav CRC32 manifest reader/updater
│   │   ├── discovery.rs               # Steam install detection & SaveGames scanning
│   │   ├── backup.rs                  # Running-game lock, SHA-256 checks, dated backups, atomic writes
│   │   ├── localization.rs            # Local CSV string-table loader (Content/TQ2/Data/Text)
│   │   └── error.rs                   # Typed Tq2Error enum
│   └── tests/
│       └── core_suite.rs              # Bit-exact round-trip & write-safety integration tests
├── ui/                                # Tauri v2 + React + TypeScript desktop app
│   ├── src/                           # React components, API bindings, types, ancient-Greek styles
│   └── src-tauri/                     # Async Tauri commands (spawn_blocking) & config
└── docs/file-formats/                 # Binary & archive format specifications
```

---

## 2. File Format Specifications (Required Reading Before Editing Parsers)

1. [UE5 GVAS, GrimSave & `Saving.sav` (`01-ue5-gvas-and-grimsave.md`)](./docs/file-formats/01-ue5-gvas-and-grimsave.md) — GVAS v3 header, UE 5.2 vs UE 5.4+ `FPropertyTypeName` tags, `GrimSaveGameData` embedded sections, `TQ2SaveGameHeader`, `TQ2PlayerStateSaveGame`, `TQ2CharacterAttributesSaveGame`, `TQ2MasterySaveGame`, `GrimItemInstanceHandle`, `PublicCrossCharacterSaveData.sav`, and `Saving.sav` CRC32 manifest.

---

## 3. Core Architectural & Safety Rules

- **Local game data only:** Never scrape external fan wikis or databases. Read localization CSVs, `JsonMetaDataCache.json`, `.pak`, `.utoc`/`.ucas`, and FMOD banks directly from the user's local Titan Quest II installation.
- **Lossless GVAS round-trip:** Titan Quest II is actively evolving across Early Access updates. Never drop unknown properties, custom versions, trailing bytes, or unrecognized native structs—preserve raw bytes verbatim so any untouched field serializes bit-for-bit identically.
- **Never mutate real player saves in tests:** Automated tests may open `%LOCALAPPDATA%\TQ2\Saved\SaveGames` read-only for round-trip verification, and must perform all write/mutation tests inside `tempfile::tempdir()`.
- **Mandatory write-safety invariants (`BackupManager`):**
  1. Block all writes when `TQ2-Win64-Shipping.exe` or `TQ2.exe` is running (`Tq2Error::GameIsRunning`).
  2. Verify source SHA-256 has not changed externally since load (`Tq2Error::SourceModifiedExternally`).
  3. Snapshot a dated backup of all touched `.sav` files (plus `Saving.sav`) before mutating.
  4. Re-parse serialized bytes before committing via atomic write (temp file + rename).
  5. Keep `Saving.sav` per-file CRC32 checksums synchronized (or safely refreshed) alongside modified `.sav` files.
- **Keep the Tauri UI responsive:** Run file/archive I/O inside `async fn` Tauri commands using `tauri::async_runtime::spawn_blocking`.

---

## 4. Build, Test & Verification Commands (Windows PowerShell)

```powershell
# Rust core tests
cargo test -p tq2-core -- --nocapture

# Rust workspace compile check
cargo check --workspace

# Frontend type-check & production build
Set-Location ui; pnpm build; Set-Location ..

# Launch desktop app in dev mode
Set-Location ui; pnpm tauri dev
```

---

## 5. Code Style

- **Comments:** Default to none; prefer clear names. Add a short comment (max 2 lines) only for external constraints (binary quirks, UE serialization rules), decisions that look like bugs, or failed alternatives.
- **Git worktrees:** Place worktrees inside `.worktrees/` within the repository root.
