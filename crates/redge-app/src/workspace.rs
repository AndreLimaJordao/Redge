use std::path::PathBuf;

#[cfg(windows)]
pub fn pick(extension: &str, save: bool) -> Option<String> {
    use windows_sys::Win32::UI::Controls::Dialogs::{
        GetOpenFileNameW, GetSaveFileNameW, OFN_EXPLORER, OFN_FILEMUSTEXIST, OFN_NOCHANGEDIR,
        OFN_OVERWRITEPROMPT, OFN_PATHMUSTEXIST, OPENFILENAMEW,
    };
    use windows_sys::Win32::UI::Input::KeyboardAndMouse::GetActiveWindow;
    let filter: Vec<u16> = format!("{extension} (*.{extension})\0*.{extension}\0\0")
        .encode_utf16()
        .collect();
    let default_extension: Vec<u16> = format!("{extension}\0").encode_utf16().collect();
    let mut buffer = vec![0u16; 32768];
    // The buffers live until the synchronous Windows dialog returns.
    unsafe {
        let mut dialog = OPENFILENAMEW {
            lStructSize: std::mem::size_of::<OPENFILENAMEW>() as u32,
            hwndOwner: GetActiveWindow(),
            lpstrFilter: filter.as_ptr(),
            lpstrFile: buffer.as_mut_ptr(),
            nMaxFile: buffer.len() as u32,
            lpstrDefExt: default_extension.as_ptr(),
            Flags: OFN_NOCHANGEDIR
                | OFN_PATHMUSTEXIST
                | OFN_EXPLORER
                | if save {
                    OFN_OVERWRITEPROMPT
                } else {
                    OFN_FILEMUSTEXIST
                },
            ..Default::default()
        };
        let accepted = if save {
            GetSaveFileNameW(&mut dialog)
        } else {
            GetOpenFileNameW(&mut dialog)
        };
        if accepted == 0 {
            return None;
        }
    }
    let end = buffer.iter().position(|&unit| unit == 0)?;
    String::from_utf16(&buffer[..end]).ok()
}

#[cfg(not(windows))]
pub fn pick(_: &str, _: bool) -> Option<String> {
    None
}

#[derive(Clone, Copy, PartialEq, Eq, serde::Deserialize, serde::Serialize)]
pub enum Typeface {
    Interface,
    Monospace,
    Segoe,
    Cascadia,
}

impl Typeface {
    pub fn family(self) -> eframe::egui::FontFamily {
        use eframe::egui::FontFamily;
        match self {
            Self::Interface => FontFamily::Proportional,
            Self::Monospace => FontFamily::Monospace,
            Self::Segoe => FontFamily::Name("Segoe UI".into()),
            Self::Cascadia => FontFamily::Name("Cascadia Code".into()),
        }
    }
}

pub fn install_fonts(ctx: &eframe::egui::Context) {
    use eframe::egui::{FontData, FontDefinitions, FontFamily};
    let mut fonts = FontDefinitions::default();
    let folder = std::env::var_os("WINDIR").map(|root| PathBuf::from(root).join("Fonts"));
    for (face, file, fallback) in [
        (Typeface::Segoe, "segoeui.ttf", FontFamily::Proportional),
        (
            Typeface::Cascadia,
            "CascadiaCode.ttf",
            FontFamily::Monospace,
        ),
    ] {
        let mut names = fonts.families.get(&fallback).cloned().unwrap_or_default();
        if let Some(bytes) = folder
            .as_ref()
            .and_then(|dir| std::fs::read(dir.join(file)).ok())
        {
            fonts
                .font_data
                .insert(file.into(), FontData::from_owned(bytes).into());
            names.insert(0, file.into());
        }
        fonts.families.insert(face.family(), names);
    }
    ctx.set_fonts(fonts);
}

#[derive(Clone, Copy, PartialEq, Eq, serde::Deserialize, serde::Serialize)]
pub enum Theme {
    Dark,
    Light,
    System,
}

#[derive(Clone, PartialEq, serde::Deserialize, serde::Serialize)]
#[serde(default)]
pub struct Preferences {
    pub portuguese: bool,
    pub theme: Theme,
    pub font: Typeface,
    pub size: f32,
}

impl Default for Preferences {
    fn default() -> Self {
        Self {
            portuguese: true,
            theme: Theme::Dark,
            font: Typeface::Interface,
            size: 14.,
        }
    }
}

impl Preferences {
    fn path() -> Option<PathBuf> {
        let root =
            std::env::var_os("LOCALAPPDATA").or_else(|| std::env::var_os("XDG_CONFIG_HOME"))?;
        Some(
            PathBuf::from(root)
                .join("Redge Studio")
                .join("preferences.json"),
        )
    }

    pub fn load() -> Self {
        Self::path()
            .and_then(|p| std::fs::read(p).ok())
            .and_then(|bytes| serde_json::from_slice::<Self>(&bytes).ok())
            .map(|mut prefs| {
                prefs.size = prefs.size.clamp(11., 21.);
                prefs
            })
            .unwrap_or_default()
    }

    pub fn save(&self) -> anyhow::Result<()> {
        let path = Self::path().ok_or_else(|| anyhow::anyhow!("Settings folder unavailable"))?;
        if let Some(folder) = path.parent() {
            std::fs::create_dir_all(folder)?;
        }
        std::fs::write(path, serde_json::to_vec_pretty(self)?)?;
        Ok(())
    }
}
