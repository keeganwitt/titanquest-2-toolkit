import { useEffect, useState } from "react";
import { getWorldMap } from "../api";
import type { CharacterDetail, ReferenceDatabase, WorldMapPayload } from "../types";

interface Props {
  database: ReferenceDatabase | null;
  character: CharacterDetail | null;
  onPickInstallDir?: () => void;
}

type SideView = "waypoints" | "shrines" | "quests" | "regions";

export function WorldMapShrinesPanel({
  database,
  character,
  onPickInstallDir,
}: Props) {
  const [mapData, setMapData] = useState<WorldMapPayload | null>(null);
  const [loadingMap, setLoadingMap] = useState(false);
  const [mapError, setMapError] = useState<string | null>(null);

  const [zoom, setZoom] = useState(0.35);
  const [pan, setPan] = useState({ x: 0, y: 0 });
  const [dragging, setDragging] = useState(false);
  const [dragStart, setDragStart] = useState({ x: 0, y: 0 });

  const [sideView, setSideView] = useState<SideView>("waypoints");
  const [filter, setFilter] = useState("");

  useEffect(() => {
    let cancelled = false;
    setLoadingMap(true);
    setMapError(null);
    void getWorldMap()
      .then((payload) => {
        if (!cancelled) setMapData(payload);
      })
      .catch((e) => {
        if (!cancelled) setMapError(String(e));
      })
      .finally(() => {
        if (!cancelled) setLoadingMap(false);
      });
    return () => {
      cancelled = true;
    };
  }, []);

  const q = filter.trim().toLowerCase();

  return (
    <div className="worldmap-layout">
      <section className="card worldmap-stage-card">
        <div className="card-header">
          <div>
            <h2 className="card-title">Greece World Map</h2>
            {mapData && (
              <div style={{ fontSize: 11, color: "var(--text-muted)", marginTop: 2 }}>
                Stitched locally from {mapData.tiles_decoded} IoStore tiles ({mapData.tile_cols}×
                {mapData.tile_rows}, {mapData.width}×{mapData.height}px)
              </div>
            )}
          </div>
          <div style={{ display: "flex", gap: 6, alignItems: "center" }}>
            <button onClick={() => setZoom((z) => Math.max(0.12, +(z / 1.3).toFixed(3)))}>
              −
            </button>
            <span className="pill gold">{Math.round(zoom * 100)}%</span>
            <button onClick={() => setZoom((z) => Math.min(3.5, +(z * 1.3).toFixed(3)))}>
              +
            </button>
            <button
              onClick={() => {
                setZoom(0.35);
                setPan({ x: 0, y: 0 });
              }}
            >
              Reset
            </button>
          </div>
        </div>

        <div
          className={`worldmap-viewport ${dragging ? "dragging" : ""}`}
          onWheel={(e) => {
            e.preventDefault();
            const factor = e.deltaY < 0 ? 1.2 : 1 / 1.2;
            setZoom((z) => Math.min(3.5, Math.max(0.12, +(z * factor).toFixed(3))));
          }}
          onMouseDown={(e) => {
            setDragging(true);
            setDragStart({ x: e.clientX - pan.x, y: e.clientY - pan.y });
          }}
          onMouseMove={(e) => {
            if (!dragging) return;
            setPan({ x: e.clientX - dragStart.x, y: e.clientY - dragStart.y });
          }}
          onMouseUp={() => setDragging(false)}
          onMouseLeave={() => setDragging(false)}
        >
          {loadingMap && (
            <div className="empty-state">
              Stitching Greece World Map from local TQ2-Windows.utoc tiles (cached after first load)…
            </div>
          )}
          {mapError && (
            <div className="empty-state" style={{ maxWidth: 420 }}>
              <div style={{ color: "var(--gold-bright)", fontWeight: 600, marginBottom: 6 }}>
                World Map Unavailable
              </div>
              <div style={{ fontSize: 12, color: "var(--text-muted)", marginBottom: 12 }}>
                {mapError}
              </div>
              {onPickInstallDir && (
                <button type="button" onClick={onPickInstallDir}>
                  Select Game Folder…
                </button>
              )}
            </div>
          )}
          {mapData && (
            <img
              src={mapData.image_data_url}
              alt="Titan Quest II Greece World Map"
              draggable={false}
              className="worldmap-img"
              style={{
                transform: `translate(${pan.x}px, ${pan.y}px) scale(${zoom})`,
              }}
            />
          )}
        </div>
      </section>

      <aside className="card worldmap-side">
        <div className="card-header">
          <h3 className="card-title">Waypoints, Shrines &amp; Quests</h3>
        </div>

        <div className="sub-tabs">
          <button
            type="button"
            className={`sub-tab ${sideView === "waypoints" ? "active" : ""}`}
            onClick={() => setSideView("waypoints")}
          >
            Waypoints ({character?.waypoints.length ?? 0})
          </button>
          <button
            type="button"
            className={`sub-tab ${sideView === "shrines" ? "active" : ""}`}
            onClick={() => setSideView("shrines")}
          >
            Shrines ({database?.shrines_and_rituals.length ?? 0})
          </button>
          <button
            type="button"
            className={`sub-tab ${sideView === "quests" ? "active" : ""}`}
            onClick={() => setSideView("quests")}
          >
            Quests ({database?.quests.length ?? 0})
          </button>
          <button
            type="button"
            className={`sub-tab ${sideView === "regions" ? "active" : ""}`}
            onClick={() => setSideView("regions")}
          >
            Regions ({database?.map_areas.length ?? 0})
          </button>
        </div>

        <input
          type="search"
          placeholder="Search…"
          value={filter}
          onChange={(e) => setFilter(e.target.value)}
          style={{ width: "100%", marginBottom: 10 }}
        />

        <div className="worldmap-list">
          {sideView === "waypoints" && (
            <>
              {!character ? (
                <div className="empty-state" style={{ padding: 16 }}>
                  Select a character to see their discovered teleport shrines and town hubs.
                </div>
              ) : (
                <>
                  {character.last_town_hub && (
                    <div className="skill-row invested">
                      <div className="skill-info">
                        <div className="skill-name">Last Town Hub</div>
                        <div className="skill-desc">{character.last_town_hub}</div>
                      </div>
                    </div>
                  )}
                  {character.waypoints
                    .filter((w) => !q || w.toLowerCase().includes(q))
                    .map((wp) => (
                      <div key={wp} className="skill-row">
                        <div className="skill-info">
                          <div className="skill-name">{wp}</div>
                          <div className="skill-desc">Discovered Teleport Target</div>
                        </div>
                      </div>
                    ))}
                </>
              )}
            </>
          )}

          {sideView === "shrines" &&
            (database?.shrines_and_rituals ?? [])
              .filter((s) => !q || s.name.toLowerCase().includes(q))
              .map((s) => (
                <div key={`${s.category}-${s.key}`} className="skill-row">
                  <div className="skill-info">
                    <div className="skill-name">
                      {s.name} <span className="pill gold">{s.category}</span>
                    </div>
                    {s.description && <div className="skill-desc">{s.description}</div>}
                  </div>
                </div>
              ))}

          {sideView === "quests" &&
            (database?.quests ?? [])
              .filter(
                (item) =>
                  !q ||
                  item.display_name.toLowerCase().includes(q) ||
                  item.region.toLowerCase().includes(q)
              )
              .map((item) => (
                <div key={item.asset_path} className="skill-row">
                  <div className="skill-info">
                    <div className="skill-name">{item.display_name}</div>
                    <div className="skill-desc">{item.region}</div>
                  </div>
                </div>
              ))}

          {sideView === "regions" &&
            (database?.map_areas ?? [])
              .filter((a) => !q || a.name.toLowerCase().includes(q))
              .map((a) => (
                <div key={a.key} className="skill-row">
                  <div className="skill-info">
                    <div className="skill-name">{a.name}</div>
                  </div>
                </div>
              ))}
        </div>
      </aside>
    </div>
  );
}
