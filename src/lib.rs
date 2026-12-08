#![forbid(unsafe_code)]
//! SigmaOS-extlinux — extlinux/syslinux boot config parser.
//!
//! Parses extlinux.conf (menu.c32/syslinux style) and extlinux
//! per-entry .conf files: LABEL/APPEND/INITRD/KERNEL/MENU LABEL,
//! timeout, default entry, and kernel cmdline validation.

use std::collections::BTreeMap;

#[derive(Debug, Clone)]
pub struct BootEntry {
    pub label: String,
    pub menu_label: String,
    pub kernel: Option<String>,            // KERNEL / LINUX path
    pub append: String,                    // APPEND cmdline
    pub initrd: Vec<String>,               // INITRD paths
    pub options: BTreeMap<String, String>, // MENU HIDDEN, LINUX, INITRD legacy
}

#[derive(Debug, Clone)]
pub struct ExtlinuxConfig {
    pub entries: Vec<BootEntry>,
    pub default_label: Option<String>,
    pub timeout_cs: Option<u32>, // TIMEOUT in centiseconds
    pub prompt: Option<bool>,
    pub serial: Option<String>,
}

/// Parse extlinux.conf content.
pub fn parse(text: &str) -> ExtlinuxConfig {
    let mut cfg = ExtlinuxConfig {
        entries: Vec::new(),
        default_label: None,
        timeout_cs: None,
        prompt: None,
        serial: None,
    };
    let mut cur: Option<BootEntry> = None;
    for raw in text.lines() {
        let line = raw.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        // case-insensitive keys; preserve original value case
        let upper = line.to_uppercase();
        let value_after = |prefix: &str| -> Option<String> {
            upper
                .strip_prefix(prefix)
                .map(|_| line[prefix.len()..].trim().to_string())
        };
        if let Some(label) = value_after("LABEL ") {
            if let Some(e) = cur.take() {
                cfg.entries.push(e);
            }
            cur = Some(BootEntry {
                label,
                menu_label: String::new(),
                kernel: None,
                append: String::new(),
                initrd: Vec::new(),
                options: BTreeMap::new(),
            });
            continue;
        }
        let Some(e) = cur.as_mut() else { continue };
        if let Some(v) = value_after("MENU LABEL ") {
            e.menu_label = v;
        } else if let Some(v) = value_after("APPEND ") {
            e.append = v;
        } else if let Some(v) = value_after("INITRD ") {
            e.initrd = v.split_whitespace().map(str::to_string).collect();
        } else if let Some(v) = value_after("KERNEL ") {
            e.kernel = Some(v);
        } else if let Some(v) = value_after("LINUX ") {
            e.kernel = Some(v);
        } else {
            // generic KEY VALUE → options
            if let Some((k, v)) = line.split_once(char::is_whitespace) {
                e.options.insert(k.to_uppercase(), v.trim().to_string());
            }
        }
    }
    if let Some(e) = cur.take() {
        cfg.entries.push(e);
    }
    cfg
}

/// Parse global directives (TIMEOUT, DEFAULT, PROMPT, SERIAL) from header lines
/// before first LABEL.
pub fn parse_globals(text: &str) -> (Option<String>, Option<u32>, Option<bool>) {
    let mut default = None;
    let mut timeout = None;
    let mut prompt = None;
    for raw in text.lines() {
        let line = raw.trim();
        let upper = line.to_uppercase();
        if upper.starts_with("LABEL ") {
            break;
        }
        let val = |prefix: &str| -> Option<String> {
            upper
                .strip_prefix(prefix)
                .map(|_| line[prefix.len()..].trim().to_string())
        };
        if let Some(v) = val("DEFAULT ") {
            default = Some(v);
        } else if let Some(v) = val("TIMEOUT ") {
            // TIMEOUT is in 1/10 s (deciseconds)
            timeout = v.parse::<u32>().ok().map(|d| d * 100); // → centisecs
        } else if let Some(v) = val("PROMPT ") {
            prompt = Some(v == "1" || v.eq_ignore_ascii_case("on"));
        }
    }
    (default, timeout, prompt)
}

/// Full parse: globals + entries.
pub fn parse_full(text: &str) -> (ExtlinuxConfig, Option<String>, Option<u32>, Option<bool>) {
    let (default, timeout, prompt) = parse_globals(text);
    let mut cfg = parse(text);
    cfg.default_label = default.clone();
    cfg.timeout_cs = timeout;
    cfg.prompt = prompt;
    (cfg, default, timeout, prompt)
}

/// Entry display name (MENU LABEL or LABEL).
pub fn display_name(e: &BootEntry) -> &str {
    if e.menu_label.is_empty() {
        &e.label
    } else {
        &e.menu_label
    }
}

/// Validate an APPEND cmdline: warn on suspicious params.
pub fn validate_append(append: &str) -> Vec<String> {
    let mut out = Vec::new();
    for tok in append.split_whitespace() {
        if tok == "init=/bin/false" || tok == "init=/bin/true" {
            out.push(format!("{tok}: init override suspicious"));
        }
        if tok.starts_with("root=") && !tok.contains('/') {
            out.push(format!("{tok}: bare root= without device path?"));
        }
    }
    if !append.contains("root=") {
        out.push("no root= parameter — kernel may not find rootfs".into());
    }
    out
}

/// Find entry by label.
pub fn find<'a>(cfg: &'a ExtlinuxConfig, label: &str) -> Option<&'a BootEntry> {
    cfg.entries
        .iter()
        .find(|e| e.label == label || e.menu_label == label)
}

/// Default entry resolution.
pub fn default_entry(cfg: &ExtlinuxConfig) -> Option<&BootEntry> {
    if let Some(dl) = &cfg.default_label {
        if let Some(e) = find(cfg, dl) {
            return Some(e);
        }
    }
    cfg.entries.first()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_entries() {
        let t = r#"DEFAULT linux
TIMEOUT 50
PROMPT 1

LABEL linux
  MENU LABEL Linux 6.1
  KERNEL /boot/vmlinuz
  APPEND root=/dev/sda1 ro quiet
  INITRD /boot/initrd.img

LABEL recovery
  MENU LABEL Recovery
  APPEND root=/dev/sda1 single
"#;
        let (cfg, default, timeout, prompt) = parse_full(t);
        assert_eq!(default.as_deref(), Some("linux"));
        assert_eq!(timeout, Some(5000)); // 50 ds = 5000 cs
        assert_eq!(prompt, Some(true));
        assert_eq!(cfg.entries.len(), 2);
        assert_eq!(cfg.entries[0].kernel.as_deref(), Some("/boot/vmlinuz"));
        assert_eq!(cfg.entries[0].initrd, vec!["/boot/initrd.img"]);
        assert_eq!(display_name(&cfg.entries[0]), "Linux 6.1");
    }

    #[test]
    fn append_validation() {
        let v = validate_append("root=/dev/sda1 ro quiet");
        assert!(v.is_empty());
        let v2 = validate_append("ro quiet");
        assert!(v2.iter().any(|x| x.contains("no root=")));
    }

    #[test]
    fn default_fallback() {
        let cfg = parse("LABEL a\nAPPEND x\n");
        assert_eq!(default_entry(&cfg).unwrap().label, "a");
    }
}
