//! Native desktop GUI & headless CLI entry point for `audacity-rs`.

use std::path::PathBuf;

use audacity_app::AudacityApp;
use audacity_commands::{Command, ProjectSession};
use audacity_io::WavFormat;
use eframe::egui;

fn print_help() {
    println!("audacity-rs — Native Rust rewrite of Audacity 3.7.9");
    println!();
    println!("USAGE:");
    println!("  audacity-rs [FILE.aup3 | AUDIO.wav]             Launch native desktop GUI");
    println!("  audacity-rs --macro <script.txt> [OPTIONS]      Run headless Audacity macro");
    println!();
    println!("OPTIONS:");
    println!("  --macro <path>        Execute an Audacity macro script headlessly");
    println!("  --save <out.aup3>     Save resulting project to an .aup3 SQLite file");
    println!("  --export <out.wav>    Export stereo mix to a 32-bit float WAV file");
    println!("  --rate <hz>           Initial project sample rate (default: 44100)");
    println!("  -h, --help            Show this help message");
}

fn run_headless_macro(
    macro_path: PathBuf,
    save_path: Option<PathBuf>,
    export_path: Option<PathBuf>,
    sample_rate: f64,
) -> Result<(), String> {
    let script = std::fs::read_to_string(&macro_path)
        .map_err(|e| format!("failed to read {}: {e}", macro_path.display()))?;
    let mut session = ProjectSession::new(sample_rate);
    let logs = session.execute_macro_script(&script)?;
    for line in logs {
        if !line.is_empty() {
            println!("[ok] {line}");
        }
    }
    if let Some(p) = save_path {
        let msg = session.execute(Command::SaveAup3 { path: p })?;
        println!("[ok] {msg}");
    }
    if let Some(p) = export_path {
        let msg = session.execute(Command::ExportWav {
            path: p,
            format: WavFormat::Float32,
        })?;
        println!("[ok] {msg}");
    }
    Ok(())
}

fn main() -> eframe::Result<()> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let mut macro_path: Option<PathBuf> = None;
    let mut journey_path: Option<PathBuf> = None;
    let mut screenshot_path: Option<PathBuf> = None;
    let mut save_path: Option<PathBuf> = None;
    let mut export_path: Option<PathBuf> = None;
    let mut open_file: Option<PathBuf> = None;
    let mut sample_rate = 44_100.0_f64;

    let mut i = 0;
    while i < args.len() {
        match args[i].as_str() {
            "-h" | "--help" => {
                print_help();
                return Ok(());
            }
            "--macro" if i + 1 < args.len() => {
                macro_path = Some(PathBuf::from(&args[i + 1]));
                i += 2;
            }
            "--journey" if i + 1 < args.len() => {
                journey_path = Some(PathBuf::from(&args[i + 1]));
                i += 2;
            }
            "--screenshot" if i + 1 < args.len() => {
                screenshot_path = Some(PathBuf::from(&args[i + 1]));
                i += 2;
            }
            "--save" if i + 1 < args.len() => {
                save_path = Some(PathBuf::from(&args[i + 1]));
                i += 2;
            }
            "--export" if i + 1 < args.len() => {
                export_path = Some(PathBuf::from(&args[i + 1]));
                i += 2;
            }
            "--rate" if i + 1 < args.len() => {
                if let Ok(r) = args[i + 1].parse::<f64>() {
                    sample_rate = r;
                }
                i += 2;
            }
            other if !other.starts_with('-') => {
                open_file = Some(PathBuf::from(other));
                i += 1;
            }
            other => {
                eprintln!("Unknown argument: {other}");
                print_help();
                std::process::exit(2);
            }
        }
    }

    if let Some(mpath) = macro_path {
        if let Err(err) = run_headless_macro(mpath, save_path, export_path, sample_rate) {
            eprintln!("Error: {err}");
            std::process::exit(1);
        }
        return Ok(());
    }

    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_inner_size([1280.0, 800.0])
            .with_min_inner_size([860.0, 540.0])
            .with_title("Audacity"),
        ..Default::default()
    };

    eframe::run_native(
        "Audacity",
        options,
        Box::new(move |cc| {
            cc.egui_ctx.set_visuals(egui::Visuals::light());
            let mut app = AudacityApp::new();
            if let Some(path) = open_file {
                let ext = path
                    .extension()
                    .and_then(|s| s.to_str())
                    .unwrap_or("")
                    .to_ascii_lowercase();
                if ext == "aup3" {
                    app.dispatch(Command::LoadAup3 { path });
                } else {
                    app.dispatch(Command::ImportAudio { path });
                }
            }
            if let Some(jpath) = journey_path {
                if let Ok(script) = std::fs::read_to_string(&jpath) {
                    app.apply_journey_script(&script);
                }
            }
            if let Some(spath) = screenshot_path {
                app.set_screenshot_capture(spath);
            }
            Ok(Box::new(app))
        }),
    )
}
