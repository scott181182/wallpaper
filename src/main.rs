use std::path::PathBuf;

use anyhow::{Context, anyhow, bail};
use clap::{Parser, Subcommand};
use indexmap::IndexMap;
use serde::Deserialize;
use windows::Win32::System::Com::{
    CLSCTX_ALL, COINIT_APARTMENTTHREADED, CoCreateInstance, CoInitializeEx,
};
use windows::Win32::UI::Shell::IDesktopWallpaper;
use windows::core::HSTRING;
use windows_result::HRESULT;

#[derive(Parser)]
struct Program {
    #[command(subcommand)]
    command: Commands,
}

#[derive(Subcommand)]
enum Commands {
    Set {
        #[arg(help = "Monitor index")]
        monitor_idx: u32,
        #[arg(help = "Wallpaper path")]
        wallpaper_path: HSTRING,
    },
    Config {
        #[arg(short, long, help = "Custom configuration file path")]
        config_path: Option<PathBuf>,
        #[arg(help = "Layout")]
        layout: Option<String>,
    },
}

#[derive(Deserialize)]
struct WallpaperConfig(IndexMap<String, Vec<Option<String>>>);

fn load_configuration(path: Option<PathBuf>) -> anyhow::Result<WallpaperConfig> {
    if let Some(p) = path {
        let config_data = std::fs::read_to_string(&p)?;
        let config: WallpaperConfig = serde_norway::from_str(&config_data)?;
        Ok(config)
    } else {
        // Load from default configuration file
        let project_dirs = directories::ProjectDirs::from("dev", "scottfasone", "wallpaper")
            .ok_or_else(|| anyhow::anyhow!("Failed to get project directories"))?;
        let config_path = project_dirs.config_dir().join("config.yaml");

        if !std::fs::exists(&config_path)? {
            bail!("Default configuration file not found at {:?}", config_path);
        }

        let config_data = std::fs::read_to_string(&config_path).context(format!(
            "Couldn't read configuration file '{config_path:?}'"
        ))?;
        let config: WallpaperConfig = serde_norway::from_str(&config_data)?;
        Ok(config)
    }
}

fn get_layout(
    config: &WallpaperConfig,
    layout_name: Option<String>,
) -> anyhow::Result<&Vec<Option<String>>> {
    if let Some(name) = layout_name {
        config
            .0
            .get(&name)
            .ok_or_else(|| anyhow::anyhow!("Layout '{}' not found in configuration", name))
    } else {
        let (_key, layout) = config
            .0
            .first()
            .ok_or(anyhow!("No layouts found in the configuration file"))?;
        Ok(layout)
    }
}

fn set_wallpaper_on_monitor(
    wallpaper: &IDesktopWallpaper,
    monitor_idx: u32,
    wallpaper_path: &HSTRING,
) -> anyhow::Result<()> {
    unsafe {
        let monitor_id = wallpaper.GetMonitorDevicePathAt(monitor_idx)?;
        println!(
            "Setting wallpaper for monitor {}: {}",
            monitor_idx,
            wallpaper_path.to_string_lossy()
        );
        match wallpaper.SetWallpaper(monitor_id, wallpaper_path) {
            Ok(_) => Ok(()),
            Err(e) if (e.code() == HRESULT::from_win32(0x80070002)) => bail!(
                "Failed to set wallpaper: File not found at path '{}'",
                wallpaper_path.to_string_lossy()
            ),
            Err(e) => {
                eprintln!("Woah! {}", e.message());
                Err(e.into())
            }
        }
    }
}

fn main() -> anyhow::Result<()> {
    let args = Program::parse();

    // Initialize COM
    let wallpaper: IDesktopWallpaper = unsafe {
        let res = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
        if res.is_err() {
            bail!("Failed to initialize COM library: {:?}", res.message());
        }

        // Create the IDesktopWallpaper instance
        CoCreateInstance(
            &windows::Win32::UI::Shell::DesktopWallpaper,
            None,
            CLSCTX_ALL,
        )?
    };

    match args.command {
        Commands::Set {
            monitor_idx,
            wallpaper_path,
        } => {
            set_wallpaper_on_monitor(&wallpaper, monitor_idx, &wallpaper_path)?;
        }
        Commands::Config {
            config_path,
            layout,
        } => {
            let config = load_configuration(config_path)?;
            let layout = get_layout(&config, layout)?;

            for (idx, wallpaper_option) in layout.iter().enumerate() {
                if let Some(wallpaper_path) = wallpaper_option {
                    let wallpaper_hstring = HSTRING::from(wallpaper_path.as_str());
                    set_wallpaper_on_monitor(&wallpaper, idx as u32, &wallpaper_hstring)?;
                }
            }
        }
    };
    Ok(())
}
