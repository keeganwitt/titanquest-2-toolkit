# Titan Quest II Toolkit

An independent, open-source, local-first Windows desktop toolkit for **Titan Quest II** built with **Rust**, **Tauri v2**, and **React + TypeScript**.

All game strings, databases, soundtrack audio, and save data are read directly from your local Titan Quest II installation and `%LOCALAPPDATA%\TQ2\Saved\SaveGames`—no copyrighted assets are bundled and no external scraping is required.

## Screenshots

### Character sheet

Review the character's attributes, mastery points, discovered waypoints, and quest rewards.

![Apollonius's character sheet with attributes, combat records, and discovered waypoints](./docs/screenshots/character-sheet.png)

### Equipped gear

Inspect equipped items alongside a 3D preview of the character wearing them.

![Apollonius wearing equipped armor in the 3D viewer, with helmet details open](./docs/screenshots/equipped-gear.png)

### Build planner

Plan a Tempest with Warfare and Storm, then inspect active skills, Divinity tiers, and point budgets.

![Tempest build planner with the Warfare skill tree, Rain of Arrows selected, and point budgets](./docs/screenshots/build-planner.webp)

### Item codex

Filter the local item catalog to socketable charms and relics.

![Item codex filtered to socketables, showing charm icons and names](./docs/screenshots/item-codex.webp)

### World codex

Browse quests, buff shrines, rituals, and regions from the local game data.

![World codex with panels for quests, buff shrines and rituals, and world regions](./docs/screenshots/world-codex.webp)

## Implemented Features

- **Lossless UE5 GVAS v3 & `GrimSave` Core (`tq2-core`)**
  - Bit-exact round-trip parser & serializer supporting both UE `5.2.1` (`ue5_ver = 1009`) and UE `5.7.4` (`ue5_ver = 1018`) save files
  - Parses all five character save files (`Header`, `Data_Player`, `Data_PlayerLocal`, `Data_WorldCampaign`, `Data_WorldFluff`) plus `PublicCrossCharacterSaveData.sav`
  - Loads all 98 local CSV localization tables (`TQ2/Content/TQ2/Data/Text/**/*.csv`) to resolve class titles, skills, modifiers, items, shrines, and regions
- **Character Sheet, Attributes, Gold & Renaming**
  - Displays embedded JPEG character portraits (`m_CharacterPortraitData`), level & XP progress, play time, kills, strongest foe slain, discovered waypoints, and quest progress
  - Safe editing of Attribute Points (Unspent AP, Might, Knowledge, Agility, Vigor), Gold, and Unspent Mastery/Active/Passive Points
  - Safe inline character renaming across `Header.sav`, `Data_Player.sav`, and all character save filenames
- **Mastery & Skill Respec Studio**
  - Resolves every Active and Passive skill from `Data_PlayerLocal.sav` to localized names & descriptions
  - Interactive skill-rank and Divinity editing, one-click **Full Skill Refund**, and **Mastery Switching** across all 6 masteries (**Earth, Forge, Rogue, Spirit, Storm, Warfare**) with automatic `Header.sav` class title updates across all 21 class combinations
- **Equipment, Bags, Item Transfers & Shared Caravan**
  - Inspects equipped gear, character bags, and Softcore/Hardcore Shared Caravan tabs
  - Safely transfers items between bags or across characters (committing destination first with dated backups for both characters) and removes unwanted items
- **Local Game Codex**
  - **Masteries & Class Combinations:** All 6 masteries with full Active + Modifier and Passive + Feat trees plus all 21 class combinations
  - **Items, Uniques, Relics & Charms:** Searchable catalog indexed from `JsonMetaDataCache.json` and local CSVs
  - **Creatures & Bosses:** Filterable catalog of Bosses, Player Summons, Creatures, and NPCs
  - **Quests, Buff Shrines, Rituals & Regions:** Campaign quest index, shrines/rituals, and Greece regions
- **Built-In FMOD Soundtrack Player**
  - Persistent bottom media player decoding and streaming all 96 Vorbis tracks directly from local `TQ2/Content/FMOD/Desktop/music.bank` with play/pause, scrubbing, shuffle, repeat, volume, chapter filtering, and `.ogg` export
- **Write Safety & Automatic Backups**
  - Blocks all writes when `TQ2-Win64-Shipping.exe` or `TQ2.exe` is running
  - Enforces SHA-256 drift checks before writes and verifies `Saving.sav` per-file CRC32 checksums
  - Creates dated backups automatically before every edit, respec, transfer, rename, or restore, with atomic writes and one-click restore

## Documentation

- Contributor & agent guide: [`AGENTS.md`](./AGENTS.md)
- Binary & save format specification: [`docs/file-formats/01-ue5-gvas-and-grimsave.md`](./docs/file-formats/01-ue5-gvas-and-grimsave.md)

## Steam and Proton paths

On Linux, the toolkit can look up Steam game libraries, including native and Flatpak Steam installations, and locate saves in the game's Proton prefix. Linux installer builds and the Proton running-game write guard are tracked separately.

## Building a Release

On `main`, commit the version in `ui/src-tauri/tauri.conf.json` and push it to `origin/main`. From PowerShell, preview the tag, then run the script when ready.

```powershell
.\scripts\release.ps1 -WhatIf
.\scripts\release.ps1
```

Pushing the version tag starts the **Release build** workflow. Download the Windows MSI and NSIS installers from that run's **Artifacts** section.

## Running Locally

```powershell
# Run Rust core tests
cargo test -p tq2-core -- --nocapture

# Check Rust workspace
cargo check --workspace

# Launch the Tauri desktop app in development mode
Set-Location ui
pnpm install
pnpm tauri dev
```
