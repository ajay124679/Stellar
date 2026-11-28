//! Terminal output in the Stellar palette.
//!
//! Colour carries meaning, not decoration: ice for identifiers and focus,
//! aurora/ember/rose for state, haze for secondary text. Honours `NO_COLOR`,
//! `--color`, and plain pipes.

use std::fmt::Display;
use std::io::IsTerminal;
use std::sync::OnceLock;

#[derive(Debug, Clone, Copy, PartialEq, Eq, clap::ValueEnum)]
pub enum ColorChoice {
    Auto,
    Always,
    Never,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Depth {
    None,
    Ansi256,
    TrueColor,
}

static DEPTH: OnceLock<Depth> = OnceLock::new();

pub fn init(choice: ColorChoice) {
    let depth = match choice {
        ColorChoice::Never => Depth::None,
        ColorChoice::Auto if std::env::var_os("NO_COLOR").is_some_and(|v| !v.is_empty()) => {
            Depth::None
        }
        ColorChoice::Auto if !std::io::stdout().is_terminal() => Depth::None,
        _ => match std::env::var("COLORTERM").as_deref() {
            Ok("truecolor" | "24bit") => Depth::TrueColor,
            _ => Depth::Ansi256,
        },
    };
    let _ = DEPTH.set(depth);
}

fn depth() -> Depth {
    *DEPTH.get().unwrap_or(&Depth::None)
}

/// (truecolor rgb, 256-colour fallback) — from design/tokens.css.
#[derive(Clone, Copy)]
pub struct Tone((u8, u8, u8), u8);

pub const ICE: Tone = Tone((159, 216, 255), 153);
pub const SNOW: Tone = Tone((238, 243, 251), 255);
pub const MIST: Tone = Tone((163, 173, 194), 248);
pub const HAZE: Tone = Tone((122, 133, 158), 244);
pub const NEBULA: Tone = Tone((138, 124, 240), 141);
pub const AURORA: Tone = Tone((127, 220, 196), 115);
pub const EMBER: Tone = Tone((239, 197, 138), 222);
pub const ROSE: Tone = Tone((239, 143, 159), 211);

pub fn paint(tone: Tone, text: impl Display) -> String {
    match depth() {
        Depth::None => text.to_string(),
        Depth::Ansi256 => format!("\x1b[38;5;{}m{text}\x1b[0m", tone.1),
        Depth::TrueColor => {
            let (r, g, b) = tone.0;
            format!("\x1b[38;2;{r};{g};{b}m{text}\x1b[0m")
        }
    }
}

pub fn bold(text: impl Display) -> String {
    if depth() == Depth::None {
        text.to_string()
    } else {
        format!("\x1b[1m{text}\x1b[22m")
    }
}

/// Uppercase mono-style section label: `CONNECTION`.
pub fn label(text: &str) -> String {
    paint(HAZE, text.to_uppercase())
}

pub fn dot(tone: Tone) -> String {
    paint(tone, "●")
}

/// `  key          value` rows with aligned keys.
pub fn row(key: &str, value: impl Display) {
    println!("  {:<14} {value}", paint(HAZE, key));
}

pub fn heading(title: &str) {
    println!("\n{} {}", paint(NEBULA, "◆"), bold(paint(SNOW, title)));
}

pub fn hint(text: impl Display) {
    println!("  {} {}", paint(ICE, "›"), paint(MIST, text));
}

pub fn warn(text: impl Display) {
    eprintln!("{} {text}", paint(EMBER, "warning:"));
}

pub fn error(text: impl Display) {
    eprintln!("{} {text}", paint(ROSE, "error:"));
}

/// A small static spiral used as the CLI's signature mark.
pub fn mark() -> String {
    let lines = [
        "      .  · ✦ ·  .      ",
        "   ·  .:;+*%@%*+;:.  · ",
        "  .  ;*%@ STELLAR @%*;  ",
        "   · ':;+*%@%*+;:'  .  ",
        "      '  · ✦ ·  '      ",
    ];
    let tones = [HAZE, MIST, ICE, MIST, HAZE];
    lines
        .iter()
        .zip(tones)
        .map(|(l, t)| paint(t, l))
        .collect::<Vec<_>>()
        .join("\n")
}
