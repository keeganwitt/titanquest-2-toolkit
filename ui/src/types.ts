export interface DiscoveredEnvironment {
  install_dir: string | null;
  save_dir: string | null;
  game_version: string | null;
  has_shared_caravan: boolean;
  character_ids: string[];
}

export interface ManifestVerification {
  present: boolean;
  total_entries: number;
  matched_sav_checksums: number;
  mismatched_entries: string[];
}

export interface WorkspaceStatus {
  environment: DiscoveredEnvironment;
  running_process: string | null;
  manifest: ManifestVerification;
  localization_tables: number;
  localization_entries: number;
}

export interface CharacterListItem {
  id: string;
  name: string;
  level: number;
  mastery_title: string;
  difficulty: string;
  play_time_seconds: number;
  last_save_iso: string | null;
  project_version: string | null;
  engine_version: string;
  portrait_data_url: string | null;
}

export interface CharacterAttributesSummary {
  level: number;
  level_progress: number;
  unspent_ap: number;
  might: number;
  knowledge: number;
  agility: number;
  vigor: number;
}

export interface MasteryAbilitySummary {
  index: number;
  invested_points: number;
  modifier_count: number;
  modifiers: string[];
}

export interface MasterySlotSummary {
  slot_index: number;
  asset_path: string | null;
  display_name: string;
  tears: number;
  invested_mastery_points: number;
  active_abilities_total: number;
  active_points_spent: number;
  passive_abilities_total: number;
  passive_points_spent: number;
  invested_actives: MasteryAbilitySummary[];
  invested_passives: MasteryAbilitySummary[];
}

export interface MasteryOverview {
  masteries: MasterySlotSummary[];
  unspent_active_points: number;
  unspent_passive_points: number;
  unspent_mastery_points: number;
  is_upgrading_unlocked: boolean;
}

export interface ItemSummary {
  slot: number;
  slot_label: string;
  package_path: string;
  asset_name: string;
  display_name: string;
  quantity: number;
  rarity: string;
  level: number | null;
  gold_value: number | null;
  base_armor: number | null;
  base_attack_damage: number | null;
  attack_speed_factor: number | null;
  icon_asset: string | null;
  affix_count: number;
  tags: string[];
}

export interface InventoryContainerSummary {
  index: number;
  label: string;
  num_slots: number;
  items: ItemSummary[];
}

export interface MetaStatsSummary {
  kill_counter: number;
  strongest_kill_name: string | null;
  strongest_kill_level: number | null;
  strongest_kill_tier: number | null;
}

export interface CharacterDetail {
  summary: CharacterListItem;
  attributes: CharacterAttributesSummary;
  gold: number;
  masteries: MasteryOverview;
  equipment: ItemSummary[];
  inventories: InventoryContainerSummary[];
  meta_stats: MetaStatsSummary;
  waypoints: string[];
  last_town_hub: string | null;
  obtained_rewards: string[];
  active_quest_buckets: number;
  seen_quest_goals: string[];
  level_map_name: string | null;
  file_hashes: Record<string, string>;
}

export interface CaravanTabSummary {
  inventory_index: number;
  tab_index: number;
  custom_name: string;
  icon_asset: string | null;
  color: [number, number, number, number] | null;
  is_cross_character: boolean;
}

export interface SharedCaravanSummary {
  present: boolean;
  softcore_tabs: CaravanTabSummary[];
  hardcore_tabs: CaravanTabSummary[];
  sha256: string | null;
}

export interface CharacterEdits {
  unspent_ap: number | null;
  might: number | null;
  knowledge: number | null;
  agility: number | null;
  vigor: number | null;
  gold: number | null;
  unspent_active_points: number | null;
  unspent_passive_points: number | null;
  unspent_mastery_points: number | null;
}

export interface BackupEntry {
  backup_id: string;
  character_id: string;
  reason: string;
  created_at: string;
  backup_dir: string;
  files: string[];
}

export interface RenameResult {
  new_character_id: string;
  backup: BackupEntry;
}

export interface DetailedAbilitySlot {
  index: number;
  tag: string | null;
  skill_key: string;
  display_name: string;
  description: string | null;
  invested_points: number;
  modifier_count: number;
  modifiers: string[];
}

export interface DetailedMasterySlot {
  slot_index: number;
  mastery_id: string | null;
  asset_path: string | null;
  display_name: string;
  tears: number;
  invested_mastery_points: number;
  actives: DetailedAbilitySlot[];
  passives: DetailedAbilitySlot[];
}

export interface DetailedMasteryState {
  masteries: DetailedMasterySlot[];
  unspent_active_points: number;
  unspent_passive_points: number;
  unspent_mastery_points: number;
  is_upgrading_unlocked: boolean;
  unlocked_slots: boolean[];
}

export interface MasteryRespecDraft {
  slot_index: number;
  new_mastery_id: string | null;
  invested_mastery_points: number | null;
  active_ranks: Record<number, number>;
  passive_ranks: Record<number, number>;
  clear_modifiers: boolean;
}

export interface RespecRequest {
  mastery_edits: MasteryRespecDraft[];
  unspent_active_points: number | null;
  unspent_passive_points: number | null;
  unspent_mastery_points: number | null;
  full_refund: boolean;
}

export interface TransferResult {
  destination_slot: number;
  source_backup: BackupEntry;
  destination_backup: BackupEntry | null;
}

export interface CodexModifierEntry {
  key: string;
  name: string;
  description: string;
}

export interface CodexSkillEntry {
  key: string;
  name: string;
  description: string;
  kind: string;
  modifiers: CodexModifierEntry[];
}

export interface CodexMasteryEntry {
  id: string;
  name: string;
  slogan: string;
  description: string;
  actives: CodexSkillEntry[];
  passives: CodexSkillEntry[];
}

export interface CodexClassCombo {
  mastery_a: string;
  mastery_b: string | null;
  title: string;
  description: string;
}

export interface CodexItemEntry {
  asset_path: string;
  asset_name: string;
  display_name: string;
  category: string;
  sub_category: string;
  class_name: string;
  is_unique: boolean;
}

export interface CodexCreatureEntry {
  asset_path: string;
  asset_name: string;
  display_name: string;
  category: string;
  is_boss: boolean;
  is_npc: boolean;
}

export interface CodexQuestEntry {
  asset_path: string;
  asset_name: string;
  display_name: string;
  region: string;
}

export interface CodexShrineEntry {
  key: string;
  name: string;
  category: string;
  description: string | null;
}

export interface ReferenceDatabase {
  masteries: CodexMasteryEntry[];
  class_combinations: CodexClassCombo[];
  items: CodexItemEntry[];
  creatures: CodexCreatureEntry[];
  quests: CodexQuestEntry[];
  shrines_and_rituals: CodexShrineEntry[];
  map_areas: CodexShrineEntry[];
}

export interface SoundtrackTrack {
  index: number;
  raw_name: string;
  title: string;
  chapter: string;
  sample_rate: number;
  channels: number;
  duration_seconds: number;
}
