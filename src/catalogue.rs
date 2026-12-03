//! `rklight catalogue`: steps through every effect on the real keyboard and
//! asks what it looks like. RK publishes no effect list, so this is how the
//! app learns names, which effects follow the colour setting, and what kind
//! of motion each one has.
//!
//! Cost: one flash write for the green test colour, one per effect, and one
//! to put the original lighting back. About 48 for a full run.

use std::io::{self, BufRead, Write};

use anyhow::{Context, Result};
use hidapi::HidApi;

use crate::config::Config;
use crate::device::{Keyboard, MAX_EFFECT};

const GREEN: u8 = 85;
const KINDS: &[(&str, &str)] = &[
    ("s", "static"),
    ("b", "breathing"),
    ("w", "wave"),
    ("r", "ripple"),
    ("k", "reactive"),
    ("o", "other"),
];

fn ask(prompt: &str) -> Result<Option<String>> {
    print!("{prompt}");
    io::stdout().flush()?;
    let mut line = String::new();
    if io::stdin().lock().read_line(&mut line)? == 0 {
        return Ok(None); // Ctrl-D
    }
    Ok(Some(line.trim().to_string()))
}

pub fn run(cfg: &mut Config, from: u8) -> Result<()> {
    let mut api = HidApi::new().context("HID init failed")?;
    let kb = Keyboard::open(&mut api)?;
    let before = kb.read()?;
    cfg.backup_once(before)?;

    println!("Effect catalogue: {} effects to go.", MAX_EFFECT as u32 + 1 - from as u32);
    println!("The keyboard is set to green first, so you can tell which effects use the colour.");
    println!("At each prompt, Enter keeps what's already recorded. Type q to stop; resume later");
    println!("with --from N. Your lighting is put back at the end.\n");

    let mut test = before;
    test.hue = GREEN;
    test.sat = 255;
    test.brightness = test.brightness.max(150);

    let kind_help: Vec<String> = KINDS.iter().map(|(k, v)| format!("[{k}]{}", &v[1..])).collect();
    let mut stopped_at = None;
    for n in from..=MAX_EFFECT {
        test.effect = n;
        kb.apply(test)?;

        let name_now = cfg.effect_names.get(&n).cloned();
        println!("── Effect {n:02} of {MAX_EFFECT} {}", name_now.as_deref().map(|s| format!("({s})")).unwrap_or_default());

        let hint = name_now.as_deref().map(|s| format!(" [{s}]")).unwrap_or_default();
        let Some(name) = ask(&format!("   Name{hint}: "))? else { stopped_at = Some(n); break };
        if name == "q" {
            stopped_at = Some(n);
            break;
        }
        if !name.is_empty() {
            cfg.effect_names.insert(n, name);
        }

        let Some(green) = ask("   Is it green? [y]es / [n]o, own colours: ")? else { stopped_at = Some(n); break };
        match green.to_lowercase().as_str() {
            "y" | "yes" => _ = cfg.effect_follows_colour.insert(n, true),
            "n" | "no" => _ = cfg.effect_follows_colour.insert(n, false),
            "q" => {
                stopped_at = Some(n);
                break;
            }
            _ => {}
        }

        let Some(kind) = ask(&format!("   Looks like {}: ", kind_help.join(" ")))? else { stopped_at = Some(n); break };
        if kind == "q" {
            stopped_at = Some(n);
            break;
        }
        if let Some((_, k)) = KINDS.iter().find(|(key, full)| kind.eq_ignore_ascii_case(key) || kind.eq_ignore_ascii_case(full)) {
            cfg.effect_kind.insert(n, k.to_string());
        }

        cfg.save()?; // after every effect, so nothing is lost on Ctrl-C
    }
    cfg.save()?;

    kb.apply(before)?;
    match stopped_at {
        Some(n) => println!("\nStopped. Resume with: rklight catalogue --from {n}"),
        None => println!("\nDone: all {} effects recorded.", MAX_EFFECT as u32 + 1),
    }
    println!("Your lighting is back to how it was.");
    Ok(())
}
