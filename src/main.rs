#![forbid(unsafe_code)]
// SPDX-License-Identifier: GPL-3.0-or-later
//! sigmaos-extlinux — extlinux.conf CLI.
//!
//! Usage:
//!   sigmaos-extlinux parse <file>        # entries + globals
//!   sigmaos-extlinux entries <file>
//!   sigmaos-extlinux default <file>
//!   sigmaos-extlinux validate <file>     # APPEND checks

use extlinux as lib;
use std::process::ExitCode;

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().collect();
    if args.len() < 3 {
        eprintln!("usage: sigmaos-extlinux <parse|entries|default|validate> <file>");
        return ExitCode::from(2);
    }
    let text = match std::fs::read_to_string(&args[2]) {
        Ok(t) => t,
        Err(e) => {
            eprintln!("{}: {e}", args[2]);
            return ExitCode::FAILURE;
        }
    };
    let (cfg, default, timeout, prompt) = lib::parse_full(&text);
    match args[1].as_str() {
        "parse" | "entries" => {
            println!(
                "default: {}  timeout: {:?}cs  prompt: {:?}",
                default.unwrap_or_default(),
                timeout,
                prompt
            );
            for e in &cfg.entries {
                println!("{}", lib::display_name(e));
                println!("  label:  {}", e.label);
                if let Some(k) = &e.kernel {
                    println!("  kernel: {k}");
                }
                println!("  append: {}", e.append);
                for i in &e.initrd {
                    println!("  initrd: {i}");
                }
            }
            ExitCode::SUCCESS
        }
        "default" => match lib::default_entry(&cfg) {
            Some(e) => {
                println!("{}", lib::display_name(e));
                ExitCode::SUCCESS
            }
            None => {
                eprintln!("no entries");
                ExitCode::FAILURE
            }
        },
        "validate" => {
            let mut bad = false;
            for e in &cfg.entries {
                for w in lib::validate_append(&e.append) {
                    println!("{}: WARN {w}", e.label);
                    bad = true;
                }
            }
            if !bad {
                println!("all entries OK");
            }
            ExitCode::SUCCESS
        }
        _ => {
            eprintln!("usage: sigmaos-extlinux <parse|entries|default|validate> <file>");
            ExitCode::from(2)
        }
    }
}
