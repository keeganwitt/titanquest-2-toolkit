import { useEffect, useMemo, useState } from "react";
import { getItemIcon } from "../api";
import type { CharacterDetail, CharacterListItem, ItemSummary } from "../types";
import { Character3DViewer } from "./Character3DViewer";

interface Props {
  character: CharacterDetail;
  allCharacters: CharacterListItem[];
  gameRunning: boolean;
  saving: boolean;
  onDeleteItem: (containerIndex: number, slot: number) => Promise<void>;
  onTransferItem: (
    sourceContainer: number,
    sourceSlot: number,
    destCharacterId: string,
    destContainer: number
  ) => Promise<void>;
  onPickInstallDir?: () => void;
}

const SLOT_KEY_BY_NUM: Record<number, string> = {
  0: "head",
  1: "shoulders",
  2: "torso",
  3: "arms",
  4: "weapon1_main",
  5: "weapon1_off",
  6: "waist",
  7: "legs",
  8: "necklace",
  9: "ring1",
  10: "ring2",
  11: "talisman",
  12: "weapon2_main",
  13: "weapon2_off",
};

function ItemCard({
  item,
  actions,
}: {
  item: ItemSummary;
  actions?: React.ReactNode;
}) {
  const [iconUrl, setIconUrl] = useState<string | null>(null);

  useEffect(() => {
    if (!item.icon_asset) {
      setIconUrl(null);
      return;
    }
    let cancelled = false;
    void getItemIcon(item.icon_asset)
      .then((u) => {
        if (!cancelled) setIconUrl(u);
      })
      .catch(() => {
        if (!cancelled) setIconUrl(null);
      });
    return () => {
      cancelled = true;
    };
  }, [item.icon_asset]);

  const rarityClass = `rarity-${item.rarity.toLowerCase()}`;
  return (
    <div className={`item-card ${rarityClass}`}>
      <div style={{ display: "flex", gap: 10, alignItems: "flex-start" }}>
        {iconUrl && (
          <img
            src={iconUrl}
            alt={item.display_name}
            className="tq2-item-thumb"
          />
        )}
        <div style={{ flex: 1, minWidth: 0 }}>
          <div className="item-slot-tag">
            <span>{item.slot_label}</span>
            <span>
              {item.rarity}
              {item.quantity > 1 ? ` ×${item.quantity}` : ""}
            </span>
          </div>
          <div className="item-name">{item.display_name}</div>
          <div className="item-stats">
            {item.level !== null && <span>Req Lv {item.level}</span>}
            {item.base_armor !== null && (
              <span>Armor {Math.round(item.base_armor)}</span>
            )}
            {item.base_attack_damage !== null && (
              <span>Damage {Math.round(item.base_attack_damage)}</span>
            )}
            {item.attack_speed_factor !== null && (
              <span>Speed {item.attack_speed_factor.toFixed(2)}</span>
            )}
            {item.gold_value !== null && <span>{item.gold_value}g</span>}
            {item.affix_count > 0 && <span>{item.affix_count} affixes</span>}
          </div>
        </div>
      </div>
      <div className="item-asset">{item.asset_name}</div>
      {actions && <div className="item-actions">{actions}</div>}
    </div>
  );
}

function GearSlotTile({
  label,
  sizeClass,
  item,
  selected,
  onSelect,
}: {
  label: string;
  sizeClass: string;
  item?: ItemSummary;
  selected: boolean;
  onSelect: (item: ItemSummary | null) => void;
}) {
  const [iconUrl, setIconUrl] = useState<string | null>(null);

  useEffect(() => {
    if (!item?.icon_asset) {
      setIconUrl(null);
      return;
    }
    let cancelled = false;
    void getItemIcon(item.icon_asset)
      .then((u) => {
        if (!cancelled) setIconUrl(u);
      })
      .catch(() => {
        if (!cancelled) setIconUrl(null);
      });
    return () => {
      cancelled = true;
    };
  }, [item?.icon_asset]);

  const rarityClass = item ? `rarity-${item.rarity.toLowerCase()}` : "empty";

  return (
    <button
      type="button"
      className={`tq2-gear-slot ${sizeClass} ${rarityClass} ${
        item ? "filled" : "empty"
      } ${selected ? "selected" : ""}`}
      title={item ? `${item.display_name} (${item.rarity})` : `${label} (Empty)`}
      onMouseEnter={() => {
        if (item) onSelect(item);
      }}
      onClick={() => onSelect(item ?? null)}
    >
      {iconUrl ? (
        <img src={iconUrl} alt={item?.display_name ?? label} draggable={false} />
      ) : (
        <span className="tq2-gear-placeholder">
          {item ? item.display_name : label}
        </span>
      )}
    </button>
  );
}

export function EquipmentBagsPanel({
  character,
  allCharacters,
  gameRunning,
  saving,
  onDeleteItem,
  onTransferItem,
  onPickInstallDir,
}: Props) {
  const [selectedBag, setSelectedBag] = useState<number>(0);
  const [isMale, setIsMale] = useState<boolean>(true);
  const [weaponSet, setWeaponSet] = useState<1 | 2>(1);
  const [inspected, setInspected] = useState<ItemSummary | null>(
    () => character.equipment[0] ?? null
  );
  const [transferTargetChar, setTransferTargetChar] = useState<string>(
    character.summary.id
  );
  const [transferTargetBag, setTransferTargetBag] = useState<number>(0);

  useEffect(() => {
    setInspected(character.equipment[0] ?? null);
  }, [character.summary.id, character.equipment]);

  const itemBySlotKey = useMemo(() => {
    const map: Record<string, ItemSummary> = {};
    for (const item of character.equipment) {
      const key = SLOT_KEY_BY_NUM[item.slot];
      if (key) map[key] = item;
    }
    return map;
  }, [character.equipment]);

  const equippedSlotMap = useMemo(() => {
    const map: Record<string, string> = {};
    for (const [k, item] of Object.entries(itemBySlotKey)) {
      map[k] = item.package_path;
    }
    if (weaponSet === 2) {
      if (itemBySlotKey.weapon2_main) {
        map.weapon1_main = itemBySlotKey.weapon2_main.package_path;
      } else {
        delete map.weapon1_main;
      }
      if (itemBySlotKey.weapon2_off) {
        map.weapon1_off = itemBySlotKey.weapon2_off.package_path;
      } else {
        delete map.weapon1_off;
      }
    }
    return map;
  }, [itemBySlotKey, weaponSet]);

  const mainHandKey = weaponSet === 1 ? "weapon1_main" : "weapon2_main";
  const offHandKey = weaponSet === 1 ? "weapon1_off" : "weapon2_off";

  const renderSlot = (slotKey: string, sizeClass: string, placeholder: string) => {
    const item = itemBySlotKey[slotKey];
    const selected = Boolean(item && inspected && inspected.slot === item.slot);
    return (
      <GearSlotTile
        key={slotKey}
        label={placeholder}
        sizeClass={sizeClass}
        item={item}
        selected={selected}
        onSelect={setInspected}
      />
    );
  };

  const currentBag =
    character.inventories.find((b) => b.index === selectedBag) ??
    character.inventories[0];

  const transferableBags = [
    { index: 0, label: "Main Backpack" },
    { index: 3, label: "Extended Storage" },
    { index: 4, label: "Relics & Charms Bag" },
  ];

  const canModifyBag = currentBag && currentBag.index !== 2;

  return (
    <div style={{ display: "flex", flexDirection: "column", gap: 16 }}>
      <section className="card">
        <div className="card-header">
          <h2 className="card-title">
            Equipped Gear ({character.equipment.length})
          </h2>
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
        </div>

        <div className="equipped-around-layout">
          <div className="tq2-gear-frame">
            <div className="tq2-gear-col">
              {renderSlot(mainHandKey, "slot-weapon", `Main ${weaponSet === 1 ? "I" : "II"}`)}
              {renderSlot("torso", "slot-chest", "Torso")}
              {renderSlot("legs", "slot-legs", "Legs")}
            </div>

            <div className="tq2-gear-center">
              <div className="tq2-gear-head-row">
                <div className="tq2-gear-mini-stack">
                  <button
                    type="button"
                    className="tq2-weapon-swap-btn"
                    title={`Switch weapon set (Set ${weaponSet === 1 ? "I" : "II"})`}
                    onClick={() => setWeaponSet((prev) => (prev === 1 ? 2 : 1))}
                  >
                    <span>⇄</span>
                    <span>{weaponSet === 1 ? "I" : "II"}</span>
                  </button>
                  {renderSlot("ring1", "slot-small", "Ring")}
                </div>

                {renderSlot("head", "slot-head", "Head")}

                <div className="tq2-gear-mini-stack">
                  {renderSlot("necklace", "slot-small", "Amulet")}
                  {renderSlot("ring2", "slot-small", "Ring")}
                </div>
              </div>

              <Character3DViewer
                equippedBySlot={equippedSlotMap}
                isMale={isMale}
                embedded
                fallbackTitle={character.summary.name}
                fallbackSubtitle={`Lv ${character.attributes.level} · ${character.summary.mastery_title}`}
                portraitUrl={character.summary.portrait_data_url}
                onPickInstallDir={onPickInstallDir}
              />

              <div className="tq2-gear-belt-row">
                {renderSlot("talisman", "slot-small", "Talisman")}
                {renderSlot("waist", "slot-belt", "Waist")}
              </div>
            </div>

            <div className="tq2-gear-col">
              {renderSlot(offHandKey, "slot-weapon", `Off ${weaponSet === 1 ? "I" : "II"}`)}
              {renderSlot("shoulders", "slot-square", "Shoulders")}
              {renderSlot("arms", "slot-square", "Arms")}
            </div>
          </div>

          <div className="tq2-gear-inspector">
            <div className="kv-label" style={{ marginBottom: 8 }}>
              Inspected Item
            </div>
            {inspected ? (
              <ItemCard item={inspected} />
            ) : (
              <div className="empty-state" style={{ padding: "24px 12px" }}>
                Hover or click any gear slot around the hero to inspect its stats.
              </div>
            )}
          </div>
        </div>
      </section>

      <section className="card">
        <div className="card-header">
          <h2 className="card-title">Character Inventories &amp; Transfers</h2>
          {currentBag && (
            <span className="pill aegean">
              {currentBag.items.length} / {currentBag.num_slots} slots occupied
            </span>
          )}
        </div>

        <div className="sub-tabs">
          {character.inventories.map((bag) => (
            <button
              key={bag.index}
              type="button"
              className={`sub-tab ${bag.index === currentBag?.index ? "active" : ""}`}
              onClick={() => setSelectedBag(bag.index)}
            >
              {bag.label} ({bag.items.length})
            </button>
          ))}
        </div>

        {canModifyBag && (
          <div className="transfer-bar">
            <span>Transfer destination:</span>
            <select
              value={transferTargetChar}
              onChange={(e) => setTransferTargetChar(e.target.value)}
            >
              {allCharacters.map((c) => (
                <option key={c.id} value={c.id}>
                  {c.name} (Lv {c.level})
                  {c.id === character.summary.id ? " [Current]" : ""}
                </option>
              ))}
            </select>
            <select
              value={transferTargetBag}
              onChange={(e) => setTransferTargetBag(Number(e.target.value))}
            >
              {transferableBags.map((b) => (
                <option key={b.index} value={b.index}>
                  {b.label}
                </option>
              ))}
            </select>
          </div>
        )}

        {!currentBag || currentBag.items.length === 0 ? (
          <div className="empty-state">This container is currently empty.</div>
        ) : (
          <div className="item-grid">
            {currentBag.items.map((item) => (
              <ItemCard
                key={`bag-${currentBag.index}-${item.slot}`}
                item={item}
                actions={
                  canModifyBag ? (
                    <>
                      <button
                        type="button"
                        className="secondary"
                        disabled={
                          saving ||
                          gameRunning ||
                          (transferTargetChar === character.summary.id &&
                            transferTargetBag === currentBag.index)
                        }
                        onClick={() =>
                          void onTransferItem(
                            currentBag.index,
                            item.slot,
                            transferTargetChar,
                            transferTargetBag
                          )
                        }
                      >
                        Transfer
                      </button>
                      <button
                        type="button"
                        className="danger"
                        disabled={saving || gameRunning}
                        onClick={() => void onDeleteItem(currentBag.index, item.slot)}
                      >
                        Remove
                      </button>
                    </>
                  ) : undefined
                }
              />
            ))}
          </div>
        )}
      </section>
    </div>
  );
}
