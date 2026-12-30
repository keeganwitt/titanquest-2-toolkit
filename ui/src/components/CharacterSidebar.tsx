import type {
  CharacterListItem,
  UnreadableCharacter,
  WorkspaceStatus,
} from "../types";
import { AppVersionWidget } from "./AppVersionWidget";

interface Props {
  status: WorkspaceStatus | null;
  characters: CharacterListItem[];
  unreadable: UnreadableCharacter[];
  selectedId: string | null;
  loading: boolean;
  onSelect: (id: string) => void;
  onRefresh: () => void;
  onSelectSaveRoot: (path: string) => void;
  onPickSaveDir: () => void;
  onPickInstallDir: () => void;
}

export function formatPlayTime(seconds: number): string {
  const hrs = Math.floor(seconds / 3600);
  const mins = Math.floor((seconds % 3600) / 60);
  if (hrs > 0) {
    return `${hrs}h ${mins}m`;
  }
  return `${mins}m`;
}

export function CharacterSidebar({
  status,
  characters,
  unreadable,
  selectedId,
  loading,
  onSelect,
  onRefresh,
  onSelectSaveRoot,
  onPickSaveDir,
  onPickInstallDir,
}: Props) {
  const gameRunning = Boolean(status?.running_process);
  const manifest = status?.manifest;
  const saveRoots = status?.environment.save_roots ?? [];
  const activeSaveDir = status?.environment.save_dir ?? "";
  const activeGameDir = status?.environment.install_dir ?? null;

  return (
    <aside className="sidebar">
      <div className="sidebar-header">
        <div className="brand-row">
          <img src="/icon.png" alt="Titan Quest II Toolkit" className="brand-icon" />
          <div>
            <h1 className="app-title">Titan Quest II Toolkit</h1>
          </div>
        </div>
        <AppVersionWidget />

        {(gameRunning || (manifest?.present && manifest.mismatched_entries.length > 0)) && (
          <div className="status-pills">
            {gameRunning && (
              <span className="pill err">
                Game Running ({status?.running_process}) — Editing Locked
              </span>
            )}
            {manifest?.present && manifest.mismatched_entries.length > 0 && (
              <span
                className="pill err"
                title="One or more save files do not match Saving.sav CRC32 checksums"
              >
                Save Checksum Mismatch ({manifest.mismatched_entries.length})
              </span>
            )}
          </div>
        )}
      </div>

      <div className="sidebar-section">
        <h3>Game Installation</h3>
        <div className="sidebar-path">
          {activeGameDir ?? "Not detected"}
        </div>
        <div className="status-pills" style={{ marginTop: 6 }}>
          {status?.environment.game_version && (
            <span className="pill gold">
              v{status.environment.game_version.split("-")[0]}
            </span>
          )}
          {status && status.localization_entries > 0 && (
            <span className="pill aegean" title="Local CSV string tables">
              {status.localization_tables} CSVs
            </span>
          )}
        </div>
        <button
          type="button"
          onClick={onPickInstallDir}
          disabled={loading}
          style={{ width: "100%", marginTop: 8 }}
        >
          Select Game Folder…
        </button>
      </div>

      <div className="sidebar-section">
        <h3>Save Location</h3>
        {saveRoots.length > 0 && (
          <select
            style={{ width: "100%", marginBottom: 8 }}
            value={activeSaveDir}
            disabled={loading}
            onChange={(e) => {
              if (e.target.value) {
                onSelectSaveRoot(e.target.value);
              }
            }}
          >
            {saveRoots.map((root) => (
              <option key={root.path} value={root.path}>
                {root.label} ({root.character_count})
              </option>
            ))}
          </select>
        )}
        <div style={{ display: "flex", gap: 6 }}>
          <button
            type="button"
            onClick={onPickSaveDir}
            disabled={loading}
            style={{ flex: 1 }}
          >
            Browse Save Folder…
          </button>
          <button
            type="button"
            onClick={onRefresh}
            disabled={loading}
            title="Rescan characters and manifest"
          >
            Refresh
          </button>
        </div>
        {activeSaveDir && (
          <div className="sidebar-path" style={{ marginTop: 6 }}>
            Folder: {activeSaveDir}
          </div>
        )}
      </div>

      <div className="character-list">
        {characters.length === 0 && unreadable.length === 0 ? (
          <div className="empty-state">
            {loading ? "Scanning saves…" : "No Titan Quest II characters found."}
          </div>
        ) : (
          <>
            {characters.map((ch) => (
              <button
                key={ch.id}
                className={`char-card ${ch.id === selectedId ? "selected" : ""}`}
                onClick={() => onSelect(ch.id)}
              >
                {ch.portrait_data_url ? (
                  <img src={ch.portrait_data_url} alt={ch.name} className="char-avatar" />
                ) : (
                  <div className="char-avatar" />
                )}
                <div className="char-card-meta">
                  <div className="char-card-name">{ch.name}</div>
                  <div className="char-card-sub">
                    Lv {ch.level} · {ch.mastery_title}
                  </div>
                  <div className="char-card-foot">
                    <span>{formatPlayTime(ch.play_time_seconds)}</span>
                    <span>UE {ch.engine_version}</span>
                  </div>
                </div>
              </button>
            ))}

            {unreadable.map((bad) => (
              <div
                key={`bad-${bad.id}`}
                className="char-card-unreadable"
                title={bad.error}
              >
                <div className="char-card-name">⚠ Unreadable Save</div>
                <div className="char-card-sub">{bad.header_file}</div>
                <div className="char-card-err">{bad.error}</div>
              </div>
            ))}
          </>
        )}
      </div>
    </aside>
  );
}
