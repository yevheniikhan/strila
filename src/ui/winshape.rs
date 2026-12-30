//! Форма маленьких вікон на Windows (пігулка, підказки).
//!
//! Прозорість вікон OpenGL на Windows залежить від драйвера: на частині відеокарт (особливо з кількома моніторами)
//! прозорі пікселі виходять чорними, і довкола пігулки видно чорний прямокутник. Тому на Windows вікну задається
//! форма (регіон) з округлених прямокутників того, що справді намальовано: поза ними система вікна не показує
//! зовсім, хоч би що там було в буфері. На інших системах прозорість працює, і цей модуль нічого не робить.

use egui::Rect;

/// Задає вікну з цим заголовком форму з округлених прямокутників (у точках egui від лівого верхнього кута вікна).
/// Повторні виклики з тією самою формою нічого не роблять.
pub fn apply(title: &str, shapes: &[(Rect, f32)], ppp: f32) {
    #[cfg(windows)]
    imp::apply(title, shapes, ppp);
    #[cfg(not(windows))]
    let _ = (title, shapes, ppp);
}

/// Ключ форми в пікселях: щоб не перебудовувати регіон без потреби.
#[cfg_attr(not(windows), allow(dead_code))]
pub fn key(shapes: &[(Rect, f32)], ppp: f32) -> Vec<[i32; 5]> {
    shapes.iter().filter(|(r, _)| r.width() > 0.5 && r.height() > 0.5).map(|(r, rad)| {
        [(r.min.x * ppp).floor() as i32, (r.min.y * ppp).floor() as i32, (r.max.x * ppp).ceil() as i32,
         (r.max.y * ppp).ceil() as i32, (rad * ppp).round() as i32]
    }).collect()
}

#[cfg(windows)]
#[allow(unsafe_code)]
mod imp {
    use super::*;
    use std::collections::HashMap;
    use std::sync::Mutex;

    #[link(name = "user32")]
    unsafe extern "system" {
        fn FindWindowW(class: *const u16, name: *const u16) -> isize;
        fn SetWindowRgn(hwnd: isize, rgn: isize, redraw: i32) -> i32;
    }
    #[link(name = "gdi32")]
    unsafe extern "system" {
        fn CreateRoundRectRgn(x1: i32, y1: i32, x2: i32, y2: i32, w: i32, h: i32) -> isize;
        fn CombineRgn(dst: isize, a: isize, b: isize, mode: i32) -> i32;
        fn DeleteObject(h: isize) -> i32;
    }
    const RGN_OR: i32 = 2;

    static LAST: Mutex<Option<HashMap<String, Vec<[i32; 5]>>>> = Mutex::new(None);

    pub fn apply(title: &str, shapes: &[(Rect, f32)], ppp: f32) {
        let k = key(shapes, ppp);
        if k.is_empty() {
            return;
        }
        {
            let mut g = LAST.lock().unwrap();
            let m = g.get_or_insert_with(HashMap::new);
            if m.get(title) == Some(&k) {
                return;
            }
            m.insert(title.to_string(), k.clone());
        }
        let wide: Vec<u16> = title.encode_utf16().chain(std::iter::once(0)).collect();
        unsafe {
            let hwnd = FindWindowW(std::ptr::null(), wide.as_ptr());
            if hwnd == 0 {
                // вікно ще не створене: спробуємо на наступному кадрі
                LAST.lock().unwrap().as_mut().map(|m| m.remove(title));
                return;
            }
            let mut rgn = 0isize;
            for [x1, y1, x2, y2, r] in k {
                // +1: межа регіону не включає правий і нижній край
                let one = CreateRoundRectRgn(x1, y1, x2 + 1, y2 + 1, r * 2, r * 2);
                if one == 0 { continue; }
                if rgn == 0 {
                    rgn = one;
                } else {
                    CombineRgn(rgn, rgn, one, RGN_OR);
                    DeleteObject(one);
                }
            }
            if rgn != 0 && SetWindowRgn(hwnd, rgn, 1) == 0 {
                // регіон не прийнято: він лишився нашим
                DeleteObject(rgn);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn key_scales_and_skips_empty() {
        let r = Rect::from_min_max(egui::pos2(10.2, 5.0), egui::pos2(50.0, 25.5));
        let k = key(&[(r, 8.0), (Rect::NOTHING, 2.0)], 1.5);
        assert_eq!(k, vec![[15, 7, 75, 39, 12]]);
    }
}
