import { invoke } from "@tauri-apps/api/core";
import { open, save } from "@tauri-apps/plugin-dialog";
import type {
  BackupEntry,
  BuildInput,
  BuildStatsSummary,
  CharacterDetail,
  CharacterEdits,
  CharacterRenderScene,
  CharacterScanReport,
  DetailedMasteryState,
  MasteryIconBundle,
  ReferenceDatabase,
  ReleaseCheckResult,
  RenameResult,
  RespecRequest,
  SharedBuild,
  SharedCaravanSummary,
  SoundtrackTrack,
  TransferResult,
  WorkspaceStatus,
  WorldMapPayload,
} from "./types";

export function getAppVersion(): Promise<string> {
  return invoke<string>("get_app_version");
}

export function checkForUpdates(): Promise<ReleaseCheckResult> {
  return invoke<ReleaseCheckResult>("check_for_updates");
}

export function openReleaseUrl(url: string): Promise<void> {
  return invoke<void>("open_release_url", { url });
}

export function getWorkspaceStatus(): Promise<WorkspaceStatus> {
  return invoke<WorkspaceStatus>("get_workspace_status");
}

export function setCustomPaths(
  installDir: string | null,
  saveDir: string | null
): Promise<WorkspaceStatus> {
  return invoke<WorkspaceStatus>("set_custom_paths", {
    installDir,
    saveDir,
  });
}

export function listCharacters(): Promise<CharacterScanReport> {
  return invoke<CharacterScanReport>("list_characters");
}

export function loadCharacter(characterId: string): Promise<CharacterDetail> {
  return invoke<CharacterDetail>("load_character", { characterId });
}

export function getDetailedMasteries(
  characterId: string
): Promise<DetailedMasteryState> {
  return invoke<DetailedMasteryState>("get_detailed_masteries", { characterId });
}

export function applyRespec(
  characterId: string,
  expectedHashes: Record<string, string>,
  request: RespecRequest
): Promise<BackupEntry> {
  return invoke<BackupEntry>("apply_respec", {
    characterId,
    expectedHashes,
    request,
  });
}

export function deleteInventoryItem(
  characterId: string,
  expectedHashes: Record<string, string>,
  containerIndex: number,
  slot: number
): Promise<BackupEntry> {
  return invoke<BackupEntry>("delete_inventory_item", {
    characterId,
    expectedHashes,
    containerIndex,
    slot,
  });
}

export function transferInventoryItem(
  sourceCharacterId: string,
  sourceHashes: Record<string, string>,
  sourceContainer: number,
  sourceSlot: number,
  destCharacterId: string,
  destContainer: number
): Promise<TransferResult> {
  return invoke<TransferResult>("transfer_inventory_item", {
    sourceCharacterId,
    sourceHashes,
    sourceContainer,
    sourceSlot,
    destCharacterId,
    destContainer,
  });
}

export function getSharedCaravan(): Promise<SharedCaravanSummary> {
  return invoke<SharedCaravanSummary>("get_shared_caravan");
}

export function getReferenceDatabase(): Promise<ReferenceDatabase> {
  return invoke<ReferenceDatabase>("get_reference_database");
}

export function calculateSpeculativeBuild(
  input: BuildInput
): Promise<BuildStatsSummary> {
  return invoke<BuildStatsSummary>("calculate_speculative_build", { input });
}

export function importCharacterToPlanner(
  characterId: string
): Promise<SharedBuild> {
  return invoke<SharedBuild>("import_character_to_planner", { characterId });
}

export function encodeShareCode(shared: SharedBuild): Promise<string> {
  return invoke<string>("encode_share_code", { shared });
}

export function decodeShareCode(code: string): Promise<SharedBuild> {
  return invoke<SharedBuild>("decode_share_code", { code });
}

const masteryIconBundleCache = new Map<string, MasteryIconBundle>();

export function getCachedMasteryIconBundle(
  masteryId: string
): MasteryIconBundle | null {
  return masteryIconBundleCache.get(masteryId) ?? null;
}

export function getMasteryIconBundle(
  masteryId: string,
  activeKeys: string[],
  passiveKeys: string[]
): Promise<MasteryIconBundle> {
  const cached = masteryIconBundleCache.get(masteryId);
  if (
    cached &&
    activeKeys.every((k) => k in cached.skill_icons || activeKeys.length === 0) &&
    passiveKeys.every((k) => k in cached.skill_icons || passiveKeys.length === 0)
  ) {
    return Promise.resolve(cached);
  }
  return invoke<MasteryIconBundle>("get_mastery_icon_bundle", {
    masteryId,
    activeKeys,
    passiveKeys,
  }).then((bundle) => {
    const prev = masteryIconBundleCache.get(masteryId);
    const merged: MasteryIconBundle = prev
      ? {
          mastery_id: bundle.mastery_id,
          emblem_url: bundle.emblem_url ?? prev.emblem_url,
          skill_icons: { ...prev.skill_icons, ...bundle.skill_icons },
        }
      : bundle;
    masteryIconBundleCache.set(masteryId, merged);
    return merged;
  });
}

export function getItemIcon(gamePath: string): Promise<string | null> {
  return invoke<string | null>("get_item_icon", { gamePath });
}

export function getWorldMap(): Promise<WorldMapPayload> {
  return invoke<WorldMapPayload>("get_world_map");
}

export function getCharacter3DScene(
  equippedBySlot: Record<string, string>,
  isMale: boolean
): Promise<CharacterRenderScene> {
  return invoke<CharacterRenderScene>("get_character_3d_scene", {
    equippedBySlot,
    isMale,
  });
}

export function getAsset3DPreview(
  assetPath: string,
  kind: "item" | "creature"
): Promise<CharacterRenderScene> {
  return invoke<CharacterRenderScene>("get_asset_3d_preview", {
    assetPath,
    kind,
  });
}

export function listSoundtrack(): Promise<SoundtrackTrack[]> {
  return invoke<SoundtrackTrack[]>("list_soundtrack");
}

export function getSoundtrackAudio(trackIndex: number): Promise<ArrayBuffer> {
  return invoke<ArrayBuffer>("get_soundtrack_audio", { trackIndex });
}

export function exportSoundtrackTrack(
  trackIndex: number,
  destPath: string
): Promise<number> {
  return invoke<number>("export_soundtrack_track", { trackIndex, destPath });
}

export function applyCharacterEdits(
  characterId: string,
  expectedHashes: Record<string, string>,
  edits: CharacterEdits
): Promise<BackupEntry> {
  return invoke<BackupEntry>("apply_character_edits", {
    characterId,
    expectedHashes,
    edits,
  });
}

export function renameCharacter(
  characterId: string,
  expectedHashes: Record<string, string>,
  newName: string
): Promise<RenameResult> {
  return invoke<RenameResult>("rename_character", {
    characterId,
    expectedHashes,
    newName,
  });
}

export function listBackups(characterId: string): Promise<BackupEntry[]> {
  return invoke<BackupEntry[]>("list_backups", { characterId });
}

export function createManualBackup(
  characterId: string,
  reason?: string
): Promise<BackupEntry> {
  return invoke<BackupEntry>("create_manual_backup", {
    characterId,
    reason: reason ?? null,
  });
}

export function restoreBackup(
  characterId: string,
  backupId: string
): Promise<BackupEntry> {
  return invoke<BackupEntry>("restore_backup", { characterId, backupId });
}

export async function pickFolder(title: string): Promise<string | null> {
  const result = await open({ directory: true, multiple: false, title });
  return typeof result === "string" ? result : null;
}

export async function pickSaveOggPath(defaultName: string): Promise<string | null> {
  const result = await save({
    title: "Export Soundtrack Track (.ogg)",
    defaultPath: `${defaultName}.ogg`,
    filters: [{ name: "Ogg Vorbis Audio", extensions: ["ogg"] }],
  });
  return typeof result === "string" ? result : null;
}
