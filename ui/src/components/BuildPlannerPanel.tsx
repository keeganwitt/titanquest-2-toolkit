import { useEffect, useMemo, useState } from "react";
import {
  calculateSpeculativeBuild,
  decodeShareCode,
  encodeShareCode,
  importCharacterToPlanner,
} from "../api";
import type {
  BuildInput,
  BuildStatsSummary,
  CharacterDetail,
  CodexItemEntry,
  PointBudget,
  ReferenceDatabase,
  ResolvedGearSlot,
} from "../types";
import { Character3DViewer } from "./Character3DViewer";
import { SkillTreeCanvas, type TreeSkillNode } from "./SkillTreeCanvas";

interface Props {
  database: ReferenceDatabase | null;
  character: CharacterDetail | null;
  onNotify: (msg: string) => void;
  onError: (err: string) => void;
  onPickInstallDir?: () => void;
}

type PlannerTab = "masteries" | "attributes" | "gear";

const MASTERY_OPTIONS = [
  { id: "", label: "— None —" },
  { id: "earth", label: "Earth" },
  { id: "forge", label: "Forge" },
  { id: "rogue", label: "Rogue" },
  { id: "spirit", label: "Spirit" },
  { id: "storm", label: "Storm" },
  { id: "warfare", label: "Warfare" },
];

const DEFAULT_INPUT: BuildInput = {
  level: 40,
  bonus_attribute_points: 0,
  masteries: ["warfare", "storm"],
  divinity: { warfare: 12, storm: 12 },
  might: 30,
  knowledge: 15,
  agility: 15,
  vigor: 18,
  active_ranks: {},
  passive_ranks: {},
  selected_modifiers: {},
  equipped_items: {},
  slot_socketables: {},
};

const SLOT_FILTER_MAP: Record<string, (it: CodexItemEntry) => boolean> = {
  head: (it) => it.category === "Armor" && it.sub_category === "Head",
  shoulders: (it) => it.category === "Armor" && it.sub_category === "Shoulders",
  torso: (it) => it.category === "Armor" && it.sub_category === "Torso",
  arms: (it) => it.category === "Armor" && it.sub_category === "Arms",
  waist: (it) => it.category === "Armor",
  legs: (it) => it.category === "Armor" && it.sub_category === "Legs",
  necklace: (it) => it.category === "Jewelry" && it.sub_category === "Necklace",
  ring1: (it) => it.category === "Jewelry" && it.sub_category === "Ring",
  ring2: (it) => it.category === "Jewelry" && it.sub_category === "Ring",
  weapon1_main: (it) => it.category === "Weapon",
  weapon1_off: (it) => it.category === "Offhand" || it.category === "Weapon",
  weapon2_main: (it) => it.category === "Weapon",
  weapon2_off: (it) => it.category === "Offhand" || it.category === "Weapon",
  talisman: (it) => it.category === "Offhand" || it.category === "Socketable",
};

function BudgetRow({ label, budget }: { label: string; budget: PointBudget }) {
  const over = budget.remaining < 0;
  return (
    <div className="budget-row">
      <span className="kv-label">{label}</span>
      <span className={`pill ${over ? "err" : budget.remaining === 0 ? "ok" : "gold"}`}>
        {budget.spent} / {budget.available} ({budget.remaining >= 0 ? `+${budget.remaining}` : budget.remaining})
      </span>
    </div>
  );
}

export function BuildPlannerPanel({
  database,
  character,
  onNotify,
  onError,
  onPickInstallDir,
}: Props) {
  const [title, setTitle] = useState("Speculative Hero");
  const [input, setInput] = useState<BuildInput>(DEFAULT_INPUT);
  const [stats, setStats] = useState<BuildStatsSummary | null>(null);
  const [subTab, setSubTab] = useState<PlannerTab>("masteries");
  const [activeMasteryTab, setActiveMasteryTab] = useState<number>(0);
  const [skillFilter, setSkillFilter] = useState("");
  const [selectedSlot, setSelectedSlot] = useState<string>("weapon1_main");
  const [isMale, setIsMale] = useState<boolean>(true);
  const [itemSearch, setItemSearch] = useState("");
  const [socketSearch, setSocketSearch] = useState("");

  const [shareOpen, setShareOpen] = useState(false);
  const [exportCode, setExportCode] = useState("");
  const [importCode, setImportCode] = useState("");
  const [shareError, setShareError] = useState<string | null>(null);

  useEffect(() => {
    let cancelled = false;
    void calculateSpeculativeBuild(input)
      .then((res) => {
        if (!cancelled) setStats(res);
      })
      .catch((e) => {
        if (!cancelled) onError(String(e));
      });
    return () => {
      cancelled = true;
    };
  }, [input, onError]);

  const openShareModal = async () => {
    setShareError(null);
    setImportCode("");
    try {
      const code = await encodeShareCode({ title, input });
      setExportCode(code);
      setShareOpen(true);
    } catch (e) {
      onError(String(e));
    }
  };

  const handleCopyCode = async () => {
    try {
      await navigator.clipboard.writeText(exportCode);
      onNotify("Build share code copied to clipboard.");
    } catch {
      setShareError("Could not access clipboard; select and copy the code manually.");
    }
  };

  const handleImportCode = async () => {
    setShareError(null);
    try {
      const decoded = await decodeShareCode(importCode);
      setTitle(decoded.title);
      setInput(decoded.input);
      setShareOpen(false);
      onNotify(`Loaded speculative build: ${decoded.title}`);
    } catch (e) {
      setShareError(String(e));
    }
  };

  const handleImportCharacter = async () => {
    if (!character) return;
    try {
      const imported = await importCharacterToPlanner(character.summary.id);
      setTitle(imported.title);
      setInput(imported.input);
      onNotify(`Imported ${character.summary.name} into the Speculative Build Planner.`);
    } catch (e) {
      onError(String(e));
    }
  };

  const setMasteryAt = (slotIdx: number, masteryId: string) => {
    const next = [...input.masteries];
    while (next.length < 2) next.push("");
    next[slotIdx] = masteryId;
    const cleaned = next.filter((m) => m.length > 0);
    setInput({ ...input, masteries: cleaned });
  };

  const toggleModifier = (skillKey: string, modKey: string) => {
    const current = input.selected_modifiers[skillKey] ?? [];
    const exists = current.includes(modKey);
    const nextList = exists
      ? current.filter((m) => m !== modKey)
      : [...current, modKey];
    const nextMap = { ...input.selected_modifiers };
    if (nextList.length === 0) {
      delete nextMap[skillKey];
    } else {
      nextMap[skillKey] = nextList;
    }
    setInput({ ...input, selected_modifiers: nextMap });
  };

  const slotMap = useMemo(() => {
    const map: Record<string, ResolvedGearSlot> = {};
    for (const s of stats?.gear_slots ?? []) {
      map[s.slot_id] = s;
    }
    return map;
  }, [stats]);

  const matchingSlotItems = useMemo(() => {
    if (!database) return [];
    const pred = SLOT_FILTER_MAP[selectedSlot] ?? (() => true);
    const q = itemSearch.trim().toLowerCase();
    return database.items
      .filter((it) => pred(it))
      .filter(
        (it) =>
          !q ||
          it.display_name.toLowerCase().includes(q) ||
          it.sub_category.toLowerCase().includes(q) ||
          it.asset_name.toLowerCase().includes(q)
      )
      .slice(0, 60);
  }, [database, selectedSlot, itemSearch]);

  const matchingSocketables = useMemo(() => {
    if (!database) return [];
    const q = socketSearch.trim().toLowerCase();
    return database.items
      .filter((it) => it.category === "Socketable")
      .filter(
        (it) =>
          !q ||
          it.display_name.toLowerCase().includes(q) ||
          it.asset_name.toLowerCase().includes(q)
      )
      .slice(0, 40);
  }, [database, socketSearch]);

  const currentMasteryId =
    input.masteries[activeMasteryTab] ?? input.masteries[0] ?? "";
  const currentMasteryCodex = database?.masteries.find(
    (m) => m.id === currentMasteryId
  );

  const renderPaperdollSlot = (slotId: string) => {
    const resolved = slotMap[slotId];
    const active = selectedSlot === slotId;
    return (
      <button
        key={slotId}
        type="button"
        className={`paperdoll-slot ${active ? "selected" : ""} ${
          resolved?.is_unique ? "unique" : resolved?.item_name ? "filled" : ""
        }`}
        onClick={() => setSelectedSlot(slotId)}
      >
        <span className="pd-slot-label">{resolved?.slot_label ?? slotId}</span>
        <span className="pd-slot-item">{resolved?.item_name ?? "Empty"}</span>
        {resolved?.socketable_name && (
          <span className="pd-slot-socket">◆ {resolved.socketable_name}</span>
        )}
      </button>
    );
  };

  const selectedResolved = slotMap[selectedSlot];

  return (
    <div style={{ display: "flex", flexDirection: "column", gap: 16 }}>
      <section className="card">
        <div className="planner-toolbar">
          <div style={{ display: "flex", alignItems: "center", gap: 10, flexWrap: "wrap" }}>
            <input
              value={title}
              onChange={(e) => setTitle(e.target.value)}
              placeholder="Build title…"
              style={{ minWidth: 210, fontWeight: 600 }}
            />
            <label className="inline-field">
              <span>Level</span>
              <input
                type="number"
                min={1}
                max={60}
                value={input.level}
                onChange={(e) =>
                  setInput({
                    ...input,
                    level: Math.min(60, Math.max(1, Number(e.target.value) || 1)),
                  })
                }
                style={{ width: 64 }}
              />
            </label>
            <label className="inline-field">
              <span>Bonus AP</span>
              <input
                type="number"
                min={0}
                max={40}
                value={input.bonus_attribute_points}
                onChange={(e) =>
                  setInput({
                    ...input,
                    bonus_attribute_points: Math.max(0, Number(e.target.value) || 0),
                  })
                }
                style={{ width: 64 }}
              />
            </label>
          </div>

          <div className="hero-actions">
            {character && (
              <button type="button" onClick={() => void handleImportCharacter()}>
                Import {character.summary.name}
              </button>
            )}
            <button
              type="button"
              className="secondary"
              onClick={() => void openShareModal()}
            >
              Share / Import Code…
            </button>
            <button
              type="button"
              onClick={() => {
                setTitle("Speculative Hero");
                setInput(DEFAULT_INPUT);
              }}
            >
              Reset
            </button>
          </div>
        </div>

        <div className="sub-tabs" style={{ marginTop: 12, marginBottom: 0 }}>
          <button
            type="button"
            className={`sub-tab ${subTab === "masteries" ? "active" : ""}`}
            onClick={() => setSubTab("masteries")}
          >
            Masteries &amp; Skills
          </button>
          <button
            type="button"
            className={`sub-tab ${subTab === "attributes" ? "active" : ""}`}
            onClick={() => setSubTab("attributes")}
          >
            Attributes
          </button>
          <button
            type="button"
            className={`sub-tab ${subTab === "gear" ? "active" : ""}`}
            onClick={() => setSubTab("gear")}
          >
            Gear ({stats?.equipped_count ?? 0}/14)
          </button>
        </div>
      </section>

      <div className="planner-layout">
        <div style={{ display: "flex", flexDirection: "column", gap: 16, minWidth: 0 }}>
          {subTab === "masteries" && (
            <section className="card">
              <div className="card-header">
                <h2 className="card-title">Masteries, Skills &amp; Modifiers</h2>
                <div style={{ display: "flex", gap: 8 }}>
                  <select
                    value={input.masteries[0] ?? ""}
                    onChange={(e) => setMasteryAt(0, e.target.value)}
                  >
                    {MASTERY_OPTIONS.map((o) => (
                      <option key={`m1-${o.id}`} value={o.id}>
                        Mastery 1: {o.label}
                      </option>
                    ))}
                  </select>
                  <select
                    value={input.masteries[1] ?? ""}
                    onChange={(e) => setMasteryAt(1, e.target.value)}
                  >
                    {MASTERY_OPTIONS.map((o) => (
                      <option key={`m2-${o.id}`} value={o.id}>
                        Mastery 2: {o.label}
                      </option>
                    ))}
                  </select>
                </div>
              </div>

              {input.masteries.length === 0 ? (
                <div className="empty-state">
                  Select one or two masteries above to plan skills and modifiers.
                </div>
              ) : (
                <>
                  <div className="codex-toolbar" style={{ marginBottom: 12 }}>
                    <div className="sub-tabs" style={{ marginBottom: 0 }}>
                      {input.masteries.map((mid, idx) => (
                        <button
                          key={`${mid}-${idx}`}
                          type="button"
                          className={`sub-tab ${activeMasteryTab === idx ? "active" : ""}`}
                          onClick={() => setActiveMasteryTab(idx)}
                        >
                          {mid.charAt(0).toUpperCase() + mid.slice(1)} (Div{" "}
                          {input.divinity[mid] ?? 0})
                        </button>
                      ))}
                    </div>
                    <input
                      type="search"
                      placeholder="Filter skills…"
                      value={skillFilter}
                      onChange={(e) => setSkillFilter(e.target.value)}
                    />
                  </div>

                  {currentMasteryCodex && (
                    <SkillTreeCanvas
                      masteryId={currentMasteryId}
                      masteryName={currentMasteryCodex.name}
                      slogan={currentMasteryCodex.slogan}
                      divinity={input.divinity[currentMasteryId] ?? 0}
                      actives={currentMasteryCodex.actives
                        .filter(
                          (s) =>
                            !skillFilter.trim() ||
                            s.name
                              .toLowerCase()
                              .includes(skillFilter.trim().toLowerCase())
                        )
                        .map<TreeSkillNode>((s) => {
                          const sk = `${currentMasteryId}:${s.key}`;
                          return {
                            id: sk,
                            skillKey: s.key,
                            name: s.name,
                            description: s.description,
                            rank: input.active_ranks[sk] ?? 0,
                            isPassive: false,
                            modifiers: s.modifiers,
                            selectedModifiers: input.selected_modifiers[sk] ?? [],
                          };
                        })}
                      passives={currentMasteryCodex.passives
                        .filter(
                          (s) =>
                            !skillFilter.trim() ||
                            s.name
                              .toLowerCase()
                              .includes(skillFilter.trim().toLowerCase())
                        )
                        .map<TreeSkillNode>((s) => {
                          const sk = `${currentMasteryId}:${s.key}`;
                          return {
                            id: sk,
                            skillKey: s.key,
                            name: s.name,
                            description: s.description,
                            rank: input.passive_ranks[sk] ?? 0,
                            isPassive: true,
                            modifiers: s.modifiers,
                            selectedModifiers: input.selected_modifiers[sk] ?? [],
                          };
                        })}
                      onChangeDivinity={(next) =>
                        setInput({
                          ...input,
                          divinity: {
                            ...input.divinity,
                            [currentMasteryId]: next,
                          },
                        })
                      }
                      onChangeSkillRank={(node, nextRank) => {
                        if (node.isPassive) {
                          setInput({
                            ...input,
                            passive_ranks: {
                              ...input.passive_ranks,
                              [node.id]: nextRank,
                            },
                          });
                        } else {
                          setInput({
                            ...input,
                            active_ranks: {
                              ...input.active_ranks,
                              [node.id]: nextRank,
                            },
                          });
                        }
                      }}
                      onToggleModifier={(node, modKey) =>
                        toggleModifier(node.id, modKey)
                      }
                    />
                  )}
                </>
              )}
            </section>
          )}

          {subTab === "attributes" && (
            <section className="card">
              <div className="card-header">
                <h2 className="card-title">Primary &amp; Derived Attributes</h2>
              </div>
              <div className="stat-editor-grid">
                {(
                  [
                    ["might", "Might", "Physical damage, heavy armor, Fitness & Resolve"],
                    ["knowledge", "Knowledge", "Elemental/spell power, energy, Cunning & Resolve"],
                    ["agility", "Agility", "Pierce/bleed, attack speed, Fitness & Cunning"],
                    ["vigor", "Vigor", "Maximum health & survivability"],
                  ] as const
                ).map(([field, label, hint]) => {
                  const val = input[field];
                  return (
                    <div key={field} style={{ display: "contents" }}>
                      <div className="stat-label">
                        <strong>{label}</strong>
                        <span>{hint}</span>
                      </div>
                      <div className="stepper">
                        <button
                          type="button"
                          disabled={val <= 0}
                          onClick={() =>
                            setInput({ ...input, [field]: Math.max(0, val - 1) })
                          }
                        >
                          −
                        </button>
                        <input
                          type="number"
                          min={0}
                          value={val}
                          onChange={(e) =>
                            setInput({
                              ...input,
                              [field]: Math.max(0, Number(e.target.value) || 0),
                            })
                          }
                        />
                        <button
                          type="button"
                          onClick={() => setInput({ ...input, [field]: val + 1 })}
                        >
                          +
                        </button>
                      </div>
                    </div>
                  );
                })}
              </div>
            </section>
          )}

          {subTab === "gear" && (
            <div className="gear-planner-grid">
              <section className="card">
                <div className="card-header">
                  <h2 className="card-title">Equipped Gear</h2>
                  <div style={{ display: "flex", alignItems: "center", gap: 8 }}>
                    <div className="segmented-toggle">
                      <button
                        type="button"
                        className={isMale ? "active" : ""}
                        onClick={() => setIsMale(true)}
                      >
                        ♂ Male
                      </button>
                      <button
                        type="button"
                        className={!isMale ? "active" : ""}
                        onClick={() => setIsMale(false)}
                      >
                        ♀ Female
                      </button>
                    </div>
                    <span className="pill gold">{stats?.class_title ?? "Hero"}</span>
                  </div>
                </div>

                <div className="tq2-paperdoll">
                  <div className="pd-col">
                    {renderPaperdollSlot("weapon1_main")}
                    {renderPaperdollSlot("torso")}
                    {renderPaperdollSlot("legs")}
                    {renderPaperdollSlot("weapon2_main")}
                  </div>

                  <div className="pd-center">
                    <div className="pd-top-row">
                      {renderPaperdollSlot("ring1")}
                      {renderPaperdollSlot("head")}
                      {renderPaperdollSlot("necklace")}
                      {renderPaperdollSlot("ring2")}
                    </div>

                    <Character3DViewer
                      equippedBySlot={input.equipped_items}
                      isMale={isMale}
                      embedded
                      label={`${stats?.class_title ?? "Hero"} · Lv ${input.level}`}
                      fallbackTitle={title || "Speculative Hero"}
                      fallbackSubtitle={`Lv ${input.level} · ${stats?.class_title ?? "Hero"}`}
                      portraitUrl={character?.summary.portrait_data_url}
                      onPickInstallDir={onPickInstallDir}
                    />

                    <div className="pd-bottom-row">
                      {renderPaperdollSlot("talisman")}
                      {renderPaperdollSlot("waist")}
                    </div>
                  </div>

                  <div className="pd-col">
                    {renderPaperdollSlot("weapon1_off")}
                    {renderPaperdollSlot("shoulders")}
                    {renderPaperdollSlot("arms")}
                    {renderPaperdollSlot("weapon2_off")}
                  </div>
                </div>
              </section>

              <section className="card">
                <div className="card-header">
                  <h3 className="card-title">
                    Slot: {selectedResolved?.slot_label ?? selectedSlot}
                  </h3>
                  {selectedResolved?.item_path && (
                    <button
                      type="button"
                      className="danger"
                      style={{ fontSize: 12, padding: "4px 8px" }}
                      onClick={() => {
                        const nextEq = { ...input.equipped_items };
                        delete nextEq[selectedSlot];
                        const nextSk = { ...input.slot_socketables };
                        delete nextSk[selectedSlot];
                        setInput({
                          ...input,
                          equipped_items: nextEq,
                          slot_socketables: nextSk,
                        });
                      }}
                    >
                      Unequip
                    </button>
                  )}
                </div>

                <div style={{ marginBottom: 12 }}>
                  <div className="kv-label" style={{ marginBottom: 4 }}>
                    Equipped Item
                  </div>
                  <strong style={{ color: "var(--gold-bright)" }}>
                    {selectedResolved?.item_name ?? "Empty Slot"}
                  </strong>
                  {selectedResolved?.socketable_name && (
                    <div style={{ fontSize: 12, color: "var(--aegean)", marginTop: 4 }}>
                      Socketed: {selectedResolved.socketable_name}
                    </div>
                  )}
                </div>

                <input
                  type="search"
                  placeholder="Search items for this slot…"
                  value={itemSearch}
                  onChange={(e) => setItemSearch(e.target.value)}
                  style={{ width: "100%", marginBottom: 8 }}
                />
                {!database ? (
                  <div className="empty-state" style={{ padding: "18px 10px" }}>
                    <div style={{ marginBottom: 8 }}>
                      Local item database unavailable. Select your Titan Quest II install folder to
                      browse gear and socketables.
                    </div>
                    {onPickInstallDir && (
                      <button type="button" onClick={onPickInstallDir}>
                        Select Game Folder…
                      </button>
                    )}
                  </div>
                ) : (
                  <div className="picker-list">
                    {matchingSlotItems.map((it) => (
                      <button
                        key={it.asset_path}
                        type="button"
                        className={`picker-row ${
                          selectedResolved?.item_path === it.asset_path ? "active" : ""
                        }`}
                        onClick={() =>
                          setInput({
                            ...input,
                            equipped_items: {
                              ...input.equipped_items,
                              [selectedSlot]: it.asset_path,
                            },
                          })
                        }
                      >
                        <span>{it.display_name}</span>
                        <span style={{ fontSize: 11, color: it.is_unique ? "var(--gold)" : "var(--text-muted)" }}>
                          {it.is_unique ? "Unique" : it.sub_category}
                        </span>
                      </button>
                    ))}
                  </div>
                )}

                <div className="kv-label" style={{ marginTop: 14, marginBottom: 6 }}>
                  Socket Relic / Charm
                </div>
                <input
                  type="search"
                  placeholder="Search Relics & Charms…"
                  value={socketSearch}
                  onChange={(e) => setSocketSearch(e.target.value)}
                  style={{ width: "100%", marginBottom: 8 }}
                />
                <div className="picker-list" style={{ maxHeight: 150 }}>
                  {matchingSocketables.map((sk) => (
                    <button
                      key={sk.asset_path}
                      type="button"
                      className={`picker-row ${
                        selectedResolved?.socketable_path === sk.asset_path ? "active" : ""
                      }`}
                      onClick={() =>
                        setInput({
                          ...input,
                          slot_socketables: {
                            ...input.slot_socketables,
                            [selectedSlot]: sk.asset_path,
                          },
                        })
                      }
                    >
                      <span>{sk.display_name}</span>
                      <span style={{ fontSize: 11, color: "var(--aegean)" }}>
                        {sk.sub_category}
                      </span>
                    </button>
                  ))}
                </div>
              </section>
            </div>
          )}
        </div>

        <aside className="card planner-sheet">
          <div className="card-header">
            <h2 className="card-title">{stats?.class_title ?? "Build Summary"}</h2>
            <span className="pill gold">Lv {input.level}</span>
          </div>

          {stats?.class_description && (
            <p style={{ fontSize: 12, color: "var(--text-muted)", marginTop: 0 }}>
              {stats.class_description}
            </p>
          )}

          {stats && stats.warnings.length > 0 && (
            <div className="banner error" style={{ margin: "0 0 12px", padding: "8px 10px" }}>
              <div>
                {stats.warnings.map((w) => (
                  <div key={w}>• {w}</div>
                ))}
              </div>
            </div>
          )}

          {stats && (
            <>
              <div className="sheet-section-title">Point Budgets</div>
              <BudgetRow label="Attributes" budget={stats.attribute_budget} />
              <BudgetRow label="Active Skills" budget={stats.active_budget} />
              <BudgetRow label="Passive Skills" budget={stats.passive_budget} />
              <BudgetRow label="Divinity" budget={stats.divinity_budget} />

              <div className="sheet-section-title">Primary Attributes</div>
              <div className="kv-list">
                <span className="kv-label">Might</span>
                <span className="kv-val">{stats.might}</span>
                <span className="kv-label">Knowledge</span>
                <span className="kv-val">{stats.knowledge}</span>
                <span className="kv-label">Agility</span>
                <span className="kv-val">{stats.agility}</span>
                <span className="kv-label">Vigor</span>
                <span className="kv-val">{stats.vigor}</span>
              </div>

              <div className="sheet-section-title">Derived Secondary Stats</div>
              <div className="kv-list">
                <span className="kv-label">Fitness (Might + Agility)</span>
                <span className="kv-val">{stats.fitness}</span>
                <span className="kv-label">Cunning (Knowledge + Agility)</span>
                <span className="kv-val">{stats.cunning}</span>
                <span className="kv-label">Resolve (Might + Knowledge)</span>
                <span className="kv-val">{stats.resolve}</span>
                <span className="kv-label">Est. Health</span>
                <span className="kv-val" style={{ color: "var(--ok)" }}>
                  {stats.estimated_health.toLocaleString()}
                </span>
                <span className="kv-label">Est. Energy</span>
                <span className="kv-val" style={{ color: "var(--aegean)" }}>
                  {stats.estimated_energy.toLocaleString()}
                </span>
              </div>

              <div className="sheet-section-title">Gear &amp; Modifiers</div>
              <div className="kv-list">
                <span className="kv-label">Equipped Slots</span>
                <span className="kv-val">{stats.equipped_count} / 14</span>
                <span className="kv-label">Unique Items</span>
                <span className="kv-val">{stats.unique_count}</span>
                <span className="kv-label">Relics / Charms</span>
                <span className="kv-val">{stats.socketed_count}</span>
                <span className="kv-label">Selected Modifiers / Feats</span>
                <span className="kv-val">{stats.total_modifiers_selected}</span>
              </div>
            </>
          )}
        </aside>
      </div>

      {shareOpen && (
        <div className="modal-backdrop" onClick={() => setShareOpen(false)}>
          <div className="modal-card" onClick={(e) => e.stopPropagation()}>
            <div className="card-header">
              <h2 className="card-title">Offline Build Share Code (TQ2B1)</h2>
              <button onClick={() => setShareOpen(false)}>Close</button>
            </div>

            {shareError && (
              <div className="banner error" style={{ margin: "0 0 12px" }}>
                <span>{shareError}</span>
              </div>
            )}

            <div style={{ marginBottom: 16 }}>
              <div className="kv-label" style={{ marginBottom: 6 }}>
                Export Current Build ({exportCode.length} chars)
              </div>
              <textarea
                readOnly
                value={exportCode}
                rows={4}
                style={{ width: "100%", fontFamily: "monospace", fontSize: 12 }}
              />
              <div style={{ marginTop: 8, display: "flex", justifyContent: "flex-end" }}>
                <button type="button" className="primary" onClick={() => void handleCopyCode()}>
                  Copy Share Code
                </button>
              </div>
            </div>

            <div>
              <div className="kv-label" style={{ marginBottom: 6 }}>
                Import Build from TQ2B1 Code
              </div>
              <textarea
                value={importCode}
                onChange={(e) => setImportCode(e.target.value)}
                placeholder="Paste a TQ2B1:… share code here"
                rows={4}
                style={{ width: "100%", fontFamily: "monospace", fontSize: 12 }}
              />
              <div style={{ marginTop: 8, display: "flex", justifyContent: "flex-end" }}>
                <button
                  type="button"
                  className="secondary"
                  disabled={!importCode.trim()}
                  onClick={() => void handleImportCode()}
                >
                  Load Build from Code
                </button>
              </div>
            </div>
          </div>
        </div>
      )}
    </div>
  );
}
