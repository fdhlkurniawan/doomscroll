use std::mem::size_of;

use windows::Win32::UI::Input::KeyboardAndMouse::{
    SendInput, INPUT, INPUT_0, INPUT_MOUSE, MOUSEEVENTF_ABSOLUTE, MOUSEEVENTF_LEFTDOWN,
    MOUSEEVENTF_LEFTUP, MOUSEEVENTF_MOVE, MOUSEEVENTF_RIGHTDOWN, MOUSEEVENTF_RIGHTUP,
    MOUSEEVENTF_WHEEL, MOUSEINPUT,
};
use windows::Win32::UI::WindowsAndMessaging::{GetSystemMetrics, SM_CXSCREEN, SM_CYSCREEN};

use crate::gesture::fsm::ClickButton;

pub trait InputInjector: Send {
    fn move_relative(&mut self, dx_norm: f32, dy_norm: f32);
    fn move_absolute(&mut self, x_norm: f32, y_norm: f32);
    fn click(&mut self, button: ClickButton);
    fn scroll_delta(&mut self, dy_px: f32);
    fn tick_scroll_inertia(&mut self, dt_sec: f32);
    fn reset_inertia(&mut self);
}

fn send_mouse_input(mi: MOUSEINPUT) {
    let input = INPUT {
        r#type: INPUT_MOUSE,
        Anonymous: INPUT_0 { mi },
    };
    unsafe {
        let _ = SendInput(&[input], size_of::<INPUT>() as i32);
    }
}

/// Real Windows `SendInput` mouse injector with sub-pixel & inertial scroll accumulators.
pub struct Win32InputInjector {
    screen_w: f32,
    screen_h: f32,
    acc_x: f32,
    acc_y: f32,
    scroll_vel: f32,
    scroll_acc: f32,
    pub scroll_gain: f32,
    pub scroll_decay_60hz: f32,
}

impl Default for Win32InputInjector {
    fn default() -> Self {
        Self::new()
    }
}

impl Win32InputInjector {
    pub fn new() -> Self {
        let (w, h) = unsafe {
            (
                GetSystemMetrics(SM_CXSCREEN).max(1) as f32,
                GetSystemMetrics(SM_CYSCREEN).max(1) as f32,
            )
        };
        Self {
            screen_w: w,
            screen_h: h,
            acc_x: 0.0,
            acc_y: 0.0,
            scroll_vel: 0.0,
            scroll_acc: 0.0,
            scroll_gain: 3.2,
            scroll_decay_60hz: 0.88,
        }
    }
}

impl InputInjector for Win32InputInjector {
    fn move_relative(&mut self, dx_norm: f32, dy_norm: f32) {
        self.acc_x += dx_norm * self.screen_w;
        self.acc_y += dy_norm * self.screen_h;
        let ix = self.acc_x.trunc() as i32;
        let iy = self.acc_y.trunc() as i32;
        if ix == 0 && iy == 0 {
            return;
        }
        self.acc_x -= ix as f32;
        self.acc_y -= iy as f32;
        send_mouse_input(MOUSEINPUT {
            dx: ix,
            dy: iy,
            mouseData: 0,
            dwFlags: MOUSEEVENTF_MOVE,
            time: 0,
            dwExtraInfo: 0,
        });
    }

    fn move_absolute(&mut self, x_norm: f32, y_norm: f32) {
        let ax = (x_norm.clamp(0.0, 1.0) * 65535.0).round() as i32;
        let ay = (y_norm.clamp(0.0, 1.0) * 65535.0).round() as i32;
        send_mouse_input(MOUSEINPUT {
            dx: ax,
            dy: ay,
            mouseData: 0,
            dwFlags: MOUSEEVENTF_MOVE | MOUSEEVENTF_ABSOLUTE,
            time: 0,
            dwExtraInfo: 0,
        });
    }

    fn click(&mut self, button: ClickButton) {
        let (down, up) = match button {
            ClickButton::Left => (MOUSEEVENTF_LEFTDOWN, MOUSEEVENTF_LEFTUP),
            ClickButton::Right => (MOUSEEVENTF_RIGHTDOWN, MOUSEEVENTF_RIGHTUP),
        };
        send_mouse_input(MOUSEINPUT {
            dx: 0,
            dy: 0,
            mouseData: 0,
            dwFlags: down,
            time: 0,
            dwExtraInfo: 0,
        });
        send_mouse_input(MOUSEINPUT {
            dx: 0,
            dy: 0,
            mouseData: 0,
            dwFlags: up,
            time: 0,
            dwExtraInfo: 0,
        });
    }

    fn scroll_delta(&mut self, dy_px: f32) {
        // Negative dy_px (hand moving up) scrolls content down -> negative wheel delta
        self.scroll_vel = self.scroll_vel * 0.45 + dy_px * self.scroll_gain;
    }

    fn tick_scroll_inertia(&mut self, dt_sec: f32) {
        if self.scroll_vel.abs() <= 0.25 {
            self.scroll_vel = 0.0;
            return;
        }
        let frames_60 = (dt_sec * 60.0).clamp(0.1, 4.0);
        // Scale to Win32 WHEEL_DELTA units (120 = 1 notch)
        self.scroll_acc += self.scroll_vel * frames_60 * 1.4;
        let wheel = self.scroll_acc.trunc() as i32;
        if wheel != 0 {
            self.scroll_acc -= wheel as f32;
            send_mouse_input(MOUSEINPUT {
                dx: 0,
                dy: 0,
                mouseData: wheel as u32,
                dwFlags: MOUSEEVENTF_WHEEL,
                time: 0,
                dwExtraInfo: 0,
            });
        }
        self.scroll_vel *= self.scroll_decay_60hz.powf(frames_60);
    }

    fn reset_inertia(&mut self) {
        self.scroll_vel = 0.0;
        self.scroll_acc = 0.0;
    }
}

/// Non-invasive recorder for unit tests.
#[derive(Default)]
pub struct DryRunInputInjector {
    pub screen_w: f32,
    pub screen_h: f32,
    acc_x: f32,
    acc_y: f32,
    scroll_vel: f32,
    pub moves_px: Vec<(i32, i32)>,
    pub clicks: Vec<ClickButton>,
    pub wheel_events: Vec<i32>,
}

impl DryRunInputInjector {
    pub fn new(screen_w: f32, screen_h: f32) -> Self {
        Self {
            screen_w,
            screen_h,
            ..Self::default()
        }
    }
}

impl InputInjector for DryRunInputInjector {
    fn move_relative(&mut self, dx_norm: f32, dy_norm: f32) {
        self.acc_x += dx_norm * self.screen_w;
        self.acc_y += dy_norm * self.screen_h;
        let ix = self.acc_x.trunc() as i32;
        let iy = self.acc_y.trunc() as i32;
        if ix != 0 || iy != 0 {
            self.acc_x -= ix as f32;
            self.acc_y -= iy as f32;
            self.moves_px.push((ix, iy));
        }
    }

    fn move_absolute(&mut self, x_norm: f32, y_norm: f32) {
        let ax = (x_norm.clamp(0.0, 1.0) * 65535.0).round() as i32;
        let ay = (y_norm.clamp(0.0, 1.0) * 65535.0).round() as i32;
        self.moves_px.push((ax, ay));
    }

    fn click(&mut self, button: ClickButton) {
        self.clicks.push(button);
    }

    fn scroll_delta(&mut self, dy_px: f32) {
        self.scroll_vel = self.scroll_vel * 0.45 + dy_px * 3.2;
    }

    fn tick_scroll_inertia(&mut self, dt_sec: f32) {
        if self.scroll_vel.abs() <= 0.25 {
            self.scroll_vel = 0.0;
            return;
        }
        let frames_60 = (dt_sec * 60.0).clamp(0.1, 4.0);
        let wheel = (self.scroll_vel * frames_60 * 1.4).trunc() as i32;
        if wheel != 0 {
            self.wheel_events.push(wheel);
        }
        self.scroll_vel *= 0.88f32.powf(frames_60);
    }

    fn reset_inertia(&mut self) {
        self.scroll_vel = 0.0;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn accumulates_subpixel_relative_moves_and_decays_scroll_inertia() {
        let mut inj = DryRunInputInjector::new(1000.0, 1000.0);
        // Three 0.4 px steps -> emits 1 px on third call
        inj.move_relative(0.0004, 0.0);
        inj.move_relative(0.0004, 0.0);
        assert!(inj.moves_px.is_empty());
        inj.move_relative(0.0004, 0.0);
        assert_eq!(inj.moves_px, vec![(1, 0)]);

        inj.click(ClickButton::Left);
        assert_eq!(inj.clicks, vec![ClickButton::Left]);

        inj.scroll_delta(20.0);
        inj.tick_scroll_inertia(1.0 / 60.0);
        assert_eq!(inj.wheel_events.len(), 1);
        assert!(inj.wheel_events[0] > 0);
        inj.reset_inertia();
        inj.tick_scroll_inertia(1.0 / 60.0);
        assert_eq!(inj.wheel_events.len(), 1);
    }
}
