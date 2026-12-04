//! Keymap store, preset resolution, Yazi/Glaza TOML layering, and sequence matching.

use crate::{
    actions::{ACTION_DEFS, ActionId, action_def, canonical_run_for_action},
    yazi_bridge::{map_yazi_run_to_action, to_yazi_on_tokens, to_yazi_toml_key},
};
pub use glaza_yazi_config::KeymapMode;
use glaza_yazi_config::{
    GlazaConfig, KeymapMgrSection, YaziConfig, YaziKeyRule, format_keymap_toml, parse_yazi_on,
    save_keymap_mgr_toml,
};
use std::{
    collections::{BTreeMap, HashSet},
    path::PathBuf,
};

/// Source layer that contributed an active keybinding.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BindingOrigin {
    Preset,
    Yazi,
    Glaza,
}

/// A user-defined `keymap.toml` binding that does not map to a built-in [`ActionId`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CustomBinding {
    pub combo: String,
    pub runs: Vec<String>,
    pub desc: String,
    pub origin: BindingOrigin,
}

/// Result of matching a key sequence against active bindings.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MatchResult {
    pub action: Option<ActionId>,
    pub custom_runs: Option<Vec<String>>,
    pub has_prefix: bool,
}

/// A completion candidate displayed when a multi-key prefix is active.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PrefixCandidate {
    pub key: String,
    pub desc: String,
    pub action: Option<ActionId>,
    pub custom_runs: Option<Vec<String>>,
}

/// Stateful keymap registry layering built-in presets, Yazi `keymap.toml`, and Glaza `keymap.toml`.
pub struct KeymapStore {
    mode: KeymapMode,
    bindings: BTreeMap<ActionId, Vec<String>>,
    origins: BTreeMap<(ActionId, String), BindingOrigin>,
    custom_bindings: Vec<CustomBinding>,
    yazi_rules: KeymapMgrSection,
    glaza_rules: KeymapMgrSection,
    glaza_dir: Option<PathBuf>,
}

impl KeymapStore {
    /// Loads keymap layers from `yazi_cfg` (base) and `glaza_cfg` (overlay).
    pub fn load(yazi_cfg: &YaziConfig, glaza_cfg: &GlazaConfig) -> Self {
        let mut store = Self {
            mode: glaza_cfg.keymap.mode,
            bindings: BTreeMap::new(),
            origins: BTreeMap::new(),
            custom_bindings: Vec::new(),
            yazi_rules: yazi_cfg.keymap_mgr.clone(),
            glaza_rules: glaza_cfg.keymap_mgr.clone(),
            glaza_dir: glaza_cfg.config_dir.clone(),
        };
        store.rebuild();
        store
    }

    /// Reloads both Yazi base rules and Glaza overlay rules from updated configs.
    pub fn reload(&mut self, yazi_cfg: &YaziConfig, glaza_cfg: &GlazaConfig) {
        self.mode = glaza_cfg.keymap.mode;
        self.yazi_rules = yazi_cfg.keymap_mgr.clone();
        self.glaza_rules = glaza_cfg.keymap_mgr.clone();
        self.glaza_dir = glaza_cfg.config_dir.clone();
        self.rebuild();
    }

    /// Returns the currently active [`KeymapMode`].
    pub fn mode(&self) -> KeymapMode {
        self.mode
    }

    /// Returns custom Yazi/Glaza `keymap.toml` bindings that do not map to built-in actions.
    pub fn custom_bindings(&self) -> &[CustomBinding] {
        &self.custom_bindings
    }

    /// Returns the Glaza overlay `keymap.toml` section.
    pub fn glaza_rules(&self) -> &KeymapMgrSection {
        &self.glaza_rules
    }

    /// Returns the layer origin (`Preset`, `Yazi`, or `Glaza`) for `(id, combo)`.
    pub fn binding_origin(&self, id: ActionId, combo: &str) -> BindingOrigin {
        self.origins
            .get(&(id, combo.to_owned()))
            .copied()
            .unwrap_or(BindingOrigin::Preset)
    }

    /// Switches preset mode, updates `glaza_cfg`, rebuilds bindings, and saves `config.toml`.
    pub fn set_mode(&mut self, mode: KeymapMode, glaza_cfg: &mut GlazaConfig) {
        self.mode = mode;
        glaza_cfg.keymap.mode = mode;
        self.rebuild();
        glaza_cfg.save_config_toml();
    }

    /// Returns the bound key combos for `id`.
    pub fn get_bindings(&self, id: ActionId) -> &[String] {
        self.bindings.get(&id).map(Vec::as_slice).unwrap_or(&[])
    }

    /// Adds `combo` for `id` into the Glaza `keymap.toml` overlay, rebuilds, and persists.
    pub fn add_binding(&mut self, id: ActionId, combo: &str) {
        let norm = normalize_combo(combo);
        if norm.is_empty() {
            return;
        }
        Self::retain_non_noop_rules_for_combo(&mut self.glaza_rules, &norm);
        self.glaza_rules.prepend_keymap.push(YaziKeyRule {
            on: to_yazi_on_tokens(&norm),
            run: vec![canonical_run_for_action(id).to_owned()],
            desc: action_def(id).map(|d| d.desc.to_owned()),
            for_os: None,
        });
        self.rebuild();
        self.save_keymap_toml();
    }

    /// Adds a custom keymap rule (such as `shell -- qlmanage -p %h`) into Glaza's overlay and persists.
    pub fn add_custom_binding(&mut self, combo: &str, run: &str, desc: Option<&str>) {
        let norm = normalize_combo(combo);
        let run_trimmed = run.trim();
        if norm.is_empty() || run_trimmed.is_empty() {
            return;
        }
        Self::retain_non_noop_rules_for_combo(&mut self.glaza_rules, &norm);
        self.glaza_rules.prepend_keymap.push(YaziKeyRule {
            on: to_yazi_on_tokens(&norm),
            run: vec![run_trimmed.to_owned()],
            desc: desc.map(str::trim).filter(|s| !s.is_empty()).map(str::to_owned),
            for_os: None,
        });
        self.rebuild();
        self.save_keymap_toml();
    }

    /// Removes a custom rule for `combo` from Glaza's overlay (adding `noop` if inherited from Yazi/Preset).
    pub fn remove_custom_binding(&mut self, combo: &str) {
        let norm = normalize_combo(combo);
        if norm.is_empty() {
            return;
        }
        let was_glaza = self
            .custom_bindings
            .iter()
            .any(|c| c.combo == norm && c.origin == BindingOrigin::Glaza);
        Self::retain_non_noop_rules_for_combo(&mut self.glaza_rules, &norm);
        self.rebuild();
        if !was_glaza && self.is_combo_bound(&norm) {
            self.glaza_rules.prepend_keymap.push(YaziKeyRule {
                on: to_yazi_on_tokens(&norm),
                run: vec!["noop".to_owned()],
                desc: Some(format!("Unbind {norm}")),
                for_os: None,
            });
            self.rebuild();
        }
        self.save_keymap_toml();
    }

    /// Removes `combo` from `id` in the Glaza overlay (adding a `noop` rule if inherited from Yazi/Preset).
    pub fn remove_binding(&mut self, id: ActionId, combo: &str) {
        let norm = normalize_combo(combo);
        if norm.is_empty() {
            return;
        }
        Self::retain_non_noop_rules_for_combo(&mut self.glaza_rules, &norm);
        self.rebuild();
        if self.get_bindings(id).iter().any(|c| c == &norm) || self.is_combo_bound(&norm) {
            self.glaza_rules.prepend_keymap.push(YaziKeyRule {
                on: to_yazi_on_tokens(&norm),
                run: vec!["noop".to_owned()],
                desc: Some(format!("Unbind {norm}")),
                for_os: None,
            });
            self.rebuild();
        }
        self.save_keymap_toml();
    }

    /// Clears Glaza overlay rules affecting `id`, restoring Yazi/Preset bindings, and persists.
    pub fn reset_action(&mut self, id: ActionId) {
        let mut base_store = Self {
            mode: self.mode,
            bindings: BTreeMap::new(),
            origins: BTreeMap::new(),
            custom_bindings: Vec::new(),
            yazi_rules: self.yazi_rules.clone(),
            glaza_rules: KeymapMgrSection::default(),
            glaza_dir: None,
        };
        base_store.rebuild();
        let base_combos: HashSet<String> = base_store.get_bindings(id).iter().cloned().collect();

        let keep_rule = |rule: &YaziKeyRule| {
            if map_yazi_run_to_action(&rule.run) == Some(id) {
                return false;
            }
            if rule.run.len() == 1
                && rule.run[0].trim() == "noop"
                && let Some(raw_combo) = parse_yazi_on(&rule.on)
                && base_combos.contains(&normalize_combo(&raw_combo))
            {
                return false;
            }
            true
        };
        self.glaza_rules.prepend_keymap.retain(&keep_rule);
        self.glaza_rules.append_keymap.retain(&keep_rule);
        if let Some(full) = &mut self.glaza_rules.keymap {
            full.retain(&keep_rule);
            if full.is_empty() {
                self.glaza_rules.keymap = None;
            }
        }
        self.rebuild();
        self.save_keymap_toml();
    }

    /// Clears the entire Glaza `keymap.toml` overlay, restoring Yazi + preset bindings.
    pub fn reset_all(&mut self) {
        self.glaza_rules = KeymapMgrSection::default();
        self.rebuild();
        self.save_keymap_toml();
    }

    /// Matches a key sequence against active bindings and indicates whether longer sequences exist.
    pub fn match_step(&self, sequence: &[String]) -> MatchResult {
        let joined = sequence.join(" ");
        let prefix = format!("{joined} ");
        let mut exact = None;
        let mut custom_runs = None;
        let mut has_prefix = false;

        for def in ACTION_DEFS {
            for combo in self.get_bindings(def.id) {
                if combo == &joined {
                    exact = Some(def.id);
                    custom_runs = None;
                } else if combo.starts_with(&prefix) {
                    has_prefix = true;
                }
            }
        }

        for custom in &self.custom_bindings {
            if custom.combo == joined {
                exact = None;
                custom_runs = Some(custom.runs.clone());
            } else if custom.combo.starts_with(&prefix) {
                has_prefix = true;
            }
        }

        MatchResult {
            action: exact,
            custom_runs,
            has_prefix,
        }
    }

    /// Returns all bindings that begin with `prefix_keys`.
    pub fn candidates_for_prefix(&self, prefix_keys: &[String]) -> Vec<PrefixCandidate> {
        let prefix = format!("{} ", prefix_keys.join(" "));
        let mut out = Vec::new();

        for def in ACTION_DEFS {
            for combo in self.get_bindings(def.id) {
                if let Some(rest) = combo.strip_prefix(&prefix) {
                    out.push(PrefixCandidate {
                        key: rest.to_owned(),
                        desc: def.desc.to_owned(),
                        action: Some(def.id),
                        custom_runs: None,
                    });
                }
            }
        }
        for custom in &self.custom_bindings {
            if let Some(rest) = custom.combo.strip_prefix(&prefix) {
                out.push(PrefixCandidate {
                    key: rest.to_owned(),
                    desc: custom.desc.clone(),
                    action: None,
                    custom_runs: Some(custom.runs.clone()),
                });
            }
        }
        out
    }

    /// Renders Glaza's current `keymap.toml` overlay in Yazi-compatible TOML format.
    pub fn glaza_keymap_toml(&self) -> String {
        format_keymap_toml(&self.glaza_rules)
    }

    /// Exports all effective bindings in Yazi `keymap.toml` `[[mgr.prepend_keymap]]` format.
    pub fn export_yazi_toml(&self) -> String {
        let mut lines = vec![
            "# Effective Glaza + Yazi keymap — compatible with Yazi keymap.toml".to_owned(),
            String::new(),
        ];
        for def in ACTION_DEFS {
            let run = canonical_run_for_action(def.id);
            for combo in self.get_bindings(def.id) {
                lines.push("[[mgr.prepend_keymap]]".to_owned());
                lines.push(format!("on   = {}", to_yazi_toml_key(combo)));
                lines.push(format!("run  = \"{run}\""));
                lines.push(format!("desc = \"{}\"", def.desc));
                lines.push(String::new());
            }
        }
        lines.join("\n")
    }

    fn rebuild(&mut self) {
        self.bindings = build_preset_bindings(self.mode);
        self.origins.clear();
        for (id, combos) in &self.bindings {
            for combo in combos {
                self.origins.insert((*id, combo.clone()), BindingOrigin::Preset);
            }
        }
        self.custom_bindings.clear();

        let yazi_rules = self.yazi_rules.clone();
        self.apply_section(&yazi_rules, BindingOrigin::Yazi, false);

        let glaza_rules = self.glaza_rules.clone();
        self.apply_section(&glaza_rules, BindingOrigin::Glaza, true);
    }

    fn apply_section(
        &mut self,
        section: &KeymapMgrSection,
        origin: BindingOrigin,
        clear_all_on_full: bool,
    ) {
        if let Some(full_rules) = &section.keymap {
            for def in ACTION_DEFS {
                if clear_all_on_full || def.yazi_run.is_some() {
                    self.bindings.insert(def.id, Vec::new());
                }
            }
            if clear_all_on_full {
                self.origins.clear();
                self.custom_bindings.clear();
            } else {
                self.origins
                    .retain(|(id, _), _| action_def(*id).is_some_and(|d| d.yazi_run.is_none()));
            }
            for rule in full_rules {
                self.apply_yazi_rule(rule, true, origin);
            }
        }

        for rule in &section.append_keymap {
            self.apply_yazi_rule(rule, false, origin);
        }

        for rule in &section.prepend_keymap {
            self.apply_yazi_rule(rule, true, origin);
        }
    }

    fn apply_yazi_rule(&mut self, rule: &YaziKeyRule, overwrite_existing: bool, origin: BindingOrigin) {
        if !rule.matches_current_os() {
            return;
        }
        let Some(raw_combo) = parse_yazi_on(&rule.on) else {
            return;
        };
        let combo = normalize_combo(&raw_combo);
        if combo.is_empty() {
            return;
        }

        let already_bound = self.bindings.values().any(|list| list.contains(&combo))
            || self.custom_bindings.iter().any(|c| c.combo == combo);
        if !overwrite_existing && already_bound {
            return;
        }

        // In Yazi, `run = "noop"` disables a key cleanly.
        if rule.run.len() == 1 && rule.run[0].trim() == "noop" {
            self.remove_combo_everywhere(&combo, None);
            return;
        }

        if let Some(action_id) = map_yazi_run_to_action(&rule.run) {
            self.remove_combo_everywhere(&combo, Some(action_id));
            let list = self.bindings.entry(action_id).or_default();
            if !list.contains(&combo) {
                list.push(combo.clone());
            }
            self.origins.insert((action_id, combo), origin);
        } else {
            self.remove_combo_everywhere(&combo, None);
            self.custom_bindings.push(CustomBinding {
                combo,
                runs: rule.run.clone(),
                desc: rule
                    .desc
                    .clone()
                    .unwrap_or_else(|| rule.run.join("; ")),
                origin,
            });
        }
    }

    fn remove_combo_everywhere(&mut self, combo: &str, keep_id: Option<ActionId>) {
        for (id, list) in &mut self.bindings {
            if Some(*id) != keep_id {
                list.retain(|c| c != combo);
                self.origins.remove(&(*id, combo.to_owned()));
            }
        }
        self.custom_bindings.retain(|c| c.combo != combo);
    }

    fn is_combo_bound(&self, combo: &str) -> bool {
        self.bindings.values().any(|list| list.iter().any(|c| c == combo))
            || self.custom_bindings.iter().any(|c| c.combo == combo)
    }

    fn retain_non_noop_rules_for_combo(section: &mut KeymapMgrSection, combo: &str) {
        let is_noop_for_combo = |rule: &YaziKeyRule| {
            let matches_combo = parse_yazi_on(&rule.on)
                .map(|raw| normalize_combo(&raw) == combo)
                .unwrap_or(false);
            if !matches_combo {
                return true;
            }
            rule.run.len() == 1 && rule.run[0].trim() == "noop"
        };
        section.prepend_keymap.retain(&is_noop_for_combo);
        section.append_keymap.retain(&is_noop_for_combo);
        if let Some(full) = &mut section.keymap {
            full.retain(&is_noop_for_combo);
            if full.is_empty() {
                section.keymap = None;
            }
        }
    }

    fn save_keymap_toml(&self) {
        let Some(dir) = &self.glaza_dir else {
            return;
        };
        save_keymap_mgr_toml(dir, &self.glaza_rules);
    }
}

/// Builds the default keymap table for the given [`KeymapMode`].
pub fn build_preset_bindings(mode: KeymapMode) -> BTreeMap<ActionId, Vec<String>> {
    let mut map = BTreeMap::new();
    for def in ACTION_DEFS {
        let list = match mode {
            KeymapMode::YaziPlus => def.defaults.iter().map(|s| (*s).to_owned()).collect(),
            KeymapMode::StrictYazi => {
                if def.extra {
                    Vec::new()
                } else {
                    let excluded: HashSet<&str> = def.extra_keys.iter().copied().collect();
                    def.defaults
                        .iter()
                        .filter(|s| !excluded.contains(**s))
                        .map(|s| (*s).to_owned())
                        .collect()
                }
            }
        };
        map.insert(def.id, list);
    }
    map
}

/// Normalizes modifier ordering (`Cmd`, `Ctrl`, `Alt`, `Shift`) and whitespace in a key combo.
pub fn normalize_combo(combo: &str) -> String {
    combo
        .split_whitespace()
        .map(|part| {
            if part.chars().count() == 1 {
                return part.to_owned();
            }
            let mut tokens: Vec<&str> = part.split('+').filter(|t| !t.is_empty()).collect();
            if tokens.is_empty() {
                return String::new();
            }
            let key = tokens.pop().unwrap_or_default();
            let mods: HashSet<&str> = tokens.into_iter().collect();
            let mut out = Vec::new();
            for m in ["Cmd", "Ctrl", "Alt", "Shift"] {
                if mods.contains(m) {
                    out.push(m);
                }
            }
            out.push(key);
            out.join("+")
        })
        .filter(|s| !s.is_empty())
        .collect::<Vec<_>>()
        .join(" ")
}

#[cfg(test)]
mod tests {
    use super::{BindingOrigin, KeymapMode, KeymapStore};
    use crate::actions::ActionId;
    use glaza_yazi_config::{GlazaConfig, KeymapMgrSection, YaziConfig, YaziKeyRule};

    fn test_store(mode: KeymapMode, yazi_rules: KeymapMgrSection) -> KeymapStore {
        let yazi_cfg = YaziConfig {
            keymap_mgr: yazi_rules,
            ..YaziConfig::default()
        };
        let mut glaza_cfg = GlazaConfig::default();
        glaza_cfg.keymap.mode = mode;
        KeymapStore::load(&yazi_cfg, &glaza_cfg)
    }

    #[test]
    fn matches_full_yazi_keymap_and_user_prepend_overrides() {
        let store = test_store(KeymapMode::YaziPlus, KeymapMgrSection::default());
        assert_eq!(store.match_step(&["Shift+Space".into()]).action, Some(ActionId::QuickLook));
        assert_eq!(store.match_step(&["Delete".into()]).action, Some(ActionId::Trash));
        assert_eq!(store.match_step(&["Cmd+Backspace".into()]).action, Some(ActionId::Trash));
        assert_eq!(store.match_step(&["Backspace".into()]).action, None);
        assert_eq!(store.match_step(&["Ctrl+u".into()]).action, Some(ActionId::HalfPageUp));
        assert_eq!(store.match_step(&["Ctrl+d".into()]).action, Some(ActionId::HalfPageDown));
        assert_eq!(store.match_step(&["~".into()]).action, Some(ActionId::GoHome));
        assert_eq!(store.match_step(&["g".into(), "c".into()]).action, Some(ActionId::GoConfig));
        assert_eq!(store.match_step(&["g".into(), "d".into()]).action, Some(ActionId::GoDownloads));
        assert_eq!(store.match_step(&["g".into(), "Space".into()]).action, Some(ActionId::EditPath));
        assert_eq!(store.match_step(&[",".into(), "m".into()]).action, Some(ActionId::SortMtime));
        assert_eq!(store.match_step(&[",".into(), "M".into()]).action, Some(ActionId::SortMtimeRev));
        assert!(store.match_step(&["m".into()]).has_prefix);
        assert_eq!(store.match_step(&["m".into(), "s".into()]).action, Some(ActionId::LinemodeSize));
        assert_eq!(store.match_step(&["m".into(), "p".into()]).action, Some(ActionId::LinemodePerms));
        assert_eq!(store.match_step(&["m".into(), "b".into()]).action, Some(ActionId::LinemodeBtime));
        assert_eq!(store.match_step(&["m".into(), "m".into()]).action, Some(ActionId::LinemodeMtime));
        assert_eq!(store.match_step(&["m".into(), "o".into()]).action, Some(ActionId::LinemodeOwner));
        assert_eq!(store.match_step(&["m".into(), "n".into()]).action, Some(ActionId::LinemodeNone));
        assert_eq!(store.candidates_for_prefix(&["m".into()]).len(), 6);
        assert_eq!(store.match_step(&["c".into(), "c".into()]).action, Some(ActionId::CopyPath));
        assert_eq!(store.match_step(&["c".into(), "d".into()]).action, Some(ActionId::CopyDir));
        assert_eq!(store.match_step(&["c".into(), "f".into()]).action, Some(ActionId::CopyName));
        assert_eq!(store.match_step(&["c".into(), "n".into()]).action, Some(ActionId::CopyNameNoExt));
        assert_eq!(store.match_step(&["Ctrl+c".into()]).action, Some(ActionId::TabClose));
        assert_eq!(store.match_step(&["Ctrl+r".into()]).action, Some(ActionId::SelectInvert));
        assert_eq!(store.match_step(&["w".into()]).action, Some(ActionId::TasksShow));
        assert_eq!(store.match_step(&["F1".into()]).action, Some(ActionId::Help));
        assert_eq!(store.match_step(&["Cmd+,".into()]).action, Some(ActionId::Help));
        assert_eq!(store.match_step(&["Tab".into()]).action, Some(ActionId::Spot));

        // Verify user's ~/.config/yazi/keymap.toml prepend_keymap overrides cleanly.
        let rules = KeymapMgrSection {
            keymap: None,
            prepend_keymap: vec![
                YaziKeyRule { on: vec!["e".into()], run: vec!["open".into()], desc: None, for_os: None },
                YaziKeyRule { on: vec!["o".into()], run: vec!["open".into()], desc: None, for_os: None },
                YaziKeyRule { on: vec!["<Enter>".into()], run: vec!["enter".into()], desc: None, for_os: None },
                YaziKeyRule { on: vec!["g".into(), "p".into()], run: vec!["cd /tmp".into()], desc: None, for_os: None },
            ],
            append_keymap: Vec::new(),
        };
        let store_custom = test_store(KeymapMode::YaziPlus, rules);
        assert_eq!(store_custom.match_step(&["e".into()]).action, Some(ActionId::OpenSelected));
        assert_eq!(store_custom.binding_origin(ActionId::OpenSelected, "e"), BindingOrigin::Yazi);
        assert_eq!(store_custom.match_step(&["o".into()]).action, Some(ActionId::OpenSelected));
        assert_eq!(store_custom.match_step(&["Enter".into()]).action, Some(ActionId::EnterDir));
        assert_eq!(
            store_custom.match_step(&["g".into(), "p".into()]).custom_runs,
            Some(vec!["cd /tmp".into()])
        );

        let strict_store = test_store(KeymapMode::StrictYazi, KeymapMgrSection::default());
        assert_eq!(strict_store.match_step(&["d".into()]).action, Some(ActionId::Trash));
        assert_eq!(strict_store.match_step(&["Delete".into()]).action, None);
        assert_eq!(strict_store.match_step(&["Shift+Space".into()]).action, None);
    }

    #[test]
    fn glaza_keymap_toml_overlay_persists_and_resets_without_touching_yazi() {
        use std::sync::atomic::{AtomicU64, Ordering};
        static SEQ: AtomicU64 = AtomicU64::new(0);
        struct TempDir(std::path::PathBuf);
        impl TempDir {
            fn new(prefix: &str) -> Self {
                let n = SEQ.fetch_add(1, Ordering::Relaxed);
                let dir = std::env::temp_dir().join(format!(
                    "glaza-keymap-{prefix}-{}-{n}",
                    std::process::id()
                ));
                let _ = std::fs::remove_dir_all(&dir);
                std::fs::create_dir_all(&dir).unwrap();
                Self(dir)
            }
            fn path(&self) -> &std::path::Path {
                &self.0
            }
        }
        impl Drop for TempDir {
            fn drop(&mut self) {
                let _ = std::fs::remove_dir_all(&self.0);
            }
        }

        let yazi_dir = TempDir::new("yazi");
        let glaza_dir = TempDir::new("glaza");
        std::fs::write(
            yazi_dir.path().join("keymap.toml"),
            "[[mgr.prepend_keymap]]\non = \"e\"\nrun = \"open\"\n",
        )
        .unwrap();

        let yazi_cfg = YaziConfig::load_from_dir(yazi_dir.path());
        let glaza_cfg = GlazaConfig::load_from_dir(glaza_dir.path());
        let mut store = KeymapStore::load(&yazi_cfg, &glaza_cfg);
        assert_eq!(store.match_step(&["e".into()]).action, Some(ActionId::OpenSelected));
        assert!(!glaza_dir.path().join("keymap.toml").exists());

        // Add GUI action binding & unbind an inherited Yazi key via Glaza overlay.
        store.add_binding(ActionId::Undo, "Alt+z");
        store.remove_binding(ActionId::OpenSelected, "e");
        assert!(glaza_dir.path().join("keymap.toml").is_file());
        assert_eq!(store.match_step(&["Alt+z".into()]).action, Some(ActionId::Undo));
        assert_eq!(store.binding_origin(ActionId::Undo, "Alt+z"), BindingOrigin::Glaza);
        assert_eq!(store.match_step(&["e".into()]).action, None);

        // Reloading from disk preserves both Yazi base and Glaza TOML overlay.
        let reloaded_glaza = GlazaConfig::load_from_dir(glaza_dir.path());
        let store_reloaded = KeymapStore::load(&yazi_cfg, &reloaded_glaza);
        assert_eq!(store_reloaded.match_step(&["Alt+z".into()]).action, Some(ActionId::Undo));
        assert_eq!(store_reloaded.match_step(&["e".into()]).action, None);

        // Resetting all removes the Glaza keymap.toml overlay and restores Yazi's binding.
        store.reset_all();
        assert!(!glaza_dir.path().join("keymap.toml").exists());
        assert_eq!(store.match_step(&["e".into()]).action, Some(ActionId::OpenSelected));
    }

    #[test]
    fn popular_plugin_keymaps_and_glaza_lua_commands_resolve_cleanly() {
        let rules = KeymapMgrSection {
            keymap: None,
            prepend_keymap: vec![
                YaziKeyRule {
                    on: vec!["l".into()],
                    run: vec!["plugin smart-enter".into()],
                    desc: Some("Enter dir or open file".into()),
                    for_os: None,
                },
                YaziKeyRule {
                    on: vec!["R".into()],
                    run: vec!["plugin restore".into()],
                    desc: Some("Restore last trashed file".into()),
                    for_os: None,
                },
                YaziKeyRule {
                    on: vec!["f".into()],
                    run: vec!["plugin smart-filter".into()],
                    desc: Some("Smart filter".into()),
                    for_os: None,
                },
                YaziKeyRule {
                    on: vec!["c".into(), "m".into()],
                    run: vec!["plugin chmod".into()],
                    desc: Some("Chmod selected files".into()),
                    for_os: None,
                },
                YaziKeyRule {
                    on: vec!["g".into(), "i".into()],
                    run: vec!["plugin vcs-files".into()],
                    desc: Some("Show Git modified files".into()),
                    for_os: None,
                },
                YaziKeyRule {
                    on: vec!["G".into(), "b".into()],
                    run: vec!["glaza:lua toggle_git_badges".into()],
                    desc: Some("Toggle Lua git badges".into()),
                    for_os: None,
                },
            ],
            append_keymap: Vec::new(),
        };

        for mode in [KeymapMode::YaziPlus, KeymapMode::StrictYazi] {
            let store = test_store(mode, rules.clone());
            assert_eq!(
                store.match_step(&["l".into()]).custom_runs,
                Some(vec!["plugin smart-enter".into()])
            );
            assert_eq!(
                store.match_step(&["R".into()]).custom_runs,
                Some(vec!["plugin restore".into()])
            );
            assert_eq!(
                store.match_step(&["f".into()]).custom_runs,
                Some(vec!["plugin smart-filter".into()])
            );
            assert_eq!(
                store.match_step(&["c".into(), "m".into()]).custom_runs,
                Some(vec!["plugin chmod".into()])
            );
            assert_eq!(
                store.match_step(&["g".into(), "i".into()]).custom_runs,
                Some(vec!["plugin vcs-files".into()])
            );
            assert!(store.match_step(&["G".into()]).has_prefix);
            assert_eq!(
                store.match_step(&["G".into(), "b".into()]).custom_runs,
                Some(vec!["glaza:lua toggle_git_badges".into()])
            );
            assert!(store
                .candidates_for_prefix(&["G".into()])
                .iter()
                .any(|c| c.key == "b" && c.desc == "Toggle Lua git badges"));
        }
    }

    #[test]
    fn quick_look_variants_and_unbind_preserved_after_manual_rule_removal() {
        let dir_tag = format!("ql-test-{}", std::process::id());
        let yazi_dir = std::env::temp_dir().join(format!("{dir_tag}-yazi"));
        let glaza_dir = std::env::temp_dir().join(format!("{dir_tag}-glaza"));
        let _ = std::fs::remove_dir_all(&yazi_dir);
        let _ = std::fs::remove_dir_all(&glaza_dir);
        std::fs::create_dir_all(&yazi_dir).unwrap();
        std::fs::create_dir_all(&glaza_dir).unwrap();

        std::fs::write(
            yazi_dir.join("keymap.toml"),
            "[[mgr.prepend_keymap]]\non = \"F2\"\nrun = \"plugin custom-yazi\"\ndesc = \"Yazi custom\"\n",
        )
        .unwrap();

        let yazi_cfg = YaziConfig::load_from_dir(&yazi_dir);
        let glaza_cfg = GlazaConfig::load_from_dir(&glaza_dir);
        let mut store = KeymapStore::load(&yazi_cfg, &glaza_cfg);

        // 1. Binding built-in Quick Look writes `glaza:quick_look`, NOT `qlmanage`.
        store.add_binding(ActionId::QuickLook, "Alt+Space");
        let saved_toml = std::fs::read_to_string(glaza_dir.join("keymap.toml")).unwrap();
        assert!(saved_toml.contains("glaza:quick_look"));
        assert!(!saved_toml.contains("qlmanage"));
        assert_eq!(
            store.match_step(&["Alt+Space".into()]).action,
            Some(ActionId::QuickLook)
        );

        // 2. Adding system Quick Look via custom rule coexists cleanly under custom bindings.
        store.add_custom_binding(
            "Cmd+Shift+Space",
            "shell -- qlmanage -p %h",
            Some("System Quick Look"),
        );
        assert_eq!(
            store.match_step(&["Cmd+Shift+Space".into()]).custom_runs,
            Some(vec!["shell -- qlmanage -p %h".into()])
        );
        assert_eq!(
            store.match_step(&["Alt+Space".into()]).action,
            Some(ActionId::QuickLook)
        );

        // 3. Unbind Space -> bind Space to Quick Look -> manually delete Quick Look rule -> Space stays unbound!
        store.remove_binding(ActionId::SelectToggle, "Space");
        assert_eq!(store.match_step(&["Space".into()]).action, None);

        store.add_binding(ActionId::QuickLook, "Space");
        assert_eq!(
            store.match_step(&["Space".into()]).action,
            Some(ActionId::QuickLook)
        );

        // Simulate user manually removing ONLY the Quick Look block from ~/.config/glaza/keymap.toml.
        let before_manual = std::fs::read_to_string(glaza_dir.join("keymap.toml")).unwrap();
        assert!(before_manual.contains("run  = \"noop\""));
        assert!(before_manual.contains("run  = \"glaza:quick_look\""));
        let stripped = before_manual
            .split("\n\n")
            .filter(|blk| !blk.contains("run  = \"glaza:quick_look\"") || !blk.contains("\"<Space>\""))
            .collect::<Vec<_>>()
            .join("\n\n");
        std::fs::write(glaza_dir.join("keymap.toml"), format!("{stripped}\n")).unwrap();

        let reloaded_glaza = GlazaConfig::load_from_dir(&glaza_dir);
        let mut reloaded_store = KeymapStore::load(&yazi_cfg, &reloaded_glaza);
        assert_eq!(
            reloaded_store.match_step(&["Space".into()]).action,
            None,
            "Space must stay unbound instead of snapping back to SelectToggle"
        );
        assert_eq!(
            reloaded_store.match_step(&["Space".into()]).custom_runs,
            None
        );

        // 4. Unbinding Space then binding custom `shell -- qlmanage -p %h` then removing custom keeps Space unbound!
        reloaded_store.add_custom_binding("Space", "shell -- qlmanage -p %h", Some("Sys QL"));
        assert_eq!(
            reloaded_store.match_step(&["Space".into()]).custom_runs,
            Some(vec!["shell -- qlmanage -p %h".into()])
        );
        reloaded_store.remove_custom_binding("Space");
        assert_eq!(reloaded_store.match_step(&["Space".into()]).action, None);

        // 5. Removing a Yazi custom rule writes `noop` without modifying Yazi's keymap.toml.
        reloaded_store.remove_custom_binding("F2");
        assert_eq!(
            reloaded_store.match_step(&["F2".into()]).custom_runs,
            None
        );

        // 6. Resetting SelectToggle restores Space -> SelectToggle cleanly.
        reloaded_store.reset_action(ActionId::SelectToggle);
        assert_eq!(
            reloaded_store.match_step(&["Space".into()]).action,
            Some(ActionId::SelectToggle)
        );

        let _ = std::fs::remove_dir_all(&yazi_dir);
        let _ = std::fs::remove_dir_all(&glaza_dir);
    }

    #[test]
    fn yazi_standard_mgr_keymap_parity_roundtrip() {
        use crate::{canonical_run_for_action, map_yazi_run_to_action};

        // Canonical Yazi `[mgr]` default keymap table: (Yazi on, Glaza combo, Yazi run, ActionId).
        let cases: &[(&[&str], &[&str], &str, ActionId)] = &[
            (&["j"], &["j"], "arrow 1", ActionId::CursorDown),
            (&["<Down>"], &["ArrowDown"], "arrow 1", ActionId::CursorDown),
            (&["k"], &["k"], "arrow -1", ActionId::CursorUp),
            (&["<Up>"], &["ArrowUp"], "arrow -1", ActionId::CursorUp),
            (&["<C-u>"], &["Ctrl+u"], "arrow -50%", ActionId::HalfPageUp),
            (&["<C-d>"], &["Ctrl+d"], "arrow 50%", ActionId::HalfPageDown),
            (&["h"], &["h"], "leave", ActionId::Leave),
            (&["<Left>"], &["ArrowLeft"], "leave", ActionId::Leave),
            (&["l"], &["l"], "enter", ActionId::EnterOrOpen),
            (&["<Right>"], &["ArrowRight"], "enter", ActionId::EnterOrOpen),
            (&["O"], &["O"], "open --interactive", ActionId::OpenInteractive),
            (&["g", "g"], &["g", "g"], "arrow top", ActionId::Top),
            (&["G"], &["G"], "arrow bot", ActionId::Bottom),
            (&["H"], &["H"], "back", ActionId::HistoryBack),
            (&["L"], &["L"], "forward", ActionId::HistoryForward),
            (&["~"], &["~"], "cd ~", ActionId::GoHome),
            (&["g", "h"], &["g", "h"], "cd ~", ActionId::GoHome),
            (&["g", "c"], &["g", "c"], "cd ~/.config", ActionId::GoConfig),
            (&["g", "d"], &["g", "d"], "cd ~/Downloads", ActionId::GoDownloads),
            (&["g", "/"], &["g", "/"], "cd /", ActionId::GoRoot),
            (&["g", "<Space>"], &["g", "Space"], "cd --interactive", ActionId::EditPath),
            (&["J"], &["J"], "seek 5", ActionId::PreviewDown),
            (&["K"], &["K"], "seek -5", ActionId::PreviewUp),
            (&["<Space>"], &["Space"], "toggle", ActionId::SelectToggle),
            (&["v"], &["v"], "visual_mode", ActionId::VisualMode),
            (&["V"], &["V"], "visual_mode --unset", ActionId::DeselectAll),
            (&["<C-a>"], &["Ctrl+a"], "toggle_all --state=on", ActionId::SelectAll),
            (&["<C-r>"], &["Ctrl+r"], "toggle_all", ActionId::SelectInvert),
            (&["y"], &["y"], "yank", ActionId::Yank),
            (&["x"], &["x"], "yank --cut", ActionId::Cut),
            (&["Y"], &["Y"], "unyank", ActionId::Unyank),
            (&["p"], &["p"], "paste", ActionId::Paste),
            (&["P"], &["P"], "paste --force", ActionId::PasteForce),
            (&["a"], &["a"], "create", ActionId::Create),
            (&["r"], &["r"], "rename --cursor=before_ext", ActionId::Rename),
            (&["d"], &["d"], "remove --force", ActionId::Trash),
            (&["D"], &["D"], "remove --permanently", ActionId::DeletePermanent),
            (&["c", "c"], &["c", "c"], "copy path", ActionId::CopyPath),
            (&["c", "d"], &["c", "d"], "copy dirname", ActionId::CopyDir),
            (&["c", "f"], &["c", "f"], "copy filename", ActionId::CopyName),
            (&["c", "n"], &["c", "n"], "copy name_without_ext", ActionId::CopyNameNoExt),
            (&["."], &["."], "hidden toggle", ActionId::ToggleHidden),
            (&["/"], &["/"], "find --smart", ActionId::FindNext),
            (&["?"], &["?"], "find --previous --smart", ActionId::FindPrev),
            (&["n"], &["n"], "find_arrow", ActionId::FindNextMatch),
            (&["N"], &["N"], "find_arrow --previous", ActionId::FindPrevMatch),
            (&["f"], &["f"], "filter --smart", ActionId::Filter),
            (&["s"], &["s"], "search --via=fd", ActionId::Search),
            (&["S"], &["S"], "search --via=rg", ActionId::SearchContent),
            (&["z"], &["z"], "plugin zoxide", ActionId::Zoxide),
            (&["Z"], &["Z"], "plugin fzf", ActionId::Fzf),
            (&[",", "m"], &[",", "m"], "sort mtime --reverse=no", ActionId::SortMtime),
            (&[",", "M"], &[",", "M"], "sort mtime --reverse", ActionId::SortMtimeRev),
            (&[",", "b"], &[",", "b"], "sort btime --reverse=no", ActionId::SortBtime),
            (&[",", "B"], &[",", "B"], "sort btime --reverse", ActionId::SortBtimeRev),
            (&[",", "e"], &[",", "e"], "sort extension --reverse=no", ActionId::SortExt),
            (&[",", "E"], &[",", "E"], "sort extension --reverse", ActionId::SortExtRev),
            (&[",", "a"], &[",", "a"], "sort alphabetical --reverse=no", ActionId::SortAlpha),
            (&[",", "A"], &[",", "A"], "sort alphabetical --reverse", ActionId::SortAlphaRev),
            (&[",", "n"], &[",", "n"], "sort natural --reverse=no", ActionId::SortNatural),
            (&[",", "N"], &[",", "N"], "sort natural --reverse", ActionId::SortNaturalRev),
            (&[",", "s"], &[",", "s"], "sort size --reverse=no", ActionId::SortSize),
            (&[",", "S"], &[",", "S"], "sort size --reverse", ActionId::SortSizeRev),
            (&["m", "s"], &["m", "s"], "linemode size", ActionId::LinemodeSize),
            (&["m", "p"], &["m", "p"], "linemode permissions", ActionId::LinemodePerms),
            (&["m", "b"], &["m", "b"], "linemode btime", ActionId::LinemodeBtime),
            (&["m", "m"], &["m", "m"], "linemode mtime", ActionId::LinemodeMtime),
            (&["m", "o"], &["m", "o"], "linemode owner", ActionId::LinemodeOwner),
            (&["m", "n"], &["m", "n"], "linemode none", ActionId::LinemodeNone),
            (&["R"], &["R"], "refresh", ActionId::Refresh),
            (&[";"], &[";"], "shell --interactive", ActionId::ShellBg),
            (&[":"], &[":"], "shell --block --interactive", ActionId::ShellInteractive),
            (&["t"], &["t"], "tab_create --current", ActionId::TabNew),
            (&["<C-c>"], &["Ctrl+c"], "close", ActionId::TabClose),
            (&["["], &["["], "tab_switch -1 --relative", ActionId::TabPrev),
            (&["]"], &["]"], "tab_switch 1 --relative", ActionId::TabNext),
            (&["<Tab>"], &["Tab"], "spot", ActionId::Spot),
            (&["w"], &["w"], "tasks:show", ActionId::TasksShow),
            (&["<Esc>"], &["Escape"], "escape", ActionId::Escape),
            (&["<F1>"], &["F1"], "help", ActionId::Help),
            (&["q"], &["q"], "quit", ActionId::Quit),
            (&["Q"], &["Q"], "quit --no-cwd-file", ActionId::QuitNoCwd),
        ];

        // 1. Both StrictYazi and YaziPlus match every standard Yazi hotkey directly.
        for mode in [KeymapMode::StrictYazi, KeymapMode::YaziPlus] {
            let store = test_store(mode, KeymapMgrSection::default());
            for &(yazi_on, glaza_seq, yazi_run, expected_id) in cases {
                let seq: Vec<String> = glaza_seq.iter().map(|s| (*s).to_owned()).collect();
                if seq.len() == 2 {
                    assert!(
                        store.match_step(&seq[..1]).has_prefix,
                        "mode={mode:?} missing prefix for {yazi_on:?}"
                    );
                }
                let matched = store.match_step(&seq);
                assert!(
                    matched.action == Some(expected_id)
                        || (expected_id == ActionId::EnterOrOpen
                            && matched.action == Some(ActionId::EnterDir))
                        || (expected_id == ActionId::GoHome
                            && matched.action == Some(ActionId::GoHome)),
                    "mode={mode:?} combo={glaza_seq:?} expected {expected_id:?}, got {:?}",
                    matched.action
                );

                // 2. Yazi `run` string maps cleanly to an ActionId in the same family, and canonical run round-trips.
                let parsed = map_yazi_run_to_action(&[yazi_run.to_owned()]);
                assert!(
                    parsed == Some(expected_id)
                        || (expected_id == ActionId::EnterOrOpen
                            && parsed == Some(ActionId::EnterDir)),
                    "yazi_run '{yazi_run}' failed to parse cleanly"
                );
                let canon = canonical_run_for_action(expected_id);
                let canon_id = map_yazi_run_to_action(&[canon.to_owned()]);
                assert!(
                    canon_id == Some(expected_id)
                        || (expected_id == ActionId::EnterOrOpen
                            && canon_id == Some(ActionId::EnterDir)),
                    "canonical run '{canon}' for {expected_id:?} failed roundtrip (got {canon_id:?})"
                );
            }
        }

        // 3. Explicit Yazi `[mgr.keymap]` rule list (literal Yazi keymap syntax) imports cleanly.
        let imported_rules = KeymapMgrSection {
            keymap: Some(
                cases
                    .iter()
                    .map(|&(yazi_on, _, yazi_run, _)| YaziKeyRule {
                        on: yazi_on.iter().map(|s| (*s).to_owned()).collect(),
                        run: vec![yazi_run.to_owned()],
                        desc: None,
                        for_os: None,
                    })
                    .collect(),
            ),
            prepend_keymap: Vec::new(),
            append_keymap: Vec::new(),
        };
        let imported_store = test_store(KeymapMode::StrictYazi, imported_rules);
        for &(_, glaza_seq, _, expected_id) in cases {
            let seq: Vec<String> = glaza_seq.iter().map(|s| (*s).to_owned()).collect();
            let got = imported_store.match_step(&seq).action;
            assert!(
                got == Some(expected_id)
                    || (expected_id == ActionId::EnterOrOpen && got == Some(ActionId::EnterDir)),
                "imported Yazi keymap failed for {glaza_seq:?}: got {got:?}"
            );
        }
    }
}
