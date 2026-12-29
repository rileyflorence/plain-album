use serde::Serialize;

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct SystemTheme {
    pub dark: bool,
    pub bg: String,
    pub panel: String,
    pub fg: String,
    pub mid: String,
    pub muted: String,
    pub soft: String,
    pub rule: String,
    pub accent: String,
    pub accent_fg: String,
    pub tint: String,
    pub rail: String,
}

#[cfg(windows)]
mod windows;
#[cfg(windows)]
pub use windows::*;

#[cfg(target_os = "linux")]
mod linux;
#[cfg(target_os = "linux")]
pub use linux::*;
