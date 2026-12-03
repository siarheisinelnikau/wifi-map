#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]
mod app;
mod appearance;
mod host;
#[cfg(windows)]
mod instance;
mod render;
mod splash;
mod ui;
#[cfg(windows)]
mod window_geometry;
mod workers;
use std::{path::PathBuf, process::ExitCode};

fn main() -> ExitCode {
    match run() {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("WifiMap: {error}");
            ExitCode::FAILURE
        }
    }
}
fn run() -> Result<(), Box<dyn std::error::Error>> {
    let mut args = std::env::args_os().skip(1);
    let mut initial = None;
    let mut diagnostics = None;
    let mut probe = None;
    let mut update_failed = None;
    while let Some(arg) = args.next() {
        match arg.to_str() {
            Some("--capture") => {
                let path = PathBuf::from(args.next().ok_or("Missing capture path")?);
                let screen = args.next()
                    .as_deref().and_then(std::ffi::OsStr::to_str)
                    .and_then(render::Screen::parse)
                    .ok_or("Choose workspace, settings, splash, splash-reveal or splash-handoff")?;
                let theme = match args.next().as_deref().and_then(std::ffi::OsStr::to_str) {
                    Some("light") => wifi_map::preferences::Theme::Light,
                    Some("dark") | None => wifi_map::preferences::Theme::Dark,
                    Some(_) => return Err("Choose light or dark for the capture theme".into()),
                };
                return render::capture(&path, screen, theme);
            }
            Some("--apply-update")=>{
                let path=PathBuf::from(args.next().ok_or("Missing update job path")?);
                let result=wifi_map::updates::apply_install(&path);
                if let Err(error)=&result {
                    let _=wifi_map::persistence::atomic_write(&path.with_extension("error.txt"),error.to_string().as_bytes());
                }
                result?;
                return Ok(());
            }
            Some("--peer-server")=>{
                let address=args.next().ok_or("Missing peer IP:port")?;
                let token=args.next().ok_or("Missing 32-character shared token")?;
                wifi_map::peer::serve_once(wifi_map::peer::local_address(&address.to_string_lossy())?,wifi_map::peer::parse_token(&token.to_string_lossy())?)?;
                return Ok(());
            }
            Some("--open")=>initial=Some(PathBuf::from(args.next().ok_or("Missing project path")?)),
            Some("--diagnostics")=>diagnostics=Some(PathBuf::from(args.next().ok_or("Missing diagnostics output path")?)),
            Some("--diagnostics-lifecycle") => {
                diagnostics = Some(PathBuf::from(args.next().ok_or("Missing diagnostics output path")?));
                probe = Some(host::ProbeMode::Lifecycle);
            }
            Some("--diagnostics-splash-skip") => {
                diagnostics = Some(PathBuf::from(args.next().ok_or("Missing diagnostics output path")?));
                probe = Some(host::ProbeMode::SkipSplash);
            }
            Some("--record-launch") => {
                probe = Some(host::ProbeMode::RecordLaunch(PathBuf::from(args.next().ok_or("Missing recording directory")?)));
            }
            Some("--update-failed")=>update_failed=Some(PathBuf::from(args.next().ok_or("Missing update result path")?)),
            _=>return Err("Unknown argument. Use --open PROJECT, --diagnostics PATH, --capture PNG SCREEN or --peer-server IP:PORT TOKEN.".into()),
        }
    }
    #[cfg(windows)]
    {
        let launch = instance::Launch {
            open: initial.map(std::path::absolute).transpose()?,
            update_failed: update_failed.map(std::path::absolute).transpose()?,
        };
        let Some(primary) = instance::acquire(&wifi_map::persistence::preferences_path(), &launch)?
        else {
            return Ok(());
        };
        host::run(
            launch.open,
            diagnostics,
            launch.update_failed,
            probe,
            primary,
        )
    }
    #[cfg(not(windows))]
    host::run(initial, diagnostics, update_failed, probe)
}
