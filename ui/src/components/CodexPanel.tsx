import { useEffect, useMemo, useState } from "react";
import { getItemIcon } from "../api";
import type { CharacterDetail, ReferenceDatabase } from "../types";
import { Character3DViewer } from "./Character3DViewer";

interface CodexPreviewTarget {
  kind: "item" | "creature";
  title: string;
  subtitle: string;
  assetPath: string;
  badge?: string;
}

interface Props {
  database: ReferenceDatabase | null;
  character: CharacterDetail | null;
}

type CodexSection = "masteries" | "items" | "creatures" | "world";

export function CodexPanel({ database, character }: Props) {
  const [section, setSection] = useState<CodexSection>("masteries");
  const [search, setSearch] = useState("");
  const [itemCat, setItemCat] = useState("All");
  const [uniquesOnly, setUniquesOnly] = useState(false);
  const [creatureCat, setCreatureCat] = useState("All");
  const [selectedMasteryId, setSelectedMasteryId] = useState("warfare");
  const [preview, setPreview] = useState<CodexPreviewTarget | null>(null);
  const [previewIcon, setPreviewIcon] = useState<string | null>(null);

  useEffect(() => {
    if (!preview || preview.kind !== "item") {
      setPreviewIcon(null);
      return;
    }
    let cancelled = false;
    void getItemIcon(preview.assetPath)
      .then((u) => {
        if (!cancelled) setPreviewIcon(u);
      })
      .catch(() => {
        if (!cancelled) setPreviewIcon(null);
      });
    return () => {
      cancelled = true;
    };
  }, [preview]);

  const query = search.trim().toLowerCase();

  const itemCategories = useMemo(() => {
    if (!database) return ["All"];
    const set = new Set(database.items.map((i) => i.category));
    return ["All", ...Array.from(set).sort()];
  }, [database]);

  const filteredItems = useMemo(() => {
    if (!database) return [];
    return database.items.filter((it) => {
      if (itemCat !== "All" && it.category !== itemCat) return false;
      if (uniquesOnly && !it.is_unique) return false;
      if (!query) return true;
      return (
        it.display_name.toLowerCase().includes(query) ||
        it.sub_category.toLowerCase().includes(query) ||
        it.asset_name.toLowerCase().includes(query)
      );
    });
  }, [database, itemCat, uniquesOnly, query]);

  const filteredCreatures = useMemo(() => {
    if (!database) return [];
    return database.creatures.filter((cr) => {
      if (creatureCat !== "All" && cr.category !== creatureCat) return false;
      if (!query) return true;
      return (
        cr.display_name.toLowerCase().includes(query) ||
        cr.asset_name.toLowerCase().includes(query)
      );
    });
  }, [database, creatureCat, query]);

  const filteredQuests = useMemo(() => {
    if (!database) return [];
    if (!query) return database.quests;
    return database.quests.filter(
      (q) =>
        q.display_name.toLowerCase().includes(query) ||
        q.region.toLowerCase().includes(query)
    );
  }, [database, query]);

  if (!database) {
    return (
      <div className="card empty-state">
        Local Titan Quest II game installation not loaded yet. Point the Game folder to your Steam install to browse the local database.
      </div>
    );
  }

  const activeMastery =
    database.masteries.find((m) => m.id === selectedMasteryId) ??
    database.masteries[0];

  return (
    <div style={{ display: "flex", flexDirection: "column", gap: 16 }}>
      <section className="card">
        <div className="card-header" style={{ marginBottom: 10 }}>
          <h2 className="card-title">Local Game Codex</h2>
          <div className="status-pills" style={{ marginTop: 0 }}>
            <span className="pill gold">{database.masteries.length} Masteries</span>
            <span className="pill aegean">{database.items.length} Items</span>
            <span className="pill">{database.creatures.length} Creatures</span>
            <span className="pill">{database.quests.length} Quests</span>
          </div>
        </div>

        <div className="codex-toolbar">
          <div className="sub-tabs" style={{ marginBottom: 0 }}>
            <button
              type="button"
              className={`sub-tab ${section === "masteries" ? "active" : ""}`}
              onClick={() => setSection("masteries")}
            >
              Masteries &amp; Classes ({database.class_combinations.length})
            </button>
            <button
              type="button"
              className={`sub-tab ${section === "items" ? "active" : ""}`}
              onClick={() => setSection("items")}
            >
              Items, Relics &amp; Charms ({database.items.length})
            </button>
            <button
              type="button"
              className={`sub-tab ${section === "creatures" ? "active" : ""}`}
              onClick={() => setSection("creatures")}
            >
              Creatures &amp; Bosses ({database.creatures.length})
            </button>
            <button
              type="button"
              className={`sub-tab ${section === "world" ? "active" : ""}`}
              onClick={() => setSection("world")}
            >
              Quests, Shrines &amp; Regions
            </button>
          </div>
          <input
            type="search"
            placeholder="Filter codex…"
            value={search}
            onChange={(e) => setSearch(e.target.value)}
            style={{ minWidth: 220 }}
          />
        </div>
      </section>

      {section === "masteries" && (
        <>
          <section className="card">
            <div className="sub-tabs">
              {database.masteries.map((m) => (
                <button
                  key={m.id}
                  type="button"
                  className={`sub-tab ${m.id === activeMastery?.id ? "active" : ""}`}
                  onClick={() => setSelectedMasteryId(m.id)}
                >
                  {m.name} ({m.actives.length}A / {m.passives.length}P)
                </button>
              ))}
            </div>

            {activeMastery && (
              <div>
                <h3 className="card-title" style={{ marginBottom: 4 }}>
                  {activeMastery.name} — {activeMastery.slogan}
                </h3>
                <p style={{ color: "var(--text-muted)", marginTop: 0 }}>
                  {activeMastery.description}
                </p>

                <div className="panel-grid">
                  <div>
                    <h4 className="card-title" style={{ marginBottom: 10 }}>
                      Active Skills ({activeMastery.actives.length})
                    </h4>
                    <div className="skill-list">
                      {activeMastery.actives
                        .filter(
                          (s) =>
                            !query ||
                            s.name.toLowerCase().includes(query) ||
                            s.description.toLowerCase().includes(query)
                        )
                        .map((s) => (
                          <div key={s.key} className="skill-row">
                            <div className="skill-info">
                              <div className="skill-name">{s.name}</div>
                              <div className="skill-desc">{s.description}</div>
                              {s.modifiers.length > 0 && (
                                <div className="tag-cloud">
                                  {s.modifiers.map((mod) => (
                                    <span
                                      key={mod.key}
                                      className="tag-chip"
                                      title={mod.description}
                                    >
                                      {mod.name}
                                    </span>
                                  ))}
                                </div>
                              )}
                            </div>
                          </div>
                        ))}
                    </div>
                  </div>

                  <div>
                    <h4 className="card-title" style={{ marginBottom: 10 }}>
                      Passive Skills ({activeMastery.passives.length})
                    </h4>
                    <div className="skill-list">
                      {activeMastery.passives
                        .filter(
                          (s) =>
                            !query ||
                            s.name.toLowerCase().includes(query) ||
                            s.description.toLowerCase().includes(query)
                        )
                        .map((s) => (
                          <div key={s.key} className="skill-row">
                            <div className="skill-info">
                              <div className="skill-name">{s.name}</div>
                              <div className="skill-desc">{s.description}</div>
                              {s.modifiers.length > 0 && (
                                <div className="tag-cloud">
                                  {s.modifiers.map((feat) => (
                                    <span
                                      key={feat.key}
                                      className="tag-chip"
                                      title={feat.description}
                                    >
                                      {feat.name}
                                    </span>
                                  ))}
                                </div>
                              )}
                            </div>
                          </div>
                        ))}
                    </div>
                  </div>
                </div>
              </div>
            )}
          </section>

          <section className="card">
            <div className="card-header">
              <h3 className="card-title">
                All Class Combinations ({database.class_combinations.length})
              </h3>
            </div>
            <div className="item-grid">
              {database.class_combinations
                .filter(
                  (c) =>
                    !query ||
                    c.title.toLowerCase().includes(query) ||
                    c.mastery_a.toLowerCase().includes(query) ||
                    (c.mastery_b?.toLowerCase().includes(query) ?? false)
                )
                .map((c) => (
                  <div key={c.title} className="item-card rarity-legendary">
                    <div className="item-slot-tag">
                      <span>
                        {c.mastery_b
                          ? `${c.mastery_a} + ${c.mastery_b}`
                          : `${c.mastery_a} (Single)`}
                      </span>
                    </div>
                    <div className="item-name">{c.title}</div>
                    <div className="skill-desc">{c.description}</div>
                  </div>
                ))}
            </div>
          </section>
        </>
      )}

      {section === "items" && (
        <section className="card">
          <div className="codex-toolbar" style={{ marginBottom: 12 }}>
            <div className="sub-tabs" style={{ marginBottom: 0 }}>
              {itemCategories.map((cat) => (
                <button
                  key={cat}
                  type="button"
                  className={`sub-tab ${cat === itemCat ? "active" : ""}`}
                  onClick={() => setItemCat(cat)}
                >
                  {cat}
                </button>
              ))}
            </div>
            <label style={{ display: "flex", alignItems: "center", gap: 6, fontSize: 12 }}>
              <input
                type="checkbox"
                checked={uniquesOnly}
                onChange={(e) => setUniquesOnly(e.target.checked)}
              />
              Uniques only
            </label>
          </div>
          <div style={{ fontSize: 12, color: "var(--text-muted)", marginBottom: 10 }}>
            Showing {Math.min(filteredItems.length, 160)} of {filteredItems.length} matching items
          </div>
          <div className="item-grid">
            {filteredItems.slice(0, 160).map((it) => (
              <button
                key={it.asset_path}
                type="button"
                className={`item-card ${it.is_unique ? "rarity-legendary" : "rarity-magic"}`}
                style={{ textAlign: "left", cursor: "pointer" }}
                onClick={() =>
                  setPreview({
                    kind: "item",
                    title: it.display_name,
                    subtitle: `${it.category} · ${it.sub_category}`,
                    assetPath: it.asset_path,
                    badge: it.is_unique ? "Unique" : undefined,
                  })
                }
              >
                <div className="item-slot-tag">
                  <span>
                    {it.category} · {it.sub_category}
                  </span>
                  {it.is_unique && <span style={{ color: "var(--gold-bright)" }}>Unique</span>}
                </div>
                <div className="item-name">{it.display_name}</div>
              </button>
            ))}
          </div>
        </section>
      )}

      {section === "creatures" && (
        <section className="card">
          <div className="sub-tabs">
            {["All", "Boss", "Player Summon", "Creature", "NPC"].map((cat) => (
              <button
                key={cat}
                type="button"
                className={`sub-tab ${cat === creatureCat ? "active" : ""}`}
                onClick={() => setCreatureCat(cat)}
              >
                {cat}
              </button>
            ))}
          </div>
          <div style={{ fontSize: 12, color: "var(--text-muted)", marginBottom: 10 }}>
            Showing {Math.min(filteredCreatures.length, 160)} of {filteredCreatures.length} matching entries
          </div>
          <div className="item-grid">
            {filteredCreatures.slice(0, 160).map((cr) => (
              <button
                key={cr.asset_path}
                type="button"
                className={`item-card ${cr.is_boss ? "rarity-epic" : "rarity-common"}`}
                style={{ textAlign: "left", cursor: "pointer" }}
                onClick={() =>
                  setPreview({
                    kind: "creature",
                    title: cr.display_name,
                    subtitle: cr.category,
                    assetPath: cr.asset_path,
                    badge: cr.is_boss ? "Boss" : undefined,
                  })
                }
              >
                <div className="item-slot-tag">
                  <span>{cr.category}</span>
                </div>
                <div className="item-name">{cr.display_name}</div>
              </button>
            ))}
          </div>
        </section>
      )}

      {section === "world" && (
        <div className="panel-grid">
          <section className="card">
            <div className="card-header">
              <h3 className="card-title">Quests ({filteredQuests.length})</h3>
              {character && (
                <span className="pill aegean">
                  {character.seen_quest_goals.length} goals seen on {character.summary.name}
                </span>
              )}
            </div>
            <div className="skill-list" style={{ maxHeight: 420, overflowY: "auto" }}>
              {filteredQuests.map((q) => (
                <div key={q.asset_path} className="skill-row">
                  <div className="skill-info">
                    <div className="skill-name">{q.display_name}</div>
                    <div className="skill-desc">{q.region}</div>
                  </div>
                </div>
              ))}
            </div>
          </section>

          <section className="card">
            <div className="card-header">
              <h3 className="card-title">
                Buff Shrines &amp; Rituals ({database.shrines_and_rituals.length})
              </h3>
            </div>
            <div className="skill-list" style={{ maxHeight: 220, overflowY: "auto" }}>
              {database.shrines_and_rituals
                .filter((s) => !query || s.name.toLowerCase().includes(query))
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
            </div>

            <div className="card-header" style={{ marginTop: 16 }}>
              <h3 className="card-title">
                World Regions ({database.map_areas.length})
              </h3>
            </div>
            <div className="tag-cloud" style={{ maxHeight: 160, overflowY: "auto" }}>
              {database.map_areas
                .filter((a) => !query || a.name.toLowerCase().includes(query))
                .map((a) => (
                  <span key={a.key} className="tag-chip">
                    {a.name}
                  </span>
                ))}
            </div>
          </section>
        </div>
      )}
      {preview && (
        <div
          className="modal-backdrop"
          onClick={(e) => {
            if (e.target === e.currentTarget) setPreview(null);
          }}
        >
          <div className="modal-card" style={{ width: "min(560px, 94vw)" }}>
            <div className="card-header" style={{ marginBottom: 12 }}>
              <div style={{ display: "flex", alignItems: "center", gap: 10 }}>
                {previewIcon && (
                  <img
                    src={previewIcon}
                    alt={preview.title}
                    className="tq2-item-thumb"
                  />
                )}
                <div>
                  <h3 className="card-title">{preview.title}</h3>
                  <div style={{ fontSize: 12, color: "var(--text-muted)" }}>
                    {preview.subtitle}
                    {preview.badge ? ` · ${preview.badge}` : ""}
                  </div>
                </div>
              </div>
              <button type="button" onClick={() => setPreview(null)}>
                Close
              </button>
            </div>

            <Character3DViewer
              previewAsset={{
                assetPath: preview.assetPath,
                kind: preview.kind,
              }}
              label={`${preview.title} · Drag to rotate · Scroll to zoom`}
              fallbackTitle={preview.title}
              fallbackSubtitle={preview.subtitle}
              portraitUrl={previewIcon}
            />
          </div>
        </div>
      )}
    </div>
  );
}
