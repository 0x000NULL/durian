//! `durian`: the Neo Geo player. M0 ships the headless runner
//! (`durian --headless --frames N --dump out.png <game>`); the window arrives at M3.
//! The LAUNCHER-CONTRACT flags are accepted from day one so the launcher's templates never
//! meet an unknown flag.

use clap::Parser;
use std::path::PathBuf;
use std::process::ExitCode;

#[derive(Parser)]
#[command(name = "durian", about = "Durian, a Neo Geo emulator (Fruit Basket No. 21)")]
struct Args {
    /// A game: a MAME-style zip set, a .neo file, or a folder of chip files.
    game: Option<PathBuf>,
    /// Run without a window: --frames frames, then --dump the picture.
    #[arg(long)]
    headless: bool,
    /// Frames to run headless.
    #[arg(long, default_value_t = 60)]
    frames: u32,
    /// Write the last frame as a PNG (headless).
    #[arg(long)]
    dump: Option<PathBuf>,
    /// Start from this save slot.
    #[arg(long)]
    slot: Option<u8>,
    /// Do not resume from slot 9.
    #[arg(long)]
    no_resume: bool,
    /// Start fullscreen.
    #[arg(long)]
    fullscreen: bool,
    /// Quit the program (not just the game) when the player quits.
    #[arg(long)]
    exit_on_quit: bool,
}

fn main() -> ExitCode {
    let args = Args::parse();
    match run(&args) {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("durian: {e:#}");
            ExitCode::from(2)
        }
    }
}

fn run(args: &Args) -> anyhow::Result<()> {
    if !args.headless {
        anyhow::bail!("the window arrives at M3; use --headless");
    }
    let game = args.game.as_ref().ok_or_else(|| anyhow::anyhow!("--headless needs a game"))?;
    let ng = durian_test::run(game, args.frames)?;
    println!("{}", durian_test::boot_line(&ng));
    println!("frame {}: {:016x}", args.frames, durian_test::frame_hash(&ng));
    if let Some(out) = &args.dump {
        durian_test::write_png(&ng, out)?;
    }
    Ok(())
}
