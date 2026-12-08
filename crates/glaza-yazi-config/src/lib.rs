//! Loader, types, keybinding parser, and command expander for Yazi configuration files.

pub mod bundled;
pub mod expand;
pub mod key_parser;
pub mod loader;
pub mod plugins;
pub mod toolbar;
pub mod types;

pub use bundled::{
    BundledInstallReport, BundledPlugin, discover_bundled_plugin_roots, discover_bundled_plugins,
    discover_bundled_plugins_from_dirs, find_bundled_plugin, install_all_bundled_plugins,
    install_bundled_plugin, install_bundled_plugin_to, install_plugin_from_source_to,
    is_bundled_plugin_installed_in,
};

pub use expand::expand_yazi_command;
pub use key_parser::{parse_yazi_key_token, parse_yazi_on};
pub use loader::{
    discover_glaza_config_dir, discover_yazi_config_dir, escape_toml_str, format_keymap_toml,
    glob_match, save_keymap_mgr_toml, upsert_toml_key, validate_toml_str,
};
pub use plugins::{
    GlazaPluginsConfig, InstalledPlugin, NativeTrashBackend, PluginConfig, PluginRule,
    YaziPackageDep, discover_installed_plugins, load_package_toml, parse_yazi_shell_run,
    split_command_args,
};
pub use toolbar::{
    TOOLBAR_ITEM_CATALOG, ToolbarConfig, ToolbarItemDef, ToolbarItemId, ToolbarStyle,
    compact_icon_preset, default_toolbar_items,
};
pub use types::{
    GlazaConfig, GlazaKeymapConfig, GlazaUiConfig, KeymapMgrSection, KeymapMode, MgrConfig,
    MgrOverlayConfig, OpenRule, OpenerRule, PreviewConfig, PreviewOverlayConfig,
    SUPPORTED_SORT_KEYS, YaziConfig, YaziKeyRule,
};

#[cfg(test)]
mod tests {
    use super::{YaziConfig, expand_yazi_command, parse_yazi_on};
    use std::fs;

    #[test]
    fn parses_user_yazi_and_keymap_toml() {
        let dir = tempfile::tempdir().unwrap();
        fs::write(
            dir.path().join("yazi.toml"),
            r#"
[mgr]
ratio = [3, 3, 10]
sort_by = "mtime"
sort_sensitive = true
sort_reverse = true
sort_dir_first = false
sort_translit = true
linemode = "mtime"
show_hidden = true

[preview]
max_width = 2000
max_height = 2400

[opener]
edit = [
  { run = "${EDITOR:-vim} %s", desc = "edit", for = "unix", block = true },
]
"#,
        )
        .unwrap();

        fs::write(
            dir.path().join("keymap.toml"),
            r#"
[mgr]
prepend_keymap = [
  { on = "e", run = "open", desc = "Edit or open" },
  { on = "<Enter>", run = "enter", desc = "Enter dir" },
  { on = ["g", "<Space>"], run = "cd --interactive" },
  { on = "<C-u>", run = "arrow -50%" },
]
"#,
        )
        .unwrap();

        let cfg = YaziConfig::load_from_dir(dir.path());
        assert_eq!(cfg.mgr.ratio, [3, 3, 10]);
        assert_eq!(cfg.mgr.sort_by, "mtime");
        assert!(cfg.mgr.sort_sensitive);
        assert!(cfg.mgr.sort_reverse);
        assert!(!cfg.mgr.sort_dir_first);
        assert!(cfg.mgr.sort_translit);
        assert_eq!(cfg.mgr.linemode, "mtime");
        assert!(cfg.mgr.show_hidden);
        assert_eq!(cfg.preview.max_width, 2000);
        assert_eq!(cfg.preview.max_height, 2400);

        let runtime = cfg.to_runtime_yazi_toml();
        assert!(runtime.contains("sort_by = \"mtime\""));
        assert!(runtime.contains("sort_sensitive = true"));
        assert!(runtime.contains("sort_translit = true"));

        assert_eq!(cfg.keymap_mgr.prepend_keymap.len(), 4);
        assert_eq!(parse_yazi_on(&cfg.keymap_mgr.prepend_keymap[0].on).as_deref(), Some("e"));
        assert_eq!(parse_yazi_on(&cfg.keymap_mgr.prepend_keymap[1].on).as_deref(), Some("Enter"));
        assert_eq!(parse_yazi_on(&cfg.keymap_mgr.prepend_keymap[2].on).as_deref(), Some("g Space"));
        assert_eq!(parse_yazi_on(&cfg.keymap_mgr.prepend_keymap[3].on).as_deref(), Some("Ctrl+u"));

        let expanded = expand_yazi_command("open -a TextEdit %h", Some("/tmp/a 'b'.txt"), &[], "/tmp");
        assert_eq!(expanded, "open -a TextEdit '/tmp/a '\"'\"'b'\"'\"'.txt'");
    }

    #[test]
    fn loads_and_layers_glaza_toml_without_creating_files() {
        use super::{GlazaConfig, KeymapMode, YaziKeyRule};

        let yazi_dir = tempfile::tempdir().unwrap();
        let glaza_dir = tempfile::tempdir().unwrap();

        fs::write(
            yazi_dir.path().join("yazi.toml"),
            "[mgr]\nshow_hidden = false\nsort_by = \"natural\"\nratio = [1, 3, 4]\n",
        )
        .unwrap();

        let yazi_cfg = YaziConfig::load_from_dir(yazi_dir.path());
        // Loading from an empty glaza_dir must not create any files.
        let empty_glaza = GlazaConfig::load_from_dir(glaza_dir.path());
        assert!(!glaza_dir.path().join("config.toml").exists());
        assert!(!glaza_dir.path().join("keymap.toml").exists());
        assert!(empty_glaza.is_config_empty());

        let mut glaza = empty_glaza;
        glaza.ui.theme = Some("yazi-auto".to_owned());
        glaza.keymap.mode = KeymapMode::StrictYazi;
        glaza.mgr.show_hidden = Some(true);
        glaza
            .tools
            .insert("ffmpeg".to_owned(), "/custom/ffmpeg".to_owned());
        glaza.save_config_toml();
        assert!(glaza_dir.path().join("config.toml").is_file());

        let reloaded = GlazaConfig::load_from_dir(glaza_dir.path());
        assert_eq!(reloaded.ui.theme.as_deref(), Some("yazi-auto"));
        assert_eq!(reloaded.keymap.mode, KeymapMode::StrictYazi);
        assert_eq!(reloaded.mgr.show_hidden, Some(true));
        assert_eq!(
            reloaded.tools.get("ffmpeg").map(String::as_str),
            Some("/custom/ffmpeg")
        );

        let merged = yazi_cfg.merged_with_glaza(&reloaded);
        assert!(merged.mgr.show_hidden);
        assert_eq!(merged.mgr.sort_by, "natural");
        assert_eq!(merged.mgr.ratio, [1, 3, 4]);

        let mut glaza_km = reloaded;
        glaza_km.keymap_mgr.prepend_keymap.push(YaziKeyRule {
            on: vec!["g".into(), "<Space>".into()],
            run: vec!["cd --interactive".into()],
            desc: Some("Edit path".into()),
            for_os: None,
        });
        glaza_km.save_keymap_toml();
        assert!(glaza_dir.path().join("keymap.toml").is_file());

        let km_reloaded = GlazaConfig::load_from_dir(glaza_dir.path());
        assert_eq!(km_reloaded.keymap_mgr.prepend_keymap.len(), 1);
        assert_eq!(
            km_reloaded.keymap_mgr.prepend_keymap[0].on,
            vec!["g".to_owned(), "<Space>".to_owned()]
        );
    }

    #[test]
    fn discovers_yazi_plugins_packages_and_pipeline_rules() {
        use super::{GlazaConfig, split_command_args};
        use std::path::Path;

        let yazi_dir = tempfile::tempdir().unwrap();
        fs::write(
            yazi_dir.path().join("yazi.toml"),
            r#"
[plugin]
prepend_fetchers = [
  { id = "git", url = "*", run = "git" },
]
prepend_previewers = [
  { url = "*.md", run = "glow" },
  { url = "*.csv", run = "duckdb --limit=50" },
]
prepend_spotters = [
  { url = "*.mp3", run = "exifaudio" },
]
"#,
        )
        .unwrap();
        fs::write(
            yazi_dir.path().join("package.toml"),
            r#"
[[plugin.deps]]
use = "yazi-rs/plugins:git"
rev = "abc1234"
"#,
        )
        .unwrap();
        fs::write(yazi_dir.path().join("init.lua"), "require('git'):setup()\n").unwrap();

        let plugins = yazi_dir.path().join("plugins");
        fs::create_dir_all(plugins.join("git.yazi")).unwrap();
        fs::write(
            plugins.join("git.yazi/main.lua"),
            "--- @since 25.5.31\n-- Git status fetcher\nlocal M = {}\nfunction M:fetch() end\nfunction M:setup() end\nreturn M\n",
        )
        .unwrap();
        fs::create_dir_all(plugins.join("glow.yazi")).unwrap();
        fs::write(
            plugins.join("glow.yazi/main.lua"),
            "-- Markdown previewer\nlocal M = {}\nfunction M:peek(job) end\nfunction M:seek(job) end\nreturn M\n",
        )
        .unwrap();
        fs::create_dir_all(plugins.join("exifaudio.yazi")).unwrap();
        fs::write(
            plugins.join("exifaudio.yazi/main.lua"),
            "local M = {}\nfunction M:spot(job) end\nreturn M\n",
        )
        .unwrap();
        fs::create_dir_all(plugins.join("smart-enter.yazi")).unwrap();
        fs::write(
            plugins.join("smart-enter.yazi/main.lua"),
            "return { entry = function() end }\n",
        )
        .unwrap();

        let yazi_cfg = YaziConfig::load_from_dir(yazi_dir.path());
        assert!(yazi_cfg.has_init_lua);
        assert_eq!(yazi_cfg.plugin_deps.len(), 1);
        assert_eq!(yazi_cfg.installed_plugins.len(), 4);

        let git_plug = yazi_cfg.installed_plugin("git").unwrap();
        assert_eq!(git_plug.package_use.as_deref(), Some("yazi-rs/plugins:git"));
        assert!(git_plug.has_fetch);
        assert!(git_plug.has_setup);
        assert_eq!(git_plug.summary.as_deref(), Some("Git status fetcher"));

        let se_plug = yazi_cfg.installed_plugin("smart-enter").unwrap();
        assert!(se_plug.has_entry);

        // Builtin-only rules without installed .yazi plugin should not trigger bridge; installed ones do.
        assert_eq!(
            yazi_cfg
                .matching_previewer_for(Path::new("/tmp/README.md"), false, Some("text/markdown"))
                .map(|r| r.plugin_name()),
            Some("glow")
        );
        assert!(
            yazi_cfg
                .matching_previewer_for(Path::new("/tmp/data.csv"), false, Some("text/csv"))
                .is_none()
        );
        assert_eq!(
            yazi_cfg
                .matching_spotter_for(Path::new("/tmp/song.mp3"), false, Some("audio/mpeg"))
                .map(|r| r.plugin_name()),
            Some("exifaudio")
        );

        let runtime_toml = yazi_cfg.to_runtime_yazi_toml();
        assert!(runtime_toml.contains("prepend_fetchers"));
        assert!(runtime_toml.contains("run = \"git\""));

        let mut glaza_cfg = GlazaConfig::default();
        glaza_cfg.plugins.disabled.push("git".to_owned());
        glaza_cfg.plugins.disabled.push("glow".to_owned());
        let merged = yazi_cfg.merged_with_glaza(&glaza_cfg);
        assert!(!merged.is_plugin_enabled("git"));
        assert!(!merged.to_runtime_yazi_toml().contains("run = \"git\""));
        assert!(
            merged
                .matching_previewer_for(Path::new("/tmp/README.md"), false, Some("text/markdown"))
                .is_none()
        );

        assert_eq!(
            split_command_args(r#"plugin my-plug -- "hello world" --flag='a b'"#),
            vec!["plugin", "my-plug", "--", "hello world", "--flag=a b"]
        );
    }

    #[test]
    fn upserts_yazi_toml_keys_preserving_comments_and_other_sections() {
        use super::{upsert_toml_key, validate_toml_str};

        let orig = "# User Yazi config\n[mgr]\n# Keep hidden off initially\nshow_hidden = false\nratio = [1, 3, 4]\n\n[plugin]\nprepend_fetchers = [{ id = \"git\", url = \"*\", run = \"git\" }]\n";
        let updated = upsert_toml_key(orig, "mgr", "show_hidden", "true");
        let updated = upsert_toml_key(&updated, "mgr", "scrolloff", "8");
        let updated = upsert_toml_key(&updated, "preview", "tab_size", "4");

        assert!(validate_toml_str(&updated).is_ok());
        assert!(updated.contains("# User Yazi config"));
        assert!(updated.contains("# Keep hidden off initially"));
        assert!(updated.contains("show_hidden = true"));
        assert!(updated.contains("scrolloff = 8"));
        assert!(updated.contains("prepend_fetchers"));
        assert!(updated.contains("[preview]\ntab_size = 4"));

        let dir = tempfile::tempdir().unwrap();
        fs::write(dir.path().join("yazi.toml"), &updated).unwrap();
        let loaded = YaziConfig::load_from_dir(dir.path());
        assert!(loaded.mgr.show_hidden);
        assert_eq!(loaded.mgr.scrolloff, 8);
        assert_eq!(loaded.preview.tab_size, 4);
        assert_eq!(loaded.plugin.fetchers.len(), 1);
    }

    #[test]
    fn parses_legacy_manager_exec_and_shell_flags() {
        use super::parse_yazi_shell_run;

        let dir = tempfile::tempdir().unwrap();
        fs::write(
            dir.path().join("keymap.toml"),
            "[[manager.prepend_keymap]]\non = [\"R\"]\nexec = \"shell 'echo hi' --block --confirm\"\ndesc = \"Test\"\n",
        )
        .unwrap();
        let cfg = YaziConfig::load_from_dir(dir.path());
        assert_eq!(cfg.keymap_mgr.prepend_keymap.len(), 1);
        assert_eq!(cfg.keymap_mgr.prepend_keymap[0].on, vec!["R".to_owned()]);
        assert_eq!(
            parse_yazi_shell_run(&cfg.keymap_mgr.prepend_keymap[0].run[0]),
            Some(("echo hi".to_owned(), true))
        );
        assert_eq!(
            parse_yazi_shell_run("shell --block -- ls -la"),
            Some(("ls -la".to_owned(), true))
        );
    }

    #[test]
    fn installs_bundled_restore_plugin_idempotently() {
        use super::{install_bundled_plugin_to, is_bundled_plugin_installed_in};

        let yazi_dir = tempfile::tempdir().unwrap();
        fs::write(
            yazi_dir.path().join("init.lua"),
            "-- existing user init\nlocal x = 1\n",
        )
        .unwrap();
        fs::write(
            yazi_dir.path().join("keymap.toml"),
            "[mgr]\nprepend_keymap = [\n  { on = \"e\", run = \"open\" },\n]\n",
        )
        .unwrap();

        assert!(!is_bundled_plugin_installed_in(yazi_dir.path(), "restore"));

        let r1 = install_bundled_plugin_to(yazi_dir.path(), "restore", true).unwrap();
        assert!(r1.updated_init_lua);
        assert!(r1.added_keymap);
        assert!(is_bundled_plugin_installed_in(yazi_dir.path(), "restore"));

        let init_after = fs::read_to_string(yazi_dir.path().join("init.lua")).unwrap();
        assert!(init_after.contains("-- existing user init"));
        assert!(init_after.contains("-- >>> glaza:restore >>>"));
        assert!(init_after.contains("trash_log.tsv"));

        let cfg = YaziConfig::load_from_dir(yazi_dir.path());
        assert!(cfg.installed_plugin("restore").is_some_and(|p| p.has_entry));
        assert!(cfg
            .keymap_mgr
            .prepend_keymap
            .iter()
            .any(|k| k.on == vec!["R"] && k.run == vec!["plugin restore"]));

        // Second install is idempotent and does not duplicate init.lua hook or keymap rule.
        let r2 = install_bundled_plugin_to(yazi_dir.path(), "restore", true).unwrap();
        assert!(!r2.updated_init_lua);
        assert!(!r2.added_keymap);
        assert_eq!(
            fs::read_to_string(yazi_dir.path().join("init.lua")).unwrap(),
            init_after
        );
    }

    #[test]
    fn discovers_and_installs_native_trash_plugin_and_backend_config() {
        use super::{
            GlazaConfig, NativeTrashBackend, find_bundled_plugin, install_bundled_plugin_to,
            is_bundled_plugin_installed_in,
        };

        let plug = find_bundled_plugin("native-trash").expect("native-trash bundled plugin");
        assert_eq!(plug.default_key_on.as_deref(), Some("d"));
        assert_eq!(plug.default_key_run, "plugin native-trash");

        let yazi_dir = tempfile::tempdir().unwrap();
        let rep = install_bundled_plugin_to(yazi_dir.path(), "native-trash", true).unwrap();
        assert!(rep.added_keymap);
        assert!(is_bundled_plugin_installed_in(yazi_dir.path(), "native-trash"));

        let cfg = YaziConfig::load_from_dir(yazi_dir.path());
        assert!(cfg.installed_plugin("native-trash").is_some_and(|p| p.has_entry));
        assert!(cfg
            .keymap_mgr
            .prepend_keymap
            .iter()
            .any(|k| k.on == vec!["d"] && k.run == vec!["plugin native-trash"]));

        let glaza_dir = tempfile::tempdir().unwrap();
        let mut g = GlazaConfig::load_from_dir(glaza_dir.path());
        assert_eq!(g.plugins.native_trash, NativeTrashBackend::Off);
        g.plugins.native_trash = NativeTrashBackend::Finder;
        g.save_config_toml();

        let reloaded = GlazaConfig::load_from_dir(glaza_dir.path());
        assert_eq!(reloaded.plugins.native_trash, NativeTrashBackend::Finder);
        assert_eq!(
            reloaded.plugins.native_trash.plugin_args(),
            vec!["--", "--backend=finder"]
        );
    }

    #[test]
    fn discovers_and_installs_arbitrary_plugin_from_disk_without_hardcoding() {
        use super::{
            discover_bundled_plugins_from_dirs, install_plugin_from_source_to,
            is_bundled_plugin_installed_in,
        };

        let plugin_root = tempfile::tempdir().unwrap();
        let custom_dir = plugin_root.path().join("git-badges.yazi");
        fs::create_dir_all(custom_dir.join("sub")).unwrap();
        fs::write(custom_dir.join("main.lua"), "return { entry = function() end }\n").unwrap();
        fs::write(custom_dir.join("sub/helper.lua"), "return {}\n").unwrap();
        fs::write(
            custom_dir.join("init_snippet.lua"),
            "if glaza then glaza.set_status('git', 'clean', 'ok') end\n",
        )
        .unwrap();
        fs::write(
            custom_dir.join("glaza.toml"),
            "description = \"Git status badges\"\ndefault_key_on = \"G\"\ndefault_key_run = \"plugin git-badges\"\n",
        )
        .unwrap();

        let discovered = discover_bundled_plugins_from_dirs(&[plugin_root.path().to_path_buf()]);
        assert_eq!(discovered.len(), 1);
        let plug = &discovered[0];
        assert_eq!(plug.name, "git-badges");
        assert_eq!(plug.description, "Git status badges");
        assert_eq!(plug.default_key_on.as_deref(), Some("G"));

        let yazi_dir = tempfile::tempdir().unwrap();
        let report = install_plugin_from_source_to(yazi_dir.path(), plug, true).unwrap();
        assert!(report.updated_init_lua);
        assert!(report.added_keymap);
        assert!(is_bundled_plugin_installed_in(yazi_dir.path(), "git-badges"));
        assert!(
            yazi_dir
                .path()
                .join("plugins/git-badges.yazi/sub/helper.lua")
                .is_file()
        );
        // Glaza manifest and init_snippet should not pollute target plugin dir.
        assert!(
            !yazi_dir
                .path()
                .join("plugins/git-badges.yazi/glaza.toml")
                .exists()
        );
    }

    #[test]
    fn popular_plugin_configs_match_rules_and_split_piper_args() {
        use super::GlazaConfig;
        use std::path::Path;
        let yazi_dir = tempfile::tempdir().unwrap();
        let plugins = yazi_dir.path().join("plugins");
        for name in ["git", "eza-preview", "piper", "duckdb", "mediainfo"] {
            fs::create_dir_all(plugins.join(format!("{name}.yazi"))).unwrap();
            fs::write(
                plugins.join(format!("{name}.yazi/main.lua")),
                "local M = {}\nfunction M:peek() end\nfunction M:spot() end\nfunction M:fetch() end\nreturn M\n",
            )
            .unwrap();
        }

        fs::write(
            yazi_dir.path().join("yazi.toml"),
            r#"
[plugin]
prepend_fetchers = [
  { id = "git", url = "*", run = "git" },
]
prepend_previewers = [
  { url = "*/", run = "eza-preview" },
  { url = "*.md", run = 'piper -- CLICOLOR_FORCE=1 glow -s dark "$1"' },
  { url = "*.parquet", mime = "application/*", run = "duckdb" },
  { url = "*.only-linux", run = "duckdb", for = "linux" },
]
prepend_spotters = [
  { mime = "{audio,video}/*", run = "mediainfo" },
]
"#,
        )
        .unwrap();

        let cfg = YaziConfig::load_from_dir(yazi_dir.path());

        // eza-preview (`url = "*/"`): matches directories only, never regular files.
        let dir_rule = cfg
            .matching_previewer_for(Path::new("/tmp/project"), true, None)
            .unwrap();
        assert_eq!(dir_rule.plugin_name(), "eza-preview");
        assert!(cfg
            .matching_previewer_for(Path::new("/tmp/project"), false, Some("text/plain"))
            .is_none());

        // piper (`run = 'piper -- CLICOLOR_FORCE=1 glow -s dark "$1"'`): extracts quoted args.
        let piper_rule = cfg
            .matching_previewer_for(Path::new("/tmp/README.md"), false, Some("text/markdown"))
            .unwrap();
        assert_eq!(piper_rule.plugin_name(), "piper");
        assert_eq!(
            piper_rule.plugin_args(),
            vec!["CLICOLOR_FORCE=1", "glow", "-s", "dark", "$1"]
        );

        // duckdb: requires both url + mime when both specified, and respects `for = "linux"` on macOS.
        assert_eq!(
            cfg.matching_previewer_for(
                Path::new("/tmp/data.parquet"),
                false,
                Some("application/octet-stream")
            )
            .map(|r| r.plugin_name()),
            Some("duckdb")
        );
        assert!(cfg
            .matching_previewer_for(Path::new("/tmp/data.parquet"), false, Some("text/plain"))
            .is_none());
        #[cfg(target_os = "macos")]
        assert!(cfg
            .matching_previewer_for(Path::new("/tmp/a.only-linux"), false, None)
            .is_none());

        // mediainfo spotter brace glob `{audio,video}/*`.
        assert_eq!(
            cfg.matching_spotter_for(Path::new("/tmp/clip.mp4"), false, Some("video/mp4"))
                .map(|r| r.plugin_name()),
            Some("mediainfo")
        );

        // Toggling previewer bridge off preserves spotters; disabling plugins clears both.
        let mut no_preview = GlazaConfig::default();
        no_preview.plugins.run_previewers = false;
        let merged_no_prev = cfg.merged_with_glaza(&no_preview);
        assert!(merged_no_prev
            .matching_previewer_for(Path::new("/tmp/README.md"), false, Some("text/markdown"))
            .is_none());
        assert_eq!(
            merged_no_prev
                .matching_spotter_for(Path::new("/tmp/song.flac"), false, Some("audio/flac"))
                .map(|r| r.plugin_name()),
            Some("mediainfo")
        );
    }

    #[test]
    fn toolbar_config_roundtrips_toml_and_omits_when_default() {
        use super::{GlazaConfig, ToolbarConfig, ToolbarItemId, ToolbarStyle};
        let dir = tempfile::tempdir().unwrap();
        let mut cfg = GlazaConfig {
            config_dir: Some(dir.path().to_path_buf()),
            ..GlazaConfig::default()
        };
        assert!(cfg.is_config_empty());
        cfg.save_config_toml();
        assert!(!dir.path().join("config.toml").exists());

        cfg.toolbar.style = ToolbarStyle::IconsOnly;
        cfg.toolbar.items = vec![
            ToolbarItemId::Back,
            ToolbarItemId::Path,
            ToolbarItemId::Separator,
            ToolbarItemId::QuickLook,
            ToolbarItemId::Settings,
        ];
        assert!(!cfg.is_config_empty());
        cfg.save_config_toml();

        let reloaded = GlazaConfig::load_from_dir(dir.path());
        assert_eq!(reloaded.toolbar, cfg.toolbar);

        // Restoring defaults deletes the empty overlay cleanly.
        let mut reset = reloaded;
        reset.toolbar = ToolbarConfig::default();
        reset.save_config_toml();
        assert!(!dir.path().join("config.toml").exists());
    }
}
