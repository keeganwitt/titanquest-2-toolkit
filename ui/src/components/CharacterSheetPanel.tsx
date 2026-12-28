import { useEffect, useMemo, useState } from "react";
import type { CharacterDetail, CharacterEdits } from "../types";

interface Props {
  character: CharacterDetail;
  gameRunning: boolean;
  saving: boolean;
  onApplyEdits: (edits: CharacterEdits) => Promise<void>;
}

interface DraftState {
  unspent_ap: number;
  might: number;
  knowledge: number;
  agility: number;
  vigor: number;
  gold: number;
  unspent_active_points: number;
  unspent_passive_points: number;
  unspent_mastery_points: number;
}

function fromCharacter(ch: CharacterDetail): DraftState {
  return {
    unspent_ap: ch.attributes.unspent_ap,
    might: ch.attributes.might,
    knowledge: ch.attributes.knowledge,
    agility: ch.attributes.agility,
    vigor: ch.attributes.vigor,
    gold: ch.gold,
    unspent_active_points: ch.masteries.unspent_active_points,
    unspent_passive_points: ch.masteries.unspent_passive_points,
    unspent_mastery_points: ch.masteries.unspent_mastery_points,
  };
}

function StatStepper({
  label,
  hint,
  value,
  step = 1,
  disabled,
  onChange,
}: {
  label: string;
  hint: string;
  value: number;
  step?: number;
  disabled: boolean;
  onChange: (next: number) => void;
}) {
  return (
    <>
      <div className="stat-label">
        <strong>{label}</strong>
        <span>{hint}</span>
      </div>
      <div className="stepper">
        <button
          type="button"
          disabled={disabled || value <= 0}
          onClick={() => onChange(Math.max(0, value - step))}
        >
          −
        </button>
        <input
          type="number"
          min={0}
          value={value}
          disabled={disabled}
          onChange={(e) => {
            const parsed = Number.parseInt(e.target.value, 10);
            onChange(Number.isNaN(parsed) ? 0 : Math.max(0, parsed));
          }}
        />
        <button
          type="button"
          disabled={disabled}
          onClick={() => onChange(value + step)}
        >
          +
        </button>
      </div>
    </>
  );
}

function humanizeTagSegment(segment: string): string {
  return segment
    .replace(/([a-z])([A-Z0-9])/g, "$1 $2")
    .replace(/([A-Z]+)([A-Z][a-z])/g, "$1 $2")
    .replace(/_/g, " ")
    .trim()
    .split(/\s+/)
    .map((word) => {
      if (word.length <= 2 && /^[a-z]+$/i.test(word)) {
        return word.toUpperCase();
      }
      return word.charAt(0).toUpperCase() + word.slice(1);
    })
    .join(" ");
}

function formatGameplayTag(
  raw: string,
  kind: "waypoint" | "reward"
): { group: string; label: string } {
  const stripped =
    kind === "waypoint"
      ? raw.replace(/^TQ2Location\./i, "")
      : raw.replace(/^TQ2Reward\.(?:Id\.)?/i, "");
  const parts = stripped.split(".").filter(Boolean).map(humanizeTagSegment);
  if (parts.length === 0) {
    return { group: "", label: raw };
  }
  if (parts.length === 1) {
    return { group: "", label: parts[0] };
  }
  return {
    group: parts.slice(0, -1).join(" · "),
    label: parts[parts.length - 1],
  };
}

function CollapsibleProgressList({
  title,
  emptyLabel,
  items,
  kind,
}: {
  title: string;
  emptyLabel: string;
  items: string[];
  kind: "waypoint" | "reward";
}) {
  const [open, setOpen] = useState(false);
  const [query, setQuery] = useState("");

  const parsed = useMemo(
    () =>
      items.map((raw) => ({
        raw,
        ...formatGameplayTag(raw, kind),
      })),
    [items, kind]
  );

  const filtered = useMemo(() => {
    const q = query.trim().toLowerCase();
    if (!q) return parsed;
    return parsed.filter(
      (item) =>
        item.label.toLowerCase().includes(q) ||
        item.group.toLowerCase().includes(q) ||
        item.raw.toLowerCase().includes(q)
    );
  }, [parsed, query]);

  return (
    <div className="progress-accordion">
      <button
        type="button"
        className="progress-accordion-toggle"
        disabled={items.length === 0}
        onClick={() => setOpen((prev) => !prev)}
      >
        <span className="progress-accordion-title">{title}</span>
        <span className="progress-accordion-meta">
          <span className="pill">{items.length}</span>
          {items.length > 0 && (
            <span className="progress-accordion-caret">{open ? "Hide" : "Show"}</span>
          )}
        </span>
      </button>

      {items.length === 0 && (
        <div className="progress-accordion-empty">{emptyLabel}</div>
      )}

      {open && items.length > 0 && (
        <div className="progress-accordion-body">
          {items.length > 5 && (
            <input
              type="search"
              className="progress-accordion-filter"
              placeholder={`Filter ${title.toLowerCase()}…`}
              value={query}
              onChange={(e) => setQuery(e.target.value)}
            />
          )}
          <div className="progress-accordion-list">
            {filtered.length === 0 ? (
              <div className="progress-accordion-empty">No matching entries.</div>
            ) : (
              filtered.map((item) => (
                <div
                  key={item.raw}
                  className="progress-accordion-row"
                  title={item.raw}
                >
                  <span className="progress-accordion-label">{item.label}</span>
                  {item.group && (
                    <span className="progress-accordion-group">{item.group}</span>
                  )}
                </div>
              ))
            )}
          </div>
        </div>
      )}
    </div>
  );
}

export function CharacterSheetPanel({
  character,
  gameRunning,
  saving,
  onApplyEdits,
}: Props) {
  const [draft, setDraft] = useState<DraftState>(() => fromCharacter(character));

  useEffect(() => {
    setDraft(fromCharacter(character));
  }, [character]);

  const base = fromCharacter(character);
  const dirty =
    draft.unspent_ap !== base.unspent_ap ||
    draft.might !== base.might ||
    draft.knowledge !== base.knowledge ||
    draft.agility !== base.agility ||
    draft.vigor !== base.vigor ||
    draft.gold !== base.gold ||
    draft.unspent_active_points !== base.unspent_active_points ||
    draft.unspent_passive_points !== base.unspent_passive_points ||
    draft.unspent_mastery_points !== base.unspent_mastery_points;

  const totalInvested = draft.might + draft.knowledge + draft.agility + draft.vigor;

  const handleApply = async () => {
    const edits: CharacterEdits = {
      unspent_ap: draft.unspent_ap !== base.unspent_ap ? draft.unspent_ap : null,
      might: draft.might !== base.might ? draft.might : null,
      knowledge: draft.knowledge !== base.knowledge ? draft.knowledge : null,
      agility: draft.agility !== base.agility ? draft.agility : null,
      vigor: draft.vigor !== base.vigor ? draft.vigor : null,
      gold: draft.gold !== base.gold ? draft.gold : null,
      unspent_active_points:
        draft.unspent_active_points !== base.unspent_active_points
          ? draft.unspent_active_points
          : null,
      unspent_passive_points:
        draft.unspent_passive_points !== base.unspent_passive_points
          ? draft.unspent_passive_points
          : null,
      unspent_mastery_points:
        draft.unspent_mastery_points !== base.unspent_mastery_points
          ? draft.unspent_mastery_points
          : null,
    };
    await onApplyEdits(edits);
  };

  return (
    <div className="panel-grid">
      <section className="card">
        <div className="card-header">
          <h2 className="card-title">Attributes &amp; Resources</h2>
          <span className="pill gold">Invested AP: {totalInvested}</span>
        </div>

        <div className="stat-editor-grid">
          <StatStepper
            label="Unspent Attribute Points"
            hint="Available points to spend on attributes"
            value={draft.unspent_ap}
            disabled={saving}
            onChange={(v) => setDraft({ ...draft, unspent_ap: v })}
          />
          <StatStepper
            label="Might"
            hint="Physical damage & heavy armor"
            value={draft.might}
            disabled={saving}
            onChange={(v) => setDraft({ ...draft, might: v })}
          />
          <StatStepper
            label="Knowledge"
            hint="Elemental/spell power & energy"
            value={draft.knowledge}
            disabled={saving}
            onChange={(v) => setDraft({ ...draft, knowledge: v })}
          />
          <StatStepper
            label="Agility"
            hint="Pierce/bleed, attack speed & dodge"
            value={draft.agility}
            disabled={saving}
            onChange={(v) => setDraft({ ...draft, agility: v })}
          />
          <StatStepper
            label="Vigor"
            hint="Maximum health & survivability"
            value={draft.vigor}
            disabled={saving}
            onChange={(v) => setDraft({ ...draft, vigor: v })}
          />
          <StatStepper
            label="Gold"
            hint="Carried gold coins"
            value={draft.gold}
            step={100}
            disabled={saving}
            onChange={(v) => setDraft({ ...draft, gold: v })}
          />
        </div>

        <div className="card-header" style={{ marginTop: 18 }}>
          <h3 className="card-title">Unspent Mastery Pools</h3>
        </div>

        <div className="stat-editor-grid">
          <StatStepper
            label="Active Skill Points"
            hint="Available points for active skills & modifiers"
            value={draft.unspent_active_points}
            disabled={saving}
            onChange={(v) => setDraft({ ...draft, unspent_active_points: v })}
          />
          <StatStepper
            label="Passive Skill Points"
            hint="Available points for passive skills"
            value={draft.unspent_passive_points}
            disabled={saving}
            onChange={(v) => setDraft({ ...draft, unspent_passive_points: v })}
          />
          <StatStepper
            label="Mastery Tier Points"
            hint="Available points for mastery divinity tiers"
            value={draft.unspent_mastery_points}
            disabled={saving}
            onChange={(v) => setDraft({ ...draft, unspent_mastery_points: v })}
          />
        </div>

        <div className="apply-bar">
          <button
            type="button"
            disabled={!dirty || saving}
            onClick={() => setDraft(base)}
          >
            Reset Draft
          </button>
          <button
            type="button"
            className="primary"
            disabled={!dirty || saving || gameRunning}
            onClick={handleApply}
          >
            {saving ? "Backing up & Saving…" : "Backup & Apply Changes"}
          </button>
        </div>
      </section>

      <section className="card">
        <div className="card-header">
          <h2 className="card-title">Chronicle &amp; World Progress</h2>
          <span className="pill aegean">{character.summary.difficulty}</span>
        </div>

        <div className="kv-list">
          <span className="kv-label">Monsters Slain</span>
          <span className="kv-val">{character.meta_stats.kill_counter.toLocaleString()}</span>

          <span className="kv-label">Strongest Foe Slain</span>
          <span className="kv-val">
            {character.meta_stats.strongest_kill_name
              ? `${character.meta_stats.strongest_kill_name} (Lv ${character.meta_stats.strongest_kill_level ?? "?"})`
              : "None recorded"}
          </span>

          <span className="kv-label">Last Town Hub</span>
          <span className="kv-val">{character.last_town_hub ?? "Unknown"}</span>

          <span className="kv-label">Active Quest Buckets</span>
          <span className="kv-val">{character.active_quest_buckets}</span>

          <span className="kv-label">Save Version</span>
          <span className="kv-val">
            {character.summary.project_version ?? `UE ${character.summary.engine_version}`}
          </span>
        </div>

        <CollapsibleProgressList
          title="Discovered Waypoints"
          emptyLabel="No waypoints discovered yet."
          items={character.waypoints}
          kind="waypoint"
        />

        <CollapsibleProgressList
          title="Obtained Rewards"
          emptyLabel="None recorded."
          items={character.obtained_rewards}
          kind="reward"
        />
      </section>
    </div>
  );
}
