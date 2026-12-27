import { invoke } from "@tauri-apps/api/core";
import { open, save } from "@tauri-apps/plugin-dialog";
import type {
  BackupEntry,
  CharacterDetail,
  CharacterEdits,
  CharacterListItem,
  DetailedMasteryState,
  ReferenceDatabase,
  RenameResult,
  RespecRequest,
  SharedCaravanSummary,
  SoundtrackTrack,
  TransferResult,
  WorkspaceStatus,
} from "./types";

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

export function listCharacters(): Promise<CharacterListItem[]> {
  return invoke<CharacterListItem[]>("list_characters");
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

export function listSoundtrack(): Promise<SoundtrackTrack[]> {
  return invoke<SoundtrackTrack[]>("list_soundtrack");
}

export function getSoundtrackAudio(trackIndex: number): Promise<string> {
  return invoke<string>("get_soundtrack_audio", { trackIndex });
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
