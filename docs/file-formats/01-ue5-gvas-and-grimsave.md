# Titan Quest II Save File Formats (UE5 GVAS, GrimSave & `Saving.sav`)

Verified empirically against Titan Quest II v`0.7.2` (UE `5.7.4`, `ue5_ver = 1018`) and legacy Early Access `.bak` saves (UE `5.2.1`, `ue5_ver = 1009`).

---

## 1. Save Directory Layout

Default Windows save location:

```text
%LOCALAPPDATA%\TQ2\Saved\SaveGames\
```

Each character has a stable prefix `<CharacterName>_<YYYY-MM-DD--HH-MM-SS>` and five paired `.sav` / `.bak` files:

| File Suffix | Root Class | Embedded Sections |
| :--- | :--- | :--- |
| `_Header.sav` | `/Script/TQ2Gameplay.TQ2SaveGameHeader` | Direct properties (`m_CharacterName`, JPEG `m_CharacterPortraitData`, `m_Level`, `m_MasteryTitle`, `m_TotalPlayTimeSeconds`, `m_VersionInfo`, etc.) |
| `_Data_Player.sav` | `/Script/GrimSave.GrimSaveGameData` | `PlayerState` (`TQ2PlayerStateSaveGame`), `TQ2CharacterAttributes` (`TQ2CharacterAttributesSaveGame`) |
| `_Data_PlayerLocal.sav` | `/Script/GrimSave.GrimSaveGameData` | `TQ2FogOfWar`, `Mastery` (`TQ2MasterySaveGame`), `SoloSelfFoundCaravan`, `MetaStats` (`TQ2PlayerMetaStatsSaveGame`), `CharacterSettings` |
| `_Data_WorldCampaign.sav` | `/Script/GrimSave.GrimSaveGameData` | `GrimQuests` (`GrimQuestSaveGame`) |
| `_Data_WorldFluff.sav` | `/Script/GrimSave.GrimSaveGameData` | `TQ2Difficulty`, `Torches`, `GrimDialogues`, `MapMarkers`, `QuestLog`, `RepeatableBossFights`, `TQ2TimeOfDay` |

Account-wide files:

- `PublicCrossCharacterSaveData.sav` — `CrossCharacterCaravan_Default` (Softcore shared stash) and `CrossCharacterCaravan_Hardcore` (Hardcore shared stash).
- `PublicCrossCharacterSaveData_Local.sav` — `TQ2MetaProgression` (`m_CompletedMainQuests`) and `Tutorials`.
- `Saving.sav` — Plaintext JSON manifest (`GrimSavingFileMarker`) recording per-file CRC32 checksums.
- `SaveDataWriteLock` — Zero-byte lock file touched while the game writes saves.

---

## 2. GVAS v3 Binary Format (UE 5.2 & UE 5.7.4)

All `.sav` and `.bak` files (except `Saving.sav`) are unencrypted Unreal Engine **GVAS v3**:

```text
[0..4]    magic: "GVAS"
[4..8]    save_game_version: u32 (= 3)
[8..12]   package_file_version_ue4: u32 (= 522)
[12..16]  package_file_version_ue5: u32 (1009 in UE 5.2.1; 1018 in UE 5.7.4)
[16..26]  engine_version: { major: u16, minor: u16, patch: u16, changelist: u32 }
          engine_branch: FString (e.g. "++TQ2S+tq2-beta-no-binaries")
          custom_version_format: u32 (= 3)
          custom_version_count: u32
          custom_versions: [{ guid: [u8; 16], version: i32 }; count]
          save_game_class_name: FString
```

### FString Encoding

- `len: i32`
- `len == 0`: empty string (0 payload bytes)
- `len > 0`: `len` UTF-8 bytes including a trailing `\0`
- `len < 0`: `(-len)` UTF-16LE code units (`(-len) * 2` bytes) including trailing `\u{0000}`

### Property Tag Encoding Branch (`package_file_version_ue5`)

#### UE 5.4+ (`package_file_version_ue5 >= 1012`, verified on `1018` / UE 5.7.4)

1. Leading `u8` (`0x00`) immediately after `save_game_class_name` (and at the start of every embedded `GrimSave` object payload).
2. Repeated property entries until `name == "None"`:
   - `name: FString`
   - `type_name: FPropertyTypeName` (recursive: `name: FString`, `param_count: u32`, `params: [FPropertyTypeName; param_count]`)
   - `size: u32` (byte length of value payload)
   - `flags: u8`:
     - `0x01`: `HasArrayIndex` -> followed by `array_index: i32`
     - `0x02`: `HasPropertyGuid` -> followed by `guid: [u8; 16]`
     - `0x04`: `HasPropertyExtensions` -> followed by `ext_flags: u8` (if `ext_flags & 0x02`, followed by 2 overridable bytes)
     - `0x08`: `HasBinaryOrNativeSerialize`
     - `0x10`: `BoolTrue` (for `BoolProperty`, `size == 0` and the boolean value lives in this flag bit)
     - `0x20`: `SkippedSerialize`
   - `value: [u8; size]`
3. Trailing bytes after `"None"` (typically 4 zero bytes `00 00 00 00`).

#### UE 5.2 (`package_file_version_ue5 < 1012`, verified on `1009` / UE 5.2.1)

No leading `0x00` byte after `save_game_class_name`. Each property tag uses the classic UE4/UE5.2 layout:

- `name: FString`, `type_name: FString`, `size: u32`, `array_index: i32`
- Type-specific metadata (`StructProperty`: struct name + 16-byte GUID; `BoolProperty`: `u8` value; `ByteProperty`/`EnumProperty`: enum name; `ArrayProperty`/`SetProperty`: inner type; `MapProperty`: key type + value type)
- `has_guid: u8` (+ optional 16-byte GUID)
- `value: [u8; size]`

---

## 3. `GrimSaveGameData` Embedded Sections

Every `_Data_*.sav` and `PublicCrossCharacterSaveData*.sav` file has a single root property:

- `m_SerializedSaveGameData: Struct<SerializedSaveGameData>`
  - `Category: Enum<ESaveGameCategories>` (optional; omitted when default)
  - `DataArray: Array<Struct<SaveGameData>>` (marked with `HasBinaryOrNativeSerialize` in UE 5.7)

Each `SaveGameData` element in `DataArray` uses native binary framing:

```text
section_name: FString   # e.g. "PlayerState", "TQ2CharacterAttributes", "Mastery"
class_path:   FString   # e.g. "/Script/TQ2Gameplay.TQ2PlayerStateSaveGame"
payload_len:  u32
payload:      [u8; payload_len]
```

Inside `payload`:
- For `ue5 >= 1012`: leading `u8` (`0x00`), standard UE 5.4+ property list ending in `"None"`, trailing `00 00 00 00`.
- For `ue5 < 1012`: standard UE 5.2 property list ending in `"None"`, trailing `00 00 00 00`.

---

## 4. Key Character & Inventory Structures

### `TQ2PlayerStateSaveGame` (`Data_Player.sav` -> `PlayerState`)

- `m_CharacterName: Str`
- `m_DiscoveredTeleportTargets: GameplayTagContainer` (`u32 count`, `FString[count]`)
- `m_LastVisitedTownHub: Struct<TQ2LocationTag>` -> `TagName: Name`
- `m_Inventories[0..6]`: Repeated `GrimItemContainerSaveData` (`array_index` selects container):
  - `[0]`: Main Inventory (`NumSlots = 176`)
  - `[2]`: Gold Pouch (`NumSlots = 1`, slot `0` holds `/JsonData/TQ2/Items/da_item_gold` with quantity in `Num`)
  - `[3]`: Reagent / Extended Storage (`NumSlots = 384`)
  - `[4]`: Secondary / Relic & Charm Bag (`NumSlots = 176`)
  - `[5]`: Active Pet Slot (`NumSlots = 1`)
- `m_Equipment[0]`: Equipped Gear (`NumSlots = 21`; verified slots: `0` Head, `1` Shoulders, `2` Torso, `3` Arms, `4` Weapon 1 Main, `7` Legs, `12` Health Potion, `13` Energy Potion)
- `m_ObtainedRewards: GameplayTagContainer`

Each `ItemsBySlot` map is `u32 num_removed (= 0)`, `u32 count`, followed by `count` pairs of `(slot_id: i32, GrimItemSlot property list)` containing `ItemHandle: Struct<GrimItemInstanceHandle>` and `Num: IntProperty`.

### `GrimItemInstanceHandle`

```text
package_path:      FString   # e.g. "/JsonData/TQ2/Items/1h_sword_normal_physical/da_weapon_..."
asset_name:        FString   # e.g. "da_weapon_..."
sub_path:          FString   # usually ""
has_instance_data: u32       # 0 = stackable currency (e.g. gold), 1 = full item instance
lead_byte:         u8        # 0x00
# If has_instance_data != 0:
#   UE 5.4+ (or 5.2) property list (m_GoldValue, m_BaseArmor, m_BaseAttackDamage, m_Level, m_Rarity, m_Affixes, m_CombinedTags, ...)
#   ending in "None" + trailing u32 (0)
```

### `TQ2CharacterAttributesSaveGame` (`Data_Player.sav` -> `TQ2CharacterAttributes`)

- `m_CharacterLevel: i32`
- `m_CurrentLevelProgress: f32` (0.0–1.0 XP bar progress)
- `m_CharacterAP: i32` (unspent Attribute Points)
- `m_AttributePointsVigor: i32` (and corresponding `Might` / `Knowledge` / `Agility` properties when invested)
- `m_HasValidSavedAttributes: bool`

### `TQ2MasterySaveGame` (`Data_PlayerLocal.sav` -> `Mastery`)

- `m_Masteries: Struct<TQ2MasterySaveData>` (tagged property list):
  - `Masteries: Array<Struct<TQ2MasteryInstance>>` (up to 2 slots; each has `pMasteryDescription`, `Tears`, `InvestedMasteryPoints`, `ActiveAbilities`, `PassiveAbilities`)
  - `ActivePoints: i32`, `PassivePoints: i32`, `MasteryPoints: i32`
  - `IsMasteryUpgradingUnlocked: bool`
  - `DefaultAbilities`, `BoundAbilitySets`, `ActiveSustainedAbilities`

---

## 5. `Saving.sav` Checksum Manifest

`Saving.sav` starts with the line `GrimSavingFileMarker\n` followed by UTF-8 JSON:

```json
{
  "Version": 2,
  "SavedFiles": {
    "<BaseName>": {
      "BackupFileChecksum": 3203605289,
      "HasBackup": true,
      "NewFileChecksum": 3581917738,
      "HasNewFile": true
    }
  },
  "Checksum": 22905095
}
```

- `NewFileChecksum` and `BackupFileChecksum` are standard IEEE **CRC32** (`crc32fast`) of the corresponding `.sav` and `.bak` files.
- The outer `Checksum` protects the manifest itself; if the manifest's outer checksum algorithm differs or mismatches, Titan Quest II cleanly regenerates `Saving.sav` if removed, while keeping `.sav` files intact. When updating saves, the toolkit updates `.sav` + `.bak` pairs cleanly and backs up `Saving.sav` before modifying or clearing it.
