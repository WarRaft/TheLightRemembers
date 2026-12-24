//! Размер окна при запуске. На Windows `miniquad` заводит окно в точках экрана и забывает про масштаб:
//! при 200% оно вдвое меньше задуманного, и панели в нём тесно.

/// Каким окно задумано, в точках при масштабе 100%.
pub const SIZE: (i32, i32) = (1280, 800);

/// Окно задуманного размера посреди свободного места на экране.
#[cfg(windows)]
pub fn fit() {
    use macroquad::miniquad::window;

    const WORK_AREA: u32 = 0x30;
    #[link(name = "user32")]
    unsafe extern "system" {
        fn SystemParametersInfoW(action: u32, size: u32, out: *mut [i32; 4], change: u32) -> i32;
    }
    let mut area = [0; 4];
    // SAFETY: по этому запросу система пишет ровно четыре числа: левый, верхний, правый и нижний край.
    if unsafe { SystemParametersInfoW(WORK_AREA, 0, &mut area, 0) } == 0 {
        return;
    }
    let ([x, y], [w, h]) = place(area, window::dpi_scale());
    window::set_window_size(w, h);
    window::set_window_position(x, y);
}

#[cfg(not(windows))]
pub fn fit() {}

/// Где встать окну и какого размера ему быть внутри рамки, чтобы целиком влезть в свободное место.
#[cfg(any(windows, test))]
fn place([left, top, right, bottom]: [i32; 4], scale: f32) -> ([u32; 2], [u32; 2]) {
    /// Рамка с заголовком, с небольшим запасом.
    const FRAME: (f32, f32) = (20.0, 44.0);
    let along = |from: i32, to: i32, want: i32, frame: f32| {
        let (room, frame) = ((to - from) as f32, frame * scale);
        let size = (want as f32 * scale).min(room - frame).max(1.0);
        ((from as f32 + (room - frame - size) / 2.0).max(0.0) as u32, size as u32)
    };
    let (x, w) = along(left, right, SIZE.0, FRAME.0);
    let (y, h) = along(top, bottom, SIZE.1, FRAME.1);
    ([x, y], [w, h])
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Окно растёт с масштабом экрана, но панель внизу не уезжает за край.
    #[test]
    fn window_grows_with_the_scale_but_stays_on_screen() {
        assert_eq!(place([0, 0, 3840, 2064], 2.0).1, [2560, 1600]);
        assert_eq!(place([0, 0, 1920, 1040], 1.0).1, [1280, 800]);
        for (area, scale) in [([0, 0, 1920, 1008], 1.5), ([0, 0, 1366, 728], 1.0), ([60, 0, 2880, 1704], 2.0)] {
            let ([x, y], [w, h]) = place(area, scale);
            assert!(x as i32 >= area[0] && y as i32 >= area[1], "{area:?}");
            assert!((x + w) as i32 <= area[2] && (y + h) as f32 + 32.0 * scale <= area[3] as f32, "{area:?}");
        }
    }
}
