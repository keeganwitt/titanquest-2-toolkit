import { useEffect, useMemo, useState } from "react";
import { getWorldMap } from "../api";
import type {
  CharacterDetail,
  ReferenceDatabase,
  WorldMapMarker,
  WorldMapPayload,
} from "../types";

interface Props {
  database: ReferenceDatabase | null;
  character: CharacterDetail | null;
  onPickInstallDir?: () => void;
}

type SideView = "waypoints" | "shrines" | "quests" | "regions";
type StatusFilter = "all" | "done" | "missing";

interface SelectedDetail {
  title: string;
  subtitle: string;
  statusLabel: string;
  completed: boolean;
  description?: string;
  marker?: WorldMapMarker;
}

function normToken(s: string): string {
  return s.toLowerCase().replace(/[^a-z0-9]/g, "");
}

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
  const [statusFilter, setStatusFilter] = useState<StatusFilter>("all");
  const [filter, setFilter] = useState("");
  const [selected, setSelected] = useState<SelectedDetail | null>(null);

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

  const focusMarker = (marker: WorldMapMarker) => {
    if (!mapData) return;
    const targetZoom = Math.max(zoom, 1.15);
    const dx = (0.5 - marker.x_norm) * mapData.width * targetZoom;
    const dy = (0.5 - marker.y_norm) * mapData.height * targetZoom;
    setZoom(targetZoom);
    setPan({ x: dx, y: dy });
  };

  const discoveredWaypointTokens = useMemo(() => {
    const tokens: string[] = [];
    if (character?.last_town_hub) tokens.push(normToken(character.last_town_hub));
    for (const w of character?.waypoints ?? []) {
      tokens.push(normToken(w));
    }
    return tokens.filter((t) => t.length >= 3);
  }, [character]);

  const isWaypointDiscovered = (id: string, name: string): boolean => {
    const nid = normToken(id);
    const nname = normToken(name);
    return discoveredWaypointTokens.some(
      (t) =>
        (nid.length >= 3 && (nid.includes(t) || t.includes(nid))) ||
        (nname.length >= 3 && (nname.includes(t) || t.includes(nname)))
    );
  };

  const rewardTokens = useMemo(
    () =>
      (character?.obtained_rewards ?? [])
        .map(normToken)
        .filter((t) => t.length >= 4),
    [character]
  );

  const isShrineObtained = (key: string, name: string): boolean => {
    const nk = normToken(key);
    const nn = normToken(name);
    return rewardTokens.some(
      (t) =>
        (nk.length >= 4 && (nk.includes(t) || t.includes(nk))) ||
        (nn.length >= 4 && (nn.includes(t) || t.includes(nn)))
    );
  };

  const questGoalTokens = useMemo(
    () =>
      (character?.seen_quest_goals ?? [])
        .map(normToken)
        .filter((t) => t.length >= 4),
    [character]
  );

  const isQuestSeen = (assetName: string, displayName: string): boolean => {
    const na = normToken(assetName);
    const nd = normToken(displayName);
    return questGoalTokens.some(
      (t) =>
        (na.length >= 4 && (t.includes(na) || na.includes(t))) ||
        (nd.length >= 5 && (t.includes(nd) || nd.includes(t)))
    );
  };

  const isRegionVisited = (regionName: string): boolean => {
    const nr = normToken(regionName);
    if (nr.length < 3) return false;
    return (
      discoveredWaypointTokens.some((t) => t.includes(nr) || nr.includes(t)) ||
      questGoalTokens.some((t) => t.includes(nr))
    );
  };

  const waypointMarkers = useMemo(
    () => (mapData?.markers ?? []).filter((m) => m.kind === "waypoint"),
    [mapData]
  );
  const shrineMarkers = useMemo(
    () => (mapData?.markers ?? []).filter((m) => m.kind === "shrine"),
    [mapData]
  );

  const discoveredCount = useMemo(
    () =>
      waypointMarkers.filter((m) => isWaypointDiscovered(m.id, m.name)).length,
    // eslint-disable-next-line react-hooks/exhaustive-deps
    [waypointMarkers, discoveredWaypointTokens]
  );

  const q = filter.trim().toLowerCase();

  const matchesStatus = (done: boolean) => {
    if (statusFilter === "done") return done;
    if (statusFilter === "missing") return !done;
    return true;
  };

  const findMarkerForName = (name: string): WorldMapMarker | undefined => {
    const n = normToken(name);
    if (n.length < 3) return undefined;
    return (mapData?.markers ?? []).find((m) => {
      const mn = normToken(m.name);
      const mi = normToken(m.id);
      return mn.includes(n) || n.includes(mn) || mi.includes(n);
    });
  };

  return (
    <div className="worldmap-layout">
      <section className="card worldmap-stage-card">
        <div className="card-header">
          <div>
            <h2 className="card-title">Greece World Map</h2>
            {mapData && (
              <div style={{ fontSize: 11, color: "var(--text-muted)", marginTop: 2 }}>
                {waypointMarkers.length} waypoints ({discoveredCount} discovered) ·{" "}
                {shrineMarkers.length} ritual shrines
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
                setSelected(null);
              }}
            >
              Reset
            </button>
          </div>
        </div>

        {selected && (
          <div className="worldmap-selected-bar">
            <div>
              <strong style={{ color: "var(--gold-bright)" }}>{selected.title}</strong>
              <span style={{ fontSize: 12, color: "var(--text-muted)", marginLeft: 8 }}>
                {selected.subtitle}
              </span>
              {selected.description && (
                <div style={{ fontSize: 12, color: "var(--text-muted)", marginTop: 2 }}>
                  {selected.description}
                </div>
              )}
            </div>
            <span className={`pill ${selected.completed ? "ok" : "aegean"}`}>
              {selected.statusLabel}
            </span>
          </div>
        )}

        <div
          className={`worldmap-viewport ${dragging ? "dragging" : ""}`}
          onWheel={(e) => {
            e.preventDefault();
            const factor = e.deltaY < 0 ? 1.2 : 1 / 1.2;
            setZoom((z) => Math.min(3.5, Math.max(0.12, +(z * factor).toFixed(3))));
          }}
          onMouseDown={(e) => {
            if ((e.target as HTMLElement).closest(".worldmap-pin")) return;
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
              Loading Greece World Map from local game archives…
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
            <div
              className="worldmap-stage"
              style={{
                width: mapData.width,
                height: mapData.height,
                transform: `translate(${pan.x}px, ${pan.y}px) scale(${zoom})`,
              }}
            >
              <img
                src={mapData.image_data_url}
                alt="Titan Quest II Greece World Map"
                draggable={false}
                className="worldmap-img"
                width={mapData.width}
                height={mapData.height}
              />
              {mapData.markers.map((m) => {
                const discovered =
                  m.kind === "waypoint" && isWaypointDiscovered(m.id, m.name);
                const isSel = selected?.marker?.id === m.id;
                const invScale = 1 / Math.max(0.28, zoom);
                return (
                  <button
                    key={`${m.kind}-${m.id}`}
                    type="button"
                    className={`worldmap-pin kind-${m.kind} ${
                      discovered ? "discovered" : "undiscovered"
                    } ${isSel ? "selected" : ""}`}
                    style={{
                      left: `${m.x_norm * 100}%`,
                      top: `${m.y_norm * 100}%`,
                      transform: `translate(-50%, -50%) scale(${invScale})`,
                    }}
                    title={`${m.name} (${m.category}${
                      m.kind === "waypoint"
                        ? discovered
                          ? " · Discovered"
                          : " · Undiscovered"
                        : ""
                    })`}
                    onClick={(e) => {
                      e.stopPropagation();
                      focusMarker(m);
                      setSelected({
                        title: m.name,
                        subtitle: m.category,
                        statusLabel:
                          m.kind === "waypoint"
                            ? discovered
                              ? "Discovered"
                              : "Undiscovered"
                            : "Map Shrine",
                        completed: discovered,
                        marker: m,
                      });
                    }}
                  />
                );
              })}
            </div>
          )}
        </div>
      </section>

      <aside className="card worldmap-side">
        <div className="card-header">
          <h3 className="card-title">
            {character ? `${character.summary.name}'s Progress` : "Waypoints, Shrines & Quests"}
          </h3>
        </div>

        <div className="sub-tabs">
          <button
            type="button"
            className={`sub-tab ${sideView === "waypoints" ? "active" : ""}`}
            onClick={() => setSideView("waypoints")}
          >
            Waypoints ({discoveredCount}/{waypointMarkers.length || (character?.waypoints.length ?? 0)})
          </button>
          <button
            type="button"
            className={`sub-tab ${sideView === "shrines" ? "active" : ""}`}
            onClick={() => setSideView("shrines")}
          >
            Shrines ({shrineMarkers.length + (database?.shrines_and_rituals.length ?? 0)})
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

        <div style={{ display: "flex", gap: 6, marginBottom: 10 }}>
          <input
            type="search"
            placeholder="Search…"
            value={filter}
            onChange={(e) => setFilter(e.target.value)}
            style={{ flex: 1, minWidth: 0 }}
          />
          <select
            value={statusFilter}
            onChange={(e) => setStatusFilter(e.target.value as StatusFilter)}
            title="Filter by character status"
          >
            <option value="all">All</option>
            <option value="done">Completed</option>
            <option value="missing">Remaining</option>
          </select>
        </div>

        <div className="worldmap-list">
          {sideView === "waypoints" && (
            <>
              {waypointMarkers
                .filter(
                  (m) =>
                    (!q ||
                      m.name.toLowerCase().includes(q) ||
                      m.category.toLowerCase().includes(q)) &&
                    matchesStatus(isWaypointDiscovered(m.id, m.name))
                )
                .map((m) => {
                  const done = isWaypointDiscovered(m.id, m.name);
                  const active = selected?.marker?.id === m.id;
                  return (
                    <button
                      key={m.id}
                      type="button"
                      className={`skill-row worldmap-list-btn ${done ? "invested" : ""} ${
                        active ? "selected" : ""
                      }`}
                      onClick={() => {
                        focusMarker(m);
                        setSelected({
                          title: m.name,
                          subtitle: m.category,
                          statusLabel: done ? "Discovered" : "Undiscovered",
                          completed: done,
                          marker: m,
                        });
                      }}
                    >
                      <div className="skill-info">
                        <div className="skill-name">{m.name}</div>
                        <div className="skill-desc">{m.category}</div>
                      </div>
                      <span className={`pill ${done ? "ok" : ""}`}>
                        {done ? "✓ Found" : "Locked"}
                      </span>
                    </button>
                  );
                })}
            </>
          )}

          {sideView === "shrines" && (
            <>
              {shrineMarkers
                .filter((m) => !q || m.name.toLowerCase().includes(q))
                .map((m) => {
                  const active = selected?.marker?.id === m.id;
                  return (
                    <button
                      key={m.id}
                      type="button"
                      className={`skill-row worldmap-list-btn ${active ? "selected" : ""}`}
                      onClick={() => {
                        focusMarker(m);
                        setSelected({
                          title: m.name,
                          subtitle: m.category,
                          statusLabel: "Map Location",
                          completed: false,
                          marker: m,
                        });
                      }}
                    >
                      <div className="skill-info">
                        <div className="skill-name">{m.name}</div>
                        <div className="skill-desc">{m.category} · Click to locate on map</div>
                      </div>
                      <span className="pill gold">Pin</span>
                    </button>
                  );
                })}
              {(database?.shrines_and_rituals ?? [])
                .filter(
                  (s) =>
                    (!q || s.name.toLowerCase().includes(q)) &&
                    matchesStatus(isShrineObtained(s.key, s.name))
                )
                .map((s) => {
                  const done = isShrineObtained(s.key, s.name);
                  const active = selected?.title === s.name;
                  return (
                    <button
                      key={`${s.category}-${s.key}`}
                      type="button"
                      className={`skill-row worldmap-list-btn ${done ? "invested" : ""} ${
                        active ? "selected" : ""
                      }`}
                      onClick={() => {
                        const m = findMarkerForName(s.name);
                        if (m) focusMarker(m);
                        setSelected({
                          title: s.name,
                          subtitle: s.category,
                          statusLabel: done ? "Obtained" : "Unclaimed",
                          completed: done,
                          description: s.description || undefined,
                          marker: m,
                        });
                      }}
                    >
                      <div className="skill-info">
                        <div className="skill-name">
                          {s.name} <span className="pill gold">{s.category}</span>
                        </div>
                        {s.description && <div className="skill-desc">{s.description}</div>}
                      </div>
                      <span className={`pill ${done ? "ok" : ""}`}>
                        {done ? "✓ Done" : "Open"}
                      </span>
                    </button>
                  );
                })}
            </>
          )}

          {sideView === "quests" &&
            (database?.quests ?? [])
              .filter(
                (item) =>
                  (!q ||
                    item.display_name.toLowerCase().includes(q) ||
                    item.region.toLowerCase().includes(q)) &&
                  matchesStatus(isQuestSeen(item.asset_name, item.display_name))
              )
              .map((item) => {
                const seen = isQuestSeen(item.asset_name, item.display_name);
                const active = selected?.title === item.display_name;
                return (
                  <button
                    key={item.asset_path}
                    type="button"
                    className={`skill-row worldmap-list-btn ${seen ? "invested" : ""} ${
                      active ? "selected" : ""
                    }`}
                    onClick={() => {
                      const m = findMarkerForName(item.region);
                      if (m) focusMarker(m);
                      setSelected({
                        title: item.display_name,
                        subtitle: item.region,
                        statusLabel: seen ? "Seen / Active" : "Not Started",
                        completed: seen,
                        marker: m,
                      });
                    }}
                  >
                    <div className="skill-info">
                      <div className="skill-name">{item.display_name}</div>
                      <div className="skill-desc">{item.region}</div>
                    </div>
                    <span className={`pill ${seen ? "ok" : ""}`}>
                      {seen ? "✓ Seen" : "New"}
                    </span>
                  </button>
                );
              })}

          {sideView === "regions" &&
            (database?.map_areas ?? [])
              .filter(
                (a) =>
                  (!q || a.name.toLowerCase().includes(q)) &&
                  matchesStatus(isRegionVisited(a.name))
              )
              .map((a) => {
                const visited = isRegionVisited(a.name);
                const active = selected?.title === a.name;
                return (
                  <button
                    key={a.key}
                    type="button"
                    className={`skill-row worldmap-list-btn ${visited ? "invested" : ""} ${
                      active ? "selected" : ""
                    }`}
                    onClick={() => {
                      const m = findMarkerForName(a.name);
                      if (m) focusMarker(m);
                      setSelected({
                        title: a.name,
                        subtitle: "Greece Region",
                        statusLabel: visited ? "Visited" : "Unvisited",
                        completed: visited,
                        marker: m,
                      });
                    }}
                  >
                    <div className="skill-info">
                      <div className="skill-name">{a.name}</div>
                    </div>
                    <span className={`pill ${visited ? "ok" : ""}`}>
                      {visited ? "✓ Visited" : "Unexplored"}
                    </span>
                  </button>
                );
              })}
        </div>
      </aside>
    </div>
  );
}
