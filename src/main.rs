mod catalogue;
mod config;
mod device;
mod gui;

use anyhow::{Context, Result, bail};
use clap::{Parser, Subcommand};
use hidapi::HidApi;

use config::Config;
use device::{Keyboard, Lighting};

/// Lighting control for the Royal Kludge RK65. Run with no arguments for the window.
#[derive(Parser)]
#[command(version)]
struct Cli {
    #[command(subcommand)]
    cmd: Option<Cmd>,
}

#[derive(Subcommand)]
enum Cmd {
    /// Show the current lighting
    Status,
    /// Change one or more values (each changed value is one flash write)
    Set {
        #[arg(long)]
        brightness: Option<u8>,
        /// 0 to 45
        #[arg(long, value_parser = clap::value_parser!(u8).range(0..=device::MAX_EFFECT as i64))]
        effect: Option<u8>,
        #[arg(long)]
        speed: Option<u8>,
        /// 0 to 255 around the colour wheel: 0 red, 85 green, 170 blue
        #[arg(long)]
        hue: Option<u8>,
        #[arg(long)]
        sat: Option<u8>,
    },
    /// Save, apply, delete or list profiles
    Profile {
        #[command(subcommand)]
        action: ProfileCmd,
    },
    /// Put back the settings the keyboard had when rklight first saw it
    Restore,
    /// Name an effect number, e.g. `rklight name-effect 1 Solid`
    NameEffect { number: u8, name: String },
    /// Walk through every effect on the keyboard and record what each one does
    Catalogue {
        /// Effect to start from (to resume an earlier run)
        #[arg(long, default_value_t = 0)]
        from: u8,
    },
}

#[derive(Subcommand)]
enum ProfileCmd {
    Save { name: String },
    Apply { name: String },
    Delete { name: String },
    List,
}

fn connect(cfg: &mut Config) -> Result<(Keyboard, Lighting)> {
    let mut api = HidApi::new().context("HID init failed")?;
    let kb = Keyboard::open(&mut api)?;
    let now = kb.read()?;
    if cfg.backup_once(now)? {
        eprintln!("Saved the current settings as your original (rklight restore).");
    }
    Ok((kb, now))
}

fn print(cfg: &Config, l: &Lighting) {
    println!("brightness {}", l.brightness);
    println!("effect     {}", cfg.effect_label(l.effect));
    println!("speed      {}", l.speed);
    println!("colour     hue {} ({:.0}°), sat {}", l.hue, l.hue as f32 * 360.0 / 256.0, l.sat);
}

fn apply(kb: &Keyboard, cfg: &Config, target: Lighting) -> Result<()> {
    let writes = kb.apply(target)?;
    if writes == 0 {
        println!("Already set; nothing written.");
    }
    print(cfg, &kb.read()?);
    Ok(())
}

fn main() -> Result<()> {
    let cli = Cli::parse();
    let mut cfg = Config::load()?;

    let Some(cmd) = cli.cmd else {
        return gui::run(cfg);
    };

    match cmd {
        Cmd::Status => {
            let (_, now) = connect(&mut cfg)?;
            print(&cfg, &now);
        }
        Cmd::Set { brightness, effect, speed, hue, sat } => {
            let (kb, now) = connect(&mut cfg)?;
            let target = Lighting {
                brightness: brightness.unwrap_or(now.brightness),
                effect: effect.unwrap_or(now.effect),
                speed: speed.unwrap_or(now.speed),
                hue: hue.unwrap_or(now.hue),
                sat: sat.unwrap_or(now.sat),
            };
            apply(&kb, &cfg, target)?;
        }
        Cmd::Profile { action } => match action {
            ProfileCmd::Save { name } => {
                let (_, now) = connect(&mut cfg)?;
                cfg.profiles.insert(name.clone(), now);
                cfg.save()?;
                println!("Saved profile {name}.");
            }
            ProfileCmd::Apply { name } => {
                let Some(&p) = cfg.profiles.get(&name) else {
                    bail!("no profile named {name}");
                };
                let (kb, _) = connect(&mut cfg)?;
                apply(&kb, &cfg, p)?;
            }
            ProfileCmd::Delete { name } => {
                if cfg.profiles.remove(&name).is_none() {
                    bail!("no profile named {name}");
                }
                cfg.save()?;
                println!("Deleted profile {name}.");
            }
            ProfileCmd::List => {
                if cfg.profiles.is_empty() {
                    println!("No profiles yet: rklight profile save NAME");
                }
                for (name, l) in &cfg.profiles {
                    println!(
                        "{name}: brightness {}, {}, speed {}, hue {}, sat {}",
                        l.brightness,
                        cfg.effect_label(l.effect),
                        l.speed,
                        l.hue,
                        l.sat
                    );
                }
            }
        },
        Cmd::Restore => {
            let (kb, _) = connect(&mut cfg)?;
            let original = cfg.original.context("no original settings stored")?;
            apply(&kb, &cfg, original)?;
        }
        Cmd::Catalogue { from } => catalogue::run(&mut cfg, from)?,
        Cmd::NameEffect { number, name } => {
            if number > device::MAX_EFFECT {
                bail!("effects go from 0 to {}", device::MAX_EFFECT);
            }
            cfg.effect_names.insert(number, name);
            cfg.save()?;
            println!("{}", cfg.effect_label(number));
        }
    }
    Ok(())
}
