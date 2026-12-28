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
import { BuildPlannerPanel } from "./components/BuildPlannerPanel";
import { CharacterSheetPanel } from "./components/CharacterSheetPanel";
import { CharacterSidebar, formatPlayTime } from "./components/CharacterSidebar";
import { CodexPanel } from "./components/CodexPanel";
import { EquipmentBagsPanel } from "./components/EquipmentBagsPanel";
import { MasteriesPanel } from "./components/MasteriesPanel";
import { SharedCaravanPanel } from "./components/SharedCaravanPanel";
import { SoundtrackPlayer } from "./components/SoundtrackPlayer";
import { WorldMapShrinesPanel } from "./components/WorldMapShrinesPanel";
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
  UnreadableCharacter,
  WorkspaceStatus,
} from "./types";

type TopSection = "character" | "caravan" | "planner" | "database";
type CharacterTab = "sheet" | "masteries" | "gear" | "map_shrines" | "backups";

export default function App() {
  const [status, setStatus] = useState<WorkspaceStatus | null>(null);
  const [characters, setCharacters] = useState<CharacterListItem[]>([]);
  const [unreadableChars, setUnreadableChars] = useState<UnreadableCharacter[]>([]);
  const [selectedId, setSelectedId] = useState<string | null>(null);
  const [character, setCharacter] = useState<CharacterDetail | null>(null);
  const [detailedMasteries, setDetailedMasteries] =
    useState<DetailedMasteryState | null>(null);
  const [caravan, setCaravan] = useState<SharedCaravanSummary | null>(null);
  const [caravanError, setCaravanError] = useState<string | null>(null);
  const [backups, setBackups] = useState<BackupEntry[]>([]);
  const [referenceDb, setReferenceDb] = useState<ReferenceDatabase | null>(null);
  const [soundtrackTracks, setSoundtrackTracks] = useState<SoundtrackTrack[]>([]);

  const [section, setSection] = useState<TopSection>("character");
  const [charTab, setCharTab] = useState<CharacterTab>("sheet");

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
        let nextCaravanErr: string | null = null;
        const [ws, scanReport, car, tracks, db] = await Promise.all([
          getWorkspaceStatus(),
          listCharacters().catch((e) => {
            setError(`Could not scan saves: ${String(e)}`);
            return { characters: [], unreadable: [] };
          }),
          getSharedCaravan().catch((e) => {
            nextCaravanErr = String(e);
            return null;
          }),
          listSoundtrack().catch(() => []),
          getReferenceDatabase().catch(() => null),
        ]);
        const chars = scanReport.characters;
        setStatus(ws);
        setCharacters(chars);
        setUnreadableChars(scanReport.unreadable);
        setCaravan(car);
        setCaravanError(nextCaravanErr);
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
    setSection("character");
    setRenaming(false);
    setNotice(null);
    await loadSelected(id);
  };

  const handleSelectSaveRoot = async (dir: string) => {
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

  const handlePickSaveDir = async () => {
    const dir = await pickFolder("Select Titan Quest II SaveGames Folder");
    if (!dir) return;
    await handleSelectSaveRoot(dir);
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
          unreadable={unreadableChars}
          selectedId={selectedId}
          loading={loading}
          onSelect={handleSelectCharacter}
          onRefresh={() => void refreshAll(selectedId)}
          onSelectSaveRoot={(dir) => void handleSelectSaveRoot(dir)}
          onPickSaveDir={() => void handlePickSaveDir()}
          onPickInstallDir={() => void handlePickInstallDir()}
        />

        <main className="main-area">
          <div className="greek-divider" />

          <nav className="top-section-bar">
            <div className="top-nav-group">
              <span className="top-nav-label">Character</span>
              <button
                className={`top-section-btn ${section === "character" ? "active" : ""}`}
                onClick={() => setSection("character")}
              >
                {character ? character.summary.name : "Select Character"}
              </button>
            </div>

            <div className="top-nav-divider" />

            <div className="top-nav-group">
              <span className="top-nav-label">Account &amp; Tools</span>
              <button
                className={`top-section-btn ${section === "caravan" ? "active" : ""}`}
                onClick={() => setSection("caravan")}
              >
                Shared Caravan
              </button>
              <button
                className={`top-section-btn ${section === "planner" ? "active" : ""}`}
                onClick={() => setSection("planner")}
              >
                Build Planner
              </button>
              <button
                className={`top-section-btn ${section === "database" ? "active" : ""}`}
                onClick={() => setSection("database")}
              >
                Database
              </button>
            </div>
          </nav>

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

          {section === "character" && (
            <>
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
                      className={`tab-btn ${charTab === "sheet" ? "active" : ""}`}
                      onClick={() => setCharTab("sheet")}
                    >
                      Character &amp; Stats
                    </button>
                    <button
                      className={`tab-btn ${charTab === "masteries" ? "active" : ""}`}
                      onClick={() => setCharTab("masteries")}
                    >
                      Masteries &amp; Respec
                    </button>
                    <button
                      className={`tab-btn ${charTab === "gear" ? "active" : ""}`}
                      onClick={() => setCharTab("gear")}
                    >
                      Equipment &amp; Bags
                    </button>
                    <button
                      className={`tab-btn ${charTab === "map_shrines" ? "active" : ""}`}
                      onClick={() => setCharTab("map_shrines")}
                    >
                      Map &amp; Shrines
                    </button>
                    <button
                      className={`tab-btn ${charTab === "backups" ? "active" : ""}`}
                      onClick={() => setCharTab("backups")}
                    >
                      Restore History ({backups.length})
                    </button>
                  </nav>

                  <div className="content-scroll">
                    {charTab === "sheet" && (
                      <CharacterSheetPanel
                        character={character}
                        gameRunning={gameRunning}
                        saving={saving}
                        onApplyEdits={handleApplyEdits}
                      />
                    )}
                    {charTab === "masteries" && (
                      <MasteriesPanel
                        character={character}
                        detailed={detailedMasteries}
                        gameRunning={gameRunning}
                        saving={saving}
                        onApplyRespec={handleApplyRespec}
                      />
                    )}
                    {charTab === "gear" && (
                      <EquipmentBagsPanel
                        character={character}
                        allCharacters={characters}
                        gameRunning={gameRunning}
                        saving={saving}
                        onDeleteItem={handleDeleteItem}
                        onTransferItem={handleTransferItem}
                        onPickInstallDir={() => void handlePickInstallDir()}
                      />
                    )}
                    {charTab === "map_shrines" && (
                      <WorldMapShrinesPanel
                        database={referenceDb}
                        character={character}
                        onPickInstallDir={() => void handlePickInstallDir()}
                      />
                    )}
                    {charTab === "backups" && (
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
                    Select a Character
                  </h2>
                  <p>
                    Pick a character from the sidebar to inspect stats, respec, gear, or map
                    shrines — or use <strong>Shared Caravan</strong>,{" "}
                    <strong>Build Planner</strong>, or <strong>Database</strong> above.
                  </p>
                </div>
              )}
            </>
          )}

          {section === "caravan" && (
            <div className="content-scroll">
              {caravanError && (
                <div className="banner error" style={{ marginBottom: 12 }}>
                  Could not load Shared Caravan (<code>PublicCrossCharacterSaveData.sav</code> may
                  be corrupted or from a newer game version): {caravanError}
                </div>
              )}
              <SharedCaravanPanel caravan={caravan} />
            </div>
          )}

          {section === "planner" && (
            <div className="content-scroll">
              <BuildPlannerPanel
                database={referenceDb}
                character={character}
                onNotify={(msg) => setNotice(msg)}
                onError={(err) => setError(err)}
                onPickInstallDir={() => void handlePickInstallDir()}
              />
            </div>
          )}

          {section === "database" && (
            <div className="content-scroll">
              <CodexPanel database={referenceDb} character={character} />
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
