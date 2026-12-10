mod app;
mod demo;
mod state;
mod ui;

use anyhow::Context;
use maozi_yazi_config::{
    BundledInstallReport, discover_bundled_plugins, discover_yazi_config_dir,
    install_all_bundled_plugins, install_bundled_plugin, is_bundled_plugin_installed_in,
};
use std::{env, path::PathBuf, process, sync::Arc};

fn load_app_icon() -> Option<egui::IconData> {
    let bytes = include_bytes!("../assets/icon.png");
    let img = image::load_from_memory(bytes).ok()?.into_rgba8();
    let (width, height) = img.dimensions();
    Some(egui::IconData {
        rgba: img.into_raw(),
        width,
        height,
    })
}

enum CliCommand {
    RunGui {
        start_dir: anyhow::Result<PathBuf>,
        cwd_file: Option<PathBuf>,
    },
    DemoOnly {
        demo_dir: PathBuf,
    },
    Help,
    ListBundledPlugins,
    InstallPlugins {
        names: Vec<String>,
        bind_key: bool,
    },
}

fn parse_cli_args() -> Result<CliCommand, String> {
    let mut start_arg: Option<PathBuf> = None;
    let mut cwd_file: Option<PathBuf> = None;
    let mut install_names: Vec<String> = Vec::new();
    let mut list_plugins = false;
    let mut bind_key = true;
    let mut demo = false;
    let mut demo_only = false;
    let mut demo_dir: Option<PathBuf> = None;

    let mut args = env::args_os().skip(1);
    while let Some(arg) = args.next() {
        let s = arg.to_string_lossy();
        if s == "-h" || s == "--help" {
            return Ok(CliCommand::Help);
        } else if s == "--demo" {
            demo = true;
        } else if s == "--demo-only" {
            demo = true;
            demo_only = true;
        } else if s == "--demo-dir" {
            let dir = args
                .next()
                .ok_or_else(|| "--demo-dir requires a directory path".to_owned())?;
            demo = true;
            demo_dir = Some(PathBuf::from(dir));
        } else if let Some(rest) = s.strip_prefix("--demo-dir=") {
            if rest.is_empty() {
                return Err("--demo-dir= requires a directory path".to_owned());
            }
            demo = true;
            demo_dir = Some(PathBuf::from(rest));
        } else if s == "--list-bundled-plugins" {
            list_plugins = true;
        } else if s == "--install-plugins" {
            install_names.push("all".to_owned());
        } else if s == "--install-plugin" {
            let name = args
                .next()
                .ok_or_else(|| "--install-plugin requires a plugin name (or 'all')".to_owned())?;
            install_names.push(name.to_string_lossy().into_owned());
        } else if let Some(rest) = s.strip_prefix("--install-plugin=") {
            if rest.is_empty() {
                return Err("--install-plugin= requires a plugin name".to_owned());
            }
            install_names.push(rest.to_owned());
        } else if s == "--no-keymap" {
            bind_key = false;
        } else if s == "--cwd-file" {
            cwd_file = args.next().map(PathBuf::from);
        } else if let Some(rest) = s.strip_prefix("--cwd-file=") {
            cwd_file = Some(PathBuf::from(rest));
        } else if start_arg.is_none() {
            start_arg = Some(PathBuf::from(&arg));
        }
    }

    if list_plugins {
        return Ok(CliCommand::ListBundledPlugins);
    }
    if !install_names.is_empty() {
        return Ok(CliCommand::InstallPlugins {
            names: install_names,
            bind_key,
        });
    }

    if demo {
        let target = demo_dir.unwrap_or_else(demo::default_demo_dir);
        if demo_only {
            return Ok(CliCommand::DemoOnly { demo_dir: target });
        }
        return Ok(CliCommand::RunGui {
            start_dir: demo::generate_demo_tree(&target),
            cwd_file,
        });
    }

    let start_dir = match start_arg {
        Some(dir) => Ok(dir),
        None => env::current_dir().map(|cwd| {
            #[cfg(target_os = "macos")]
            if cwd == std::path::Path::new("/")
                && let Some(home) = maozi_platform::user_home_dir()
            {
                return home;
            }
            cwd
        }),
    }
    .context("Cannot determine startup directory");
    Ok(CliCommand::RunGui {
        start_dir,
        cwd_file,
    })
}

fn print_usage() {
    println!(
        "Maozi — Native desktop GUI wrapper over Yazi\n\n\
USAGE:\n  \
  maozi [OPTIONS] [DIR]\n\n\
OPTIONS:\n  \
  --cwd-file <PATH>            Write last active directory on quit\n  \
  --demo                       Generate showcase file tree and launch Maozi in it\n  \
  --demo-dir <PATH>            Use a custom directory for the generated demo tree\n  \
  --demo-only                  Generate demo file tree, print its path, and exit\n  \
  --list-bundled-plugins       List third-party Yazi plugins bundled with Maozi\n  \
  --install-plugin <NAME|all>  Install a bundled plugin into Yazi config\n  \
  --install-plugins            Install all bundled plugins into Yazi config\n  \
  --no-keymap                  Do not add default binding to keymap.toml\n  \
  -h, --help                   Show this help message"
    );
}

fn print_install_report(r: &BundledInstallReport) {
    println!(
        "Installed '{}' -> {} (init.lua: {}, keymap.toml: {})",
        r.plugin_name,
        r.plugin_dir,
        if r.updated_init_lua { "updated" } else { "unchanged" },
        if r.added_keymap { "added binding" } else { "unchanged" },
    );
}

fn main() -> eframe::Result<()> {
    let cmd = match parse_cli_args() {
        Ok(c) => c,
        Err(err) => {
            eprintln!("Error: {err}");
            process::exit(2);
        }
    };

    let (start_dir, cwd_file) = match cmd {
        CliCommand::Help => {
            print_usage();
            return Ok(());
        }
        CliCommand::DemoOnly { demo_dir } => match demo::generate_demo_tree(&demo_dir) {
            Ok(path) => {
                println!("{}", path.display());
                return Ok(());
            }
            Err(err) => {
                eprintln!("Error: {err:#}");
                process::exit(1);
            }
        },
        CliCommand::ListBundledPlugins => {
            let yazi_dir = discover_yazi_config_dir();
            let plugins = discover_bundled_plugins();
            if plugins.is_empty() {
                println!(
                    "No third-party plugins discovered (checked MAOZI_PLUGINS_DIR and third-party/yazi-plugins)."
                );
            }
            for plug in &plugins {
                let installed = yazi_dir
                    .as_deref()
                    .is_some_and(|d| is_bundled_plugin_installed_in(d, &plug.name));
                let status = if installed { "installed" } else { "available" };
                let key_hint = plug.default_key_on.as_deref().unwrap_or("-");
                println!(
                    "{:<12} [{}]  key: {:<4}  {}",
                    plug.name, status, key_hint, plug.description
                );
            }
            return Ok(());
        }
        CliCommand::InstallPlugins { names, bind_key } => {
            let res: Result<Vec<BundledInstallReport>, String> = if names.iter().any(|n| n == "all")
            {
                install_all_bundled_plugins(bind_key)
            } else {
                names
                    .iter()
                    .map(|name| install_bundled_plugin(name, bind_key))
                    .collect()
            };
            match res {
                Ok(reports) => {
                    for r in &reports {
                        print_install_report(r);
                    }
                    return Ok(());
                }
                Err(err) => {
                    eprintln!("Error: {err}");
                    process::exit(1);
                }
            }
        }
        CliCommand::RunGui {
            start_dir,
            cwd_file,
        } => (start_dir, cwd_file),
    };

    let runtime = Arc::new(
        tokio::runtime::Builder::new_multi_thread()
            .worker_threads(2)
            .enable_all()
            .build()
            .expect("Could not initialize Tokio runtime"),
    );

    let mut viewport = egui::ViewportBuilder::default()
        .with_inner_size([1240.0, 780.0])
        .with_min_inner_size([720.0, 440.0])
        .with_title("Maozi");
    if cfg!(target_os = "macos") {
        viewport = viewport
            .with_fullsize_content_view(true)
            .with_titlebar_shown(false)
            .with_title_shown(false);
    }
    if let Some(icon) = load_app_icon() {
        viewport = viewport.with_icon(Arc::new(icon));
    }

    let options = eframe::NativeOptions {
        viewport,
        ..Default::default()
    };

    eframe::run_native(
        "Maozi",
        options,
        Box::new(move |cc| Ok(Box::new(app::MaoziApp::new(cc, runtime, start_dir, cwd_file)))),
    )
}
