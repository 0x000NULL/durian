//! `durian-test`: open a cart headless, print what loaded, run, hash or dump the picture.
//! Exit status: 0 pass, 1 a check failed (`--expect`), 2 error (bad cart, I/O).

use clap::Parser;
use std::path::PathBuf;
use std::process::ExitCode;

#[derive(Parser)]
#[command(about = "Durian's headless test harness")]
struct Args {
    /// A cart: .neo, a MAME-style zip set, or a folder of chip files.
    cart: PathBuf,
    /// Print the boot line and exit.
    #[arg(long)]
    boot: bool,
    /// Frames to run.
    #[arg(long, default_value_t = 60)]
    frames: u32,
    /// Write the final picture as a PNG.
    #[arg(long)]
    png: Option<PathBuf>,
    /// Input script (TOML, see `durian_test::InputScript`).
    #[arg(long)]
    input: Option<PathBuf>,
    /// Also write `<png stem>-<frame>.png` at these frames (needs --png).
    #[arg(long, value_delimiter = ',')]
    shots: Vec<u32>,
    /// Expected frame hash (16 hex digits); a mismatch exits 1.
    #[arg(long)]
    expect: Option<String>,
    /// Print the guest's self-check log (Durian's test programs) at the end.
    #[arg(long)]
    log: bool,
    /// Log every HLE BIOS call.
    #[arg(long)]
    trace_bios: bool,
    /// AES instead of MVS.
    #[arg(long)]
    aes: bool,
    /// Print the 68000's state at the end.
    #[arg(long)]
    cpu: bool,
    /// Write the sound of the whole run as a WAV (44.1 kHz, 16-bit stereo).
    #[arg(long)]
    wav: Option<PathBuf>,
}

fn main() -> ExitCode {
    let args = Args::parse();
    match run(&args) {
        Ok(true) => ExitCode::SUCCESS,
        Ok(false) => ExitCode::from(1),
        Err(e) => {
            eprintln!("durian-test: {e:#}");
            ExitCode::from(2)
        }
    }
}

fn run(args: &Args) -> anyhow::Result<bool> {
    let cart = durian_test::open_cart(&args.cart)?;
    let settings = durian_core::Settings { mvs: !args.aes, ..Default::default() };
    let mut ng = durian_core::NeoGeo::with_settings(cart, settings);
    if args.trace_bios {
        ng.hle.trace = Some(Vec::new());
    }
    println!("{}", durian_test::boot_line(&ng));
    if args.boot {
        return Ok(true);
    }
    let script = match &args.input {
        Some(p) => durian_test::InputScript::load(p)?,
        None => Default::default(),
    };
    if !args.shots.is_empty() && args.png.is_none() {
        anyhow::bail!("--shots needs --png");
    }
    let mut shot_err = None;
    let mut audio = Vec::new();
    durian_test::run_with_input(&mut ng, &script, args.frames, |f, ng| {
        if args.wav.is_some() {
            audio.extend(ng.drain_audio());
        } else {
            ng.drain_audio();
        }
        if args.shots.contains(&f) {
            let png = args.png.as_ref().unwrap();
            let stem = png.file_stem().unwrap_or_default().to_string_lossy();
            let out = png.with_file_name(format!("{stem}-{f}.png"));
            match durian_test::write_png(ng, &out) {
                Ok(()) => println!("frame {f}: {:016x} -> {}", durian_test::frame_hash(ng), out.display()),
                Err(e) => shot_err = Some(e),
            }
        }
    })?;
    if let Some(e) = shot_err {
        return Err(e);
    }
    if let Some(p) = &args.wav {
        durian_test::write_wav(&audio, p)?;
        println!("sound: {:.1} s -> {}", audio.len() as f64 / 2.0 / 44_100.0, p.display());
    }
    if let Some(t) = &ng.hle.trace {
        for l in t {
            println!("bios: {l}");
        }
    }
    if let Some(at) = ng.hle.crashed {
        println!("bios: the guest raised an exception (pc {at:06X})");
    }
    if !ng.hle.missing.is_empty() {
        println!("bios: calls not implemented: {:X?}", ng.hle.missing);
    }
    if ng.watchdog_resets > 0 {
        println!("watchdog resets: {}", ng.watchdog_resets);
    }
    if args.log {
        print!("{}", ng.guest_log().unwrap_or_else(|| "(no guest log)\n".into()));
    }
    if args.cpu {
        let c = &ng.cpu;
        println!(
            "68000: pc {:06X} sr {:04X} a7 {:06X} d0 {:08X} a0 {:06X} {} instructions{}{}",
            c.instruction_pc(),
            c.sr,
            c.a[7],
            c.d[0],
            c.a[0],
            c.instructions,
            if c.stopped { " (stopped)" } else { "" },
            if c.halted { " (halted)" } else { "" }
        );
    }
    let hash = durian_test::frame_hash(&ng);
    println!("frame {}: {hash:016x}", args.frames);
    if let Some(p) = &args.png {
        durian_test::write_png(&ng, p)?;
    }
    if let Some(want) = &args.expect {
        let want = u64::from_str_radix(want.trim_start_matches("0x"), 16)?;
        if want != hash {
            eprintln!("hash mismatch: want {want:016x}, got {hash:016x}");
            return Ok(false);
        }
    }
    Ok(true)
}
