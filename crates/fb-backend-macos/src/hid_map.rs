// HID usage to evdev, extracted from iLand inputd.c
// revision fb5e04a94824e60b4fd1a0e6738bf9cc1f30136c.
// Synthetic mapping only. This file does not open a HID device.

const KEY_A: i32 = 30;
const KEY_ENTER: i32 = 28;
const KEY_ESC: i32 = 1;
const KEY_BACKSPACE: i32 = 14;
const KEY_UP: i32 = 103;
const KEY_DOWN: i32 = 108;
const KEY_LEFT: i32 = 105;
const KEY_RIGHT: i32 = 106;
const KEY_PAGEUP: i32 = 104;
const KEY_PAGEDOWN: i32 = 109;
const KEY_HOME: i32 = 102;
const KEY_END: i32 = 107;
const KEY_DELETE: i32 = 111;
const KEY_SEARCH: i32 = 217;
const BTN_LEFT: i32 = 0x110;

const HID_PAGE_KEYBOARD: u32 = 0x07;
const HID_PAGE_CONSUMER: u32 = 0x0C;
const HID_PAGE_GENERIC_DESKTOP: u32 = 0x01;
const HID_PAGE_BUTTON: u32 = 0x09;
const HID_PAGE_APPLE_TOPCASE: u32 = 0x00FF;
const HID_PAGE_APPLE_VENDOR_KB: u32 = 0xFF01;
const HID_USAGE_APPLE_FN: u32 = 0x03;

fn fn_key(page: u32, usage: u32) -> bool {
    usage == HID_USAGE_APPLE_FN
        && (page == HID_PAGE_KEYBOARD
            || page == HID_PAGE_APPLE_VENDOR_KB
            || page == HID_PAGE_APPLE_TOPCASE)
}

/// Keyboard page entries that inputd.c stores in `hid_to_evdev`.
fn keyboard_usage(usage: u32) -> i32 {
    match usage {
        0x04 => KEY_A,
        0x28 => KEY_ENTER,
        0x29 => KEY_ESC,
        0x2A => KEY_BACKSPACE,
        0x4F => KEY_RIGHT,
        0x50 => KEY_LEFT,
        0x51 => KEY_DOWN,
        0x52 => KEY_UP,
        _ => 0,
    }
}

/// Same decisions as `hid_usage_to_evdev` for the usages this module covers.
/// Unlisted keyboard usages return 0 here. They are not claimed as a full table.
pub fn hid_usage_to_evdev(page: u32, usage: u32) -> i32 {
    let page = page & 0xFFFF;
    let usage = usage & 0xFFFF;
    if fn_key(page, usage) {
        return 0;
    }
    if page == HID_PAGE_KEYBOARD {
        return keyboard_usage(usage);
    }
    if page == HID_PAGE_CONSUMER {
        return match usage {
            0x42 => KEY_UP,
            0x43 => KEY_DOWN,
            0x44 => KEY_LEFT,
            0x45 => KEY_RIGHT,
            0x221 => KEY_SEARCH,
            _ => 0,
        };
    }
    if page == HID_PAGE_GENERIC_DESKTOP {
        return match usage {
            0x8E => KEY_RIGHT,
            0x8F => KEY_LEFT,
            0x90 => KEY_UP,
            0x91 => KEY_DOWN,
            _ => 0,
        };
    }
    if page == HID_PAGE_BUTTON && (1..=32).contains(&usage) {
        return BTN_LEFT + (usage as i32 - 1);
    }
    0
}

/// `apply_apple_fn_layer`. Fn is an argument. No global modifier state.
pub fn apply_fn_layer(fn_down: bool, evdev: i32) -> i32 {
    if !fn_down || evdev <= 0 {
        return evdev;
    }
    match evdev {
        KEY_UP => KEY_PAGEUP,
        KEY_DOWN => KEY_PAGEDOWN,
        KEY_LEFT => KEY_HOME,
        KEY_RIGHT => KEY_END,
        KEY_BACKSPACE => KEY_DELETE,
        other => other,
    }
}

/// Delta from `mt_contact_frame`. Y is flipped. Not a device read.
pub fn trackpad_delta(prev_x: f32, prev_y: f32, x: f32, y: f32, sensitivity: f32) -> (f32, f32) {
    ((x - prev_x) * sensitivity, (prev_y - y) * sensitivity)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn consumer_arrows_and_fn_layer() {
        assert_eq!(hid_usage_to_evdev(0x0C, 0x42), KEY_UP);
        assert_eq!(hid_usage_to_evdev(0x07, 0x04), KEY_A);
        assert_eq!(hid_usage_to_evdev(0x07, 0x03), 0);
        assert_eq!(hid_usage_to_evdev(0x09, 1), BTN_LEFT);
        assert_eq!(apply_fn_layer(true, KEY_UP), KEY_PAGEUP);
        assert_eq!(apply_fn_layer(false, KEY_UP), KEY_UP);
        let (dx, dy) = trackpad_delta(0.25, 0.75, 0.5, 0.25, 4.0);
        assert_eq!(dx, 1.0);
        assert_eq!(dy, 2.0);
    }
}
