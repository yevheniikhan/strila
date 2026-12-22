//! Системні шрифти (Windows: C:\Windows\Fonts) + запасні шрифти egui.
use egui::{FontData, FontDefinitions, FontFamily};
use std::path::PathBuf;
use std::sync::Arc;

/// (назва, звичайний файл, жирний файл)
const CANDIDATES: &[(&str, &[&str], &[&str])] = &[
    ("Segoe UI", &["segoeui.ttf"], &["segoeuib.ttf"]),
    ("Segoe UI Semibold", &["seguisb.ttf"], &["segoeuib.ttf"]),
    ("Arial", &["arial.ttf", "LiberationSans-Regular.ttf"], &["arialbd.ttf", "LiberationSans-Bold.ttf"]),
    ("Calibri", &["calibri.ttf"], &["calibrib.ttf"]),
    ("Verdana", &["verdana.ttf"], &["verdanab.ttf"]),
    ("Tahoma", &["tahoma.ttf"], &["tahomabd.ttf"]),
    ("Georgia", &["georgia.ttf"], &["georgiab.ttf"]),
    ("Times New Roman", &["times.ttf"], &["timesbd.ttf"]),
    ("Consolas", &["consola.ttf"], &["consolab.ttf"]),
    ("DejaVu Sans", &["DejaVuSans.ttf"], &["DejaVuSans-Bold.ttf"]),
    ("Noto Sans", &["NotoSans-Regular.ttf"], &["NotoSans-Bold.ttf"]),
];

const SYMBOL_FILES: &[&str] = &["seguisym.ttf", "DejaVuSans.ttf"];
const LAST_RESORT: &[&str] = &["seguiemj.ttf"];

fn font_dirs() -> Vec<PathBuf> {
    let mut v = Vec::new();
    if cfg!(windows) {
        let win = std::env::var("WINDIR").unwrap_or_else(|_| "C:\\Windows".into());
        v.push(PathBuf::from(win).join("Fonts"));
        if let Some(local) = dirs::data_local_dir() {
            v.push(local.join("Microsoft").join("Windows").join("Fonts"));
        }
    } else {
        for d in ["/usr/share/fonts/truetype/dejavu", "/usr/share/fonts/truetype/dejavu/", "/usr/share/fonts/truetype/liberation", "/usr/share/fonts/truetype/noto",
                  "/usr/share/fonts/truetype/msttcorefonts", "/usr/share/fonts/TTF"] {
            v.push(PathBuf::from(d));
        }
    }
    v
}

fn read_font(files: &[&str]) -> Option<Vec<u8>> {
    for d in font_dirs() {
        for f in files {
            let p = d.join(f);
            if let Ok(b) = std::fs::read(&p) {
                return Some(b);
            }
        }
    }
    None
}

pub struct LoadedFonts {
    pub names: Vec<String>,
}

pub fn bold_family(name: &str) -> String {
    format!("{name} Bold")
}

/// Встановлює шрифти й повертає список доступних назв для субтитрів.
pub fn install(ctx: &egui::Context) -> LoadedFonts {
    let mut defs = FontDefinitions::default();
    let default_prop = defs.families.get(&FontFamily::Proportional).cloned().unwrap_or_default();
    let mut symbols = Vec::new();
    for f in SYMBOL_FILES {
        if let Some(b) = read_font(&[f]) {
            let key = format!("sym:{f}");
            defs.font_data.insert(key.clone(), Arc::new(FontData::from_owned(b)));
            symbols.push(key);
        }
    }
    // кольорові емодзі Windows — в самому кінці (після шрифтів egui з монохромними іконками)
    let mut last = Vec::new();
    for f in LAST_RESORT {
        if let Some(b) = read_font(&[f]) {
            let key = format!("last:{f}");
            defs.font_data.insert(key.clone(), Arc::new(FontData::from_owned(b)));
            last.push(key);
        }
    }
    let default_prop: Vec<String> = default_prop.into_iter().chain(last.into_iter()).collect();
    let mut names = Vec::new();
    for (name, reg, bold) in CANDIDATES {
        let Some(r) = read_font(reg) else { continue };
        let rk = format!("{name}:regular");
        defs.font_data.insert(rk.clone(), Arc::new(FontData::from_owned(r)));
        let mut fam = vec![rk.clone()];
        fam.extend(symbols.iter().cloned());
        fam.extend(default_prop.iter().cloned());
        defs.families.insert(FontFamily::Name((*name).into()), fam.clone());
        let bk = if let Some(b) = read_font(bold) {
            let k = format!("{name}:bold");
            defs.font_data.insert(k.clone(), Arc::new(FontData::from_owned(b)));
            k
        } else {
            rk.clone()
        };
        let mut bfam = vec![bk];
        bfam.extend(symbols.iter().cloned());
        bfam.extend(default_prop.iter().cloned());
        defs.families.insert(FontFamily::Name(bold_family(name).into()), bfam);
        names.push(name.to_string());
    }
    // інтерфейс: вбудований Inter (SIL OFL 1.1, з кирилицею) у трьох накресленнях, як у Linear:
    // звичайний для тексту, Medium для підписів і активних пунктів, SemiBold для заголовків
    for (k, bytes) in [("inter:regular", &include_bytes!("../../assets/fonts/Inter-Regular.ttf")[..]),
                       ("inter:medium", &include_bytes!("../../assets/fonts/Inter-Medium.ttf")[..]),
                       ("inter:semibold", &include_bytes!("../../assets/fonts/Inter-SemiBold.ttf")[..])] {
        let mut fd = FontData::from_static(bytes);
        // Inter сидить трохи високо в egui: зсув униз вирівнює текст і іконки по центру
        fd.tweak.y_offset_factor = 0.02;
        defs.font_data.insert(k.into(), Arc::new(fd));
    }
    let fam = |main: &str| {
        let mut v = vec![main.to_string()];
        v.extend(symbols.iter().cloned());
        v.extend(default_prop.iter().cloned());
        v
    };
    defs.families.insert(FontFamily::Proportional, fam("inter:regular"));
    defs.families.insert(FontFamily::Name("ui-semibold".into()), fam("inter:medium"));
    defs.families.insert(FontFamily::Name("ui-bold".into()), fam("inter:semibold"));
    defs.families.insert(FontFamily::Name("Inter".into()), fam("inter:regular"));
    defs.families.insert(FontFamily::Name(bold_family("Inter").into()), fam("inter:semibold"));
    names.insert(0, "Inter".to_string());
    // моноширинний: JetBrains Mono (SIL OFL 1.1) для часу, клавіш і кодів
    defs.font_data.insert("mono:main".into(), Arc::new(FontData::from_static(include_bytes!("../../assets/fonts/JetBrainsMono-Regular.ttf"))));
    let mut m = vec!["mono:main".to_string()];
    m.extend(symbols.iter().cloned());
    m.extend(defs.families.get(&FontFamily::Monospace).cloned().unwrap_or_default());
    defs.families.insert(FontFamily::Monospace, m);
    // піксельний шрифт для схеми етапів (Press Start 2P, SIL OFL 1.1, кирилиця включно)
    defs.font_data.insert("pixel:main".into(), Arc::new(FontData::from_static(include_bytes!("../../assets/fonts/PressStart2P-Regular.ttf"))));
    let mut px = vec!["pixel:main".to_string()];
    px.extend(defs.families.get(&FontFamily::Monospace).cloned().unwrap_or_default());
    defs.families.insert(FontFamily::Name("pixel".into()), px);
    if names.is_empty() {
        names.push("Default".into());
        defs.families.insert(FontFamily::Name("Default".into()), default_prop.clone());
        defs.families.insert(FontFamily::Name(bold_family("Default").into()), default_prop);
    }
    ctx.set_fonts(defs);
    LoadedFonts { names }
}

pub fn family_for(names: &[String], name: &str, bold: bool) -> FontFamily {
    let n = if names.iter().any(|x| x == name) { name.to_string() } else { names.first().cloned().unwrap_or_default() };
    if n.is_empty() {
        return FontFamily::Proportional;
    }
    FontFamily::Name(if bold { bold_family(&n) } else { n }.into())
}
