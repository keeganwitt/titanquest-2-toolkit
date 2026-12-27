import { useCallback, useEffect, useState } from "react";
import {
  applyCharacterEdits,
  applyRespec,
  createManualBackup,
  deleteInventoryItem,
  getDetailedMasteries,
  getReferenceDatabase,
  getSharedCaravan,
  getWorkspaceStatus,
  listBackups,
  listCharacters,
  listSoundtrack,
  loadCharacter,
  pickFolder,
  renameCharacter,
  restoreBackup,
  setCustomPaths,
  transferInventoryItem,
} from "./api";
import { BackupHistoryPanel } from "./components/BackupHistoryPanel";
import { CharacterSheetPanel } from "./components/CharacterSheetPanel";
import { CharacterSidebar, formatPlayTime } from "./components/CharacterSidebar";
import { CodexPanel } from "./components/CodexPanel";
import { EquipmentBagsPanel } from "./components/EquipmentBagsPanel";
import { MasteriesPanel } from "./components/MasteriesPanel";
import { SharedCaravanPanel } from "./components/SharedCaravanPanel";
import { SoundtrackPlayer } from "./components/SoundtrackPlayer";
import type {
  BackupEntry,
  CharacterDetail,
  CharacterEdits,
  CharacterListItem,
  DetailedMasteryState,
  ReferenceDatabase,
  RespecRequest,
  SharedCaravanSummary,
  SoundtrackTrack,
  WorkspaceStatus,
} from "./types";

type ActiveTab = "sheet" | "gear" | "masteries" | "caravan" | "codex" | "backups";

export default function App() {
  const [status, setStatus] = useState<WorkspaceStatus | null>(null);
  const [characters, setCharacters] = useState<CharacterListItem[]>([]);
  const [selectedId, setSelectedId] = useState<string | null>(null);
  const [character, setCharacter] = useState<CharacterDetail | null>(null);
  const [detailedMasteries, setDetailedMasteries] =
    useState<DetailedMasteryState | null>(null);
  const [caravan, setCaravan] = useState<SharedCaravanSummary | null>(null);
  const [backups, setBackups] = useState<BackupEntry[]>([]);
  const [referenceDb, setReferenceDb] = useState<ReferenceDatabase | null>(null);
  const [soundtrackTracks, setSoundtrackTracks] = useState<SoundtrackTrack[]>([]);
  const [activeTab, setActiveTab] = useState<ActiveTab>("sheet");

  const [loading, setLoading] = useState(false);
  const [saving, setSaving] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const [notice, setNotice] = useState<string | null>(null);

  const [renaming, setRenaming] = useState(false);
  const [renameDraft, setRenameDraft] = useState("");

  const loadSelected = useCallback(async (charId: string) => {
    setError(null);
    try {
      const [detail, detailed, charBackups] = await Promise.all([
        loadCharacter(charId),
        getDetailedMasteries(charId).catch(() => null),
        listBackups(charId),
      ]);
      setCharacter(detail);
      setDetailedMasteries(detailed);
      setBackups(charBackups);
      setRenameDraft(detail.summary.name);
    } catch (e) {
      setError(String(e));
    }
  }, []);

  const refreshAll = useCallback(
    async (preferredId?: string | null) => {
      setLoading(true);
      setError(null);
      try {
        const [ws, chars, car, tracks, db] = await Promise.all([
          getWorkspaceStatus(),
          listCharacters(),
          getSharedCaravan(),
          listSoundtrack().catch(() => []),
          getReferenceDatabase().catch(() => null),
        ]);
        setStatus(ws);
        setCharacters(chars);
        setCaravan(car);
        setSoundtrackTracks(tracks);
        setReferenceDb(db);

        const targetId =
          preferredId && chars.some((c) => c.id === preferredId)
            ? preferredId
            : selectedId && chars.some((c) => c.id === selectedId)
              ? selectedId
              : chars[0]?.id ?? null;

        setSelectedId(targetId);
        if (targetId) {
          await loadSelected(targetId);
        } else {
          setCharacter(null);
          setDetailedMasteries(null);
          setBackups([]);
        }
      } catch (e) {
        setError(String(e));
      } finally {
        setLoading(false);
      }
    },
    [loadSelected, selectedId]
  );

  useEffect(() => {
    void refreshAll();
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, []);

  const handleSelectCharacter = async (id: string) => {
    setSelectedId(id);
    setRenaming(false);
    setNotice(null);
    await loadSelected(id);
  };

  const handlePickSaveDir = async () => {
    const dir = await pickFolder("Select Titan Quest II SaveGames Folder");
    if (!dir) return;
    setLoading(true);
    try {
      await setCustomPaths(status?.environment.install_dir ?? null, dir);
      await refreshAll(null);
      setNotice(`Loaded saves from ${dir}`);
    } catch (e) {
      setError(String(e));
    } finally {
      setLoading(false);
    }
  };

  const handlePickInstallDir = async () => {
    const dir = await pickFolder("Select Titan Quest II Installation Folder");
    if (!dir) return;
    setLoading(true);
    try {
      await setCustomPaths(dir, status?.environment.save_dir ?? null);
      await refreshAll(selectedId);
      setNotice(`Using Titan Quest II install at ${dir}`);
    } catch (e) {
      setError(String(e));
    } finally {
      setLoading(false);
    }
  };

  const handleApplyEdits = async (edits: CharacterEdits) => {
    if (!character) return;
    setSaving(true);
    setError(null);
    setNotice(null);
    try {
      const backup = await applyCharacterEdits(
        character.summary.id,
        character.file_hashes,
        edits
      );
      await refreshAll(character.summary.id);
      setNotice(`Changes saved safely. Automatic backup created: ${backup.backup_id}`);
    } catch (e) {
      setError(String(e));
    } finally {
      setSaving(false);
    }
  };

  const handleApplyRespec = async (req: RespecRequest) => {
    if (!character) return;
    setSaving(true);
    setError(null);
    setNotice(null);
    try {
      const backup = await applyRespec(
        character.summary.id,
        character.file_hashes,
        req
      );
      await refreshAll(character.summary.id);
      setNotice(`Respec applied safely. Backup created: ${backup.backup_id}`);
    } catch (e) {
      setError(String(e));
    } finally {
      setSaving(false);
    }
  };

  const handleDeleteItem = async (containerIndex: number, slot: number) => {
    if (!character) return;
    setSaving(true);
    setError(null);
    setNotice(null);
    try {
      const backup = await deleteInventoryItem(
        character.summary.id,
        character.file_hashes,
        containerIndex,
        slot
      );
      await refreshAll(character.summary.id);
      setNotice(`Item removed. Backup created: ${backup.backup_id}`);
    } catch (e) {
      setError(String(e));
    } finally {
      setSaving(false);
    }
  };

  const handleTransferItem = async (
    sourceContainer: number,
    sourceSlot: number,
    destCharacterId: string,
    destContainer: number
  ) => {
    if (!character) return;
    setSaving(true);
    setError(null);
    setNotice(null);
    try {
      const res = await transferInventoryItem(
        character.summary.id,
        character.file_hashes,
        sourceContainer,
        sourceSlot,
        destCharacterId,
        destContainer
      );
      await refreshAll(character.summary.id);
      setNotice(
        `Item transferred to slot ${res.destination_slot}. Backup created: ${res.source_backup.backup_id}`
      );
    } catch (e) {
      setError(String(e));
    } finally {
      setSaving(false);
    }
  };

  const handleRenameSubmit = async () => {
    if (!character) return;
    setSaving(true);
    setError(null);
    setNotice(null);
    try {
      const res = await renameCharacter(
        character.summary.id,
        character.file_hashes,
        renameDraft
      );
      setRenaming(false);
      await refreshAll(res.new_character_id);
      setNotice(
        `Character renamed cleanly. Backup created: ${res.backup.backup_id}`
      );
    } catch (e) {
      setError(String(e));
    } finally {
      setSaving(false);
    }
  };

  const handleCreateBackup = async () => {
    if (!character) return;
    setSaving(true);
    setError(null);
    try {
      const entry = await createManualBackup(character.summary.id, "manual");
      const updated = await listBackups(character.summary.id);
      setBackups(updated);
      setNotice(`Snapshot created: ${entry.backup_id}`);
    } catch (e) {
      setError(String(e));
    } finally {
      setSaving(false);
    }
  };

  const handleRestoreBackup = async (backupId: string) => {
    if (!character) return;
    setSaving(true);
    setError(null);
    setNotice(null);
    try {
      const pre = await restoreBackup(character.summary.id, backupId);
      await refreshAll(character.summary.id);
      setNotice(
        `Restored backup ${backupId}. Pre-restore safety snapshot saved as ${pre.backup_id}.`
      );
    } catch (e) {
      setError(String(e));
    } finally {
      setSaving(false);
    }
  };

  const gameRunning = Boolean(status?.running_process);

  return (
    <div className="app-root-layout">
      <div className="app-shell">
        <CharacterSidebar
          status={status}
          characters={characters}
          selectedId={selectedId}
          loading={loading}
          onSelect={handleSelectCharacter}
          onRefresh={() => void refreshAll(selectedId)}
          onPickSaveDir={() => void handlePickSaveDir()}
          onPickInstallDir={() => void handlePickInstallDir()}
        />

        <main className="main-area">
          <div className="greek-divider" />

          {gameRunning && (
            <div className="banner warn">
              <span>
                <strong>Titan Quest II is running ({status?.running_process}).</strong>{" "}
                Inspection is active, but all save edits, respecs, transfers, and restores are locked until the game is closed.
              </span>
              <button onClick={() => void refreshAll(selectedId)}>Recheck</button>
            </div>
          )}

          {error && (
            <div className="banner error">
              <span>{error}</span>
              <button onClick={() => setError(null)}>Dismiss</button>
            </div>
          )}

          {notice && (
            <div className="banner success">
              <span>{notice}</span>
              <button onClick={() => setNotice(null)}>Dismiss</button>
            </div>
          )}

          {character ? (
            <>
              <header className="hero-header">
                <div className="hero-identity">
                  {character.summary.portrait_data_url ? (
                    <img
                      src={character.summary.portrait_data_url}
                      alt={character.summary.name}
                      className="hero-portrait"
                    />
                  ) : (
                    <div className="hero-portrait" />
                  )}
                  <div>
                    <div className="hero-name-row">
                      {renaming ? (
                        <div className="rename-inline">
                          <input
                            value={renameDraft}
                            onChange={(e) => setRenameDraft(e.target.value)}
                            maxLength={32}
                            disabled={saving}
                          />
                          <button
                            className="primary"
                            disabled={saving || gameRunning}
                            onClick={() => void handleRenameSubmit()}
                          >
                            Save Name
                          </button>
                          <button
                            disabled={saving}
                            onClick={() => {
                              setRenaming(false);
                              setRenameDraft(character.summary.name);
                            }}
                          >
                            Cancel
                          </button>
                        </div>
                      ) : (
                        <>
                          <h2 className="hero-name">{character.summary.name}</h2>
                          <button
                            disabled={saving || gameRunning}
                            onClick={() => setRenaming(true)}
                            style={{ fontSize: 12, padding: "4px 9px" }}
                          >
                            Rename
                          </button>
                        </>
                      )}
                    </div>

                    <div className="hero-sub">
                      <span>
                        Level <strong>{character.attributes.level}</strong>{" "}
                        {character.summary.mastery_title}
                      </span>
                      <span>
                        Gold:{" "}
                        <strong style={{ color: "var(--gold-bright)" }}>
                          {character.gold.toLocaleString()}
                        </strong>
                      </span>
                      <span>
                        Play Time: {formatPlayTime(character.summary.play_time_seconds)}
                      </span>
                      <span>
                        Kills: {character.meta_stats.kill_counter.toLocaleString()}
                      </span>
                    </div>

                    <div
                      className="hero-xp-bar"
                      title={`Level XP progress: ${Math.round(character.attributes.level_progress * 100)}%`}
                    >
                      <div
                        className="hero-xp-fill"
                        style={{
                          width: `${Math.min(100, Math.max(0, character.attributes.level_progress * 100))}%`,
                        }}
                      />
                    </div>
                  </div>
                </div>

                <div className="hero-actions">
                  <button
                    className="secondary"
                    disabled={saving}
                    onClick={() => void handleCreateBackup()}
                  >
                    Snapshot Backup
                  </button>
                </div>
              </header>

              <nav className="tab-bar">
                <button
                  className={`tab-btn ${activeTab === "sheet" ? "active" : ""}`}
                  onClick={() => setActiveTab("sheet")}
                >
                  Character &amp; Stats
                </button>
                <button
                  className={`tab-btn ${activeTab === "masteries" ? "active" : ""}`}
                  onClick={() => setActiveTab("masteries")}
                >
                  Masteries &amp; Respec
                </button>
                <button
                  className={`tab-btn ${activeTab === "gear" ? "active" : ""}`}
                  onClick={() => setActiveTab("gear")}
                >
                  Equipment &amp; Bags ({character.equipment.length})
                </button>
                <button
                  className={`tab-btn ${activeTab === "caravan" ? "active" : ""}`}
                  onClick={() => setActiveTab("caravan")}
                >
                  Shared Caravan
                </button>
                <button
                  className={`tab-btn ${activeTab === "codex" ? "active" : ""}`}
                  onClick={() => setActiveTab("codex")}
                >
                  Codex
                </button>
                <button
                  className={`tab-btn ${activeTab === "backups" ? "active" : ""}`}
                  onClick={() => setActiveTab("backups")}
                >
                  Backups ({backups.length})
                </button>
              </nav>

              <div className="content-scroll">
                {activeTab === "sheet" && (
                  <CharacterSheetPanel
                    character={character}
                    gameRunning={gameRunning}
                    saving={saving}
                    onApplyEdits={handleApplyEdits}
                  />
                )}
                {activeTab === "masteries" && (
                  <MasteriesPanel
                    character={character}
                    detailed={detailedMasteries}
                    gameRunning={gameRunning}
                    saving={saving}
                    onApplyRespec={handleApplyRespec}
                  />
                )}
                {activeTab === "gear" && (
                  <EquipmentBagsPanel
                    character={character}
                    allCharacters={characters}
                    gameRunning={gameRunning}
                    saving={saving}
                    onDeleteItem={handleDeleteItem}
                    onTransferItem={handleTransferItem}
                  />
                )}
                {activeTab === "caravan" && (
                  <SharedCaravanPanel caravan={caravan} />
                )}
                {activeTab === "codex" && (
                  <CodexPanel database={referenceDb} character={character} />
                )}
                {activeTab === "backups" && (
                  <BackupHistoryPanel
                    backups={backups}
                    gameRunning={gameRunning}
                    busy={saving}
                    onCreateBackup={handleCreateBackup}
                    onRestoreBackup={handleRestoreBackup}
                  />
                )}
              </div>
            </>
          ) : (
            <div className="empty-state" style={{ marginTop: 80 }}>
              <h2 style={{ fontFamily: "var(--font-display)", color: "var(--gold)" }}>
                No Character Selected
              </h2>
              <p>
                Select a Titan Quest II character from the sidebar or point the toolkit to your{" "}
                <code>SaveGames</code> directory.
              </p>
            </div>
          )}
        </main>
      </div>

      <SoundtrackPlayer
        tracks={soundtrackTracks}
        onNotify={(msg) => setNotice(msg)}
        onError={(err) => setError(err)}
      />
    </div>
  );
}
