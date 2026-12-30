use std::mem::size_of;

use windows::Win32::UI::Input::KeyboardAndMouse::{
    SendInput, INPUT, INPUT_0, INPUT_KEYBOARD, INPUT_MOUSE, KEYBDINPUT, KEYEVENTF_KEYUP,
    MOUSEEVENTF_ABSOLUTE, MOUSEEVENTF_LEFTDOWN, MOUSEEVENTF_LEFTUP, MOUSEEVENTF_MOVE,
    MOUSEEVENTF_RIGHTDOWN, MOUSEEVENTF_RIGHTUP, MOUSEEVENTF_WHEEL, MOUSEINPUT, VIRTUAL_KEY,
    VK_DOWN, VK_LEFT, VK_MEDIA_NEXT_TRACK, VK_MEDIA_PREV_TRACK, VK_RIGHT, VK_UP,
};

use crate::gesture::fsm::ClickButton;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum KeyAction {
    Up,
    Down,
    Left,
    Right,
    MediaNext,
    MediaPrev,
}

pub trait InputInjector: Send {
    fn move_relative_px(&mut self, dx: i32, dy: i32);
    fn move_absolute(&mut self, x_norm: f32, y_norm: f32);
    fn click(&mut self, button: ClickButton);
    fn send_key(&mut self, action: KeyAction);
    fn scroll_delta(&mut self, dy_px: f32);
    fn scroll_wheel_raw(&mut self, wheel_delta: i32);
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

fn send_vk_tap(vk: VIRTUAL_KEY) {
    let down = INPUT {
        r#type: INPUT_KEYBOARD,
        Anonymous: INPUT_0 {
            ki: KEYBDINPUT {
                wVk: vk,
                wScan: 0,
                dwFlags: Default::default(),
                time: 0,
                dwExtraInfo: 0,
            },
        },
    };
    let up = INPUT {
        r#type: INPUT_KEYBOARD,
        Anonymous: INPUT_0 {
            ki: KEYBDINPUT {
                wVk: vk,
                wScan: 0,
                dwFlags: KEYEVENTF_KEYUP,
                time: 0,
                dwExtraInfo: 0,
            },
        },
    };
    unsafe {
        let _ = SendInput(&[down, up], size_of::<INPUT>() as i32);
    }
}

/// Real Windows `SendInput` mouse + keyboard injector with inertial scroll accumulator.
pub struct Win32InputInjector {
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
        Self {
            scroll_vel: 0.0,
            scroll_acc: 0.0,
            scroll_gain: 3.2,
            scroll_decay_60hz: 0.88,
        }
    }
}

impl InputInjector for Win32InputInjector {
    fn move_relative_px(&mut self, dx: i32, dy: i32) {
        if dx == 0 && dy == 0 {
            return;
        }
        send_mouse_input(MOUSEINPUT {
            dx,
            dy,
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

    fn send_key(&mut self, action: KeyAction) {
        let vk = match action {
            KeyAction::Up => VK_UP,
            KeyAction::Down => VK_DOWN,
            KeyAction::Left => VK_LEFT,
            KeyAction::Right => VK_RIGHT,
            KeyAction::MediaNext => VK_MEDIA_NEXT_TRACK,
            KeyAction::MediaPrev => VK_MEDIA_PREV_TRACK,
        };
        send_vk_tap(vk);
    }

    fn scroll_delta(&mut self, dy_px: f32) {
        self.scroll_vel = self.scroll_vel * 0.45 + dy_px * self.scroll_gain;
    }

    fn scroll_wheel_raw(&mut self, wheel_delta: i32) {
        if wheel_delta == 0 {
            return;
        }
        send_mouse_input(MOUSEINPUT {
            dx: 0,
            dy: 0,
            mouseData: wheel_delta as u32,
            dwFlags: MOUSEEVENTF_WHEEL,
            time: 0,
            dwExtraInfo: 0,
        });
    }

    fn tick_scroll_inertia(&mut self, dt_sec: f32) {
        if self.scroll_vel.abs() <= 0.25 {
            self.scroll_vel = 0.0;
            return;
        }
        let frames_60 = (dt_sec * 60.0).clamp(0.1, 4.0);
        self.scroll_acc += self.scroll_vel * frames_60 * 1.4;
        let wheel = self.scroll_acc.trunc() as i32;
        if wheel != 0 {
            self.scroll_acc -= wheel as f32;
            self.scroll_wheel_raw(wheel);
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
    scroll_vel: f32,
    pub moves_px: Vec<(i32, i32)>,
    pub clicks: Vec<ClickButton>,
    pub keys: Vec<KeyAction>,
    pub wheel_events: Vec<i32>,
}

impl InputInjector for DryRunInputInjector {
    fn move_relative_px(&mut self, dx: i32, dy: i32) {
        if dx != 0 || dy != 0 {
            self.moves_px.push((dx, dy));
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

    fn send_key(&mut self, action: KeyAction) {
        self.keys.push(action);
    }

    fn scroll_delta(&mut self, dy_px: f32) {
        self.scroll_vel = self.scroll_vel * 0.45 + dy_px * 3.2;
    }

    fn scroll_wheel_raw(&mut self, wheel_delta: i32) {
        if wheel_delta != 0 {
            self.wheel_events.push(wheel_delta);
        }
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
    fn records_px_moves_keys_and_scroll_inertia() {
        let mut inj = DryRunInputInjector::default();
        inj.move_relative_px(5, -3);
        assert_eq!(inj.moves_px, vec![(5, -3)]);

        inj.click(ClickButton::Left);
        inj.send_key(KeyAction::Down);
        assert_eq!(inj.clicks, vec![ClickButton::Left]);
        assert_eq!(inj.keys, vec![KeyAction::Down]);

        inj.scroll_delta(20.0);
        inj.tick_scroll_inertia(1.0 / 60.0);
        assert_eq!(inj.wheel_events.len(), 1);
        assert!(inj.wheel_events[0] > 0);

        inj.scroll_wheel_raw(-120);
        assert_eq!(inj.wheel_events[1], -120);

        inj.reset_inertia();
        inj.tick_scroll_inertia(1.0 / 60.0);
        assert_eq!(inj.wheel_events.len(), 2);
    }
}
