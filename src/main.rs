//! Left Command sends the native macOS Eisu key. Right Command selects Japanese.
//! A Command key only triggers when pressed and released on its own.

use std::ffi::{c_char, c_int, c_void, CString};
use std::fs::{File, OpenOptions};
use std::os::fd::AsRawFd;
use std::path::PathBuf;
use std::ptr;
use std::sync::{Mutex, OnceLock};
use std::thread;
use std::time::{Duration, Instant};

mod input;
mod update;
use input::{
    hiragana_text, roman_text, Action, InputState, KanaKeyTiming, NativeKanaAction, RecordedKey,
    Side,
};

type CFTypeRef = *const c_void;
type CFStringRef = *const c_void;
type CFIndex = isize;
type CGEventTapProxy = *const c_void;
type CGEventRef = *const c_void;
type CFMachPortRef = *const c_void;
type CFRunLoopSourceRef = *const c_void;
type CFRunLoopRef = *const c_void;

const FLAGS_CHANGED: u32 = 12;
const KEY_DOWN: u32 = 10;
const LEFT_MOUSE_DOWN: u32 = 1;
const RIGHT_MOUSE_DOWN: u32 = 3;
const OTHER_MOUSE_DOWN: u32 = 25;
const TAP_DISABLED_TIMEOUT: u32 = 0xffff_fffe;
const TAP_DISABLED_USER_INPUT: u32 = 0xffff_ffff;
const SHIFT_FLAG: u64 = 1 << 17;
const CONTROL_FLAG: u64 = 1 << 18;
const OPTION_FLAG: u64 = 1 << 19;
const COMMAND_FLAG: u64 = 1 << 20;
const JIS_EISU: u16 = 102;
const SYNTHETIC_MARKER: i64 = 0x0043_4d44_4b41_4e41;
const LOCK_EX: c_int = 2;
const LOCK_NB: c_int = 4;

#[link(name = "ApplicationServices", kind = "framework")]
extern "C" {
    fn CGEventTapCreate(
        tap: u32,
        place: u32,
        options: u32,
        events: u64,
        callback: extern "C" fn(CGEventTapProxy, u32, CGEventRef, *mut c_void) -> CGEventRef,
        user_info: *mut c_void,
    ) -> CFMachPortRef;
    fn CGEventGetIntegerValueField(event: CGEventRef, field: u32) -> i64;
    fn CGEventSetIntegerValueField(event: CGEventRef, field: u32, value: i64);
    fn CGEventGetFlags(event: CGEventRef) -> u64;
    fn CGEventSetFlags(event: CGEventRef, flags: u64);
    fn CGEventCreateKeyboardEvent(source: CFTypeRef, keycode: u16, down: bool) -> CGEventRef;
    fn CGEventPost(tap: u32, event: CGEventRef);
    fn CGEventTapPostEvent(proxy: CGEventTapProxy, event: CGEventRef);
    fn CGEventTapEnable(tap: CFMachPortRef, enable: bool);
    fn CGRequestListenEventAccess() -> bool;
    fn CGRequestPostEventAccess() -> bool;
}

#[link(name = "CoreFoundation", kind = "framework")]
extern "C" {
    static kCFRunLoopCommonModes: CFStringRef;
    fn CFMachPortCreateRunLoopSource(
        allocator: CFTypeRef,
        port: CFMachPortRef,
        order: CFIndex,
    ) -> CFRunLoopSourceRef;
    fn CFRunLoopGetCurrent() -> CFRunLoopRef;
    fn CFRunLoopAddSource(run_loop: CFRunLoopRef, source: CFRunLoopSourceRef, mode: CFStringRef);
    fn CFRelease(value: CFTypeRef);
}

extern "C" {
    fn run_menu_bar_app();
    fn show_update_install_error(message: *const c_char);
    fn replace_previous_text(expected_utf8: *const c_char, replacement_utf8: *const c_char)
        -> bool;
    fn prepare_japanese_input_source(already_selected: *mut bool, native_kana: *mut bool) -> bool;
    fn select_english_input_source_for_recovery() -> bool;
    fn uses_native_english_conversion() -> bool;
    fn getuid() -> u32;
    fn kill(pid: c_int, signal: c_int) -> c_int;
    fn flock(fd: c_int, operation: c_int) -> c_int;
}

struct State {
    input: InputState,
    kana_timing: KanaKeyTiming,
    tap: Option<CFMachPortRef>,
}

// CoreFoundation references are process-global and used by the app run loop.
unsafe impl Send for State {}
static STATE: OnceLock<Mutex<State>> = OnceLock::new();
static STARTED_AT: OnceLock<Instant> = OnceLock::new();
static INSTANCE_LOCK: OnceLock<File> = OnceLock::new();

fn elapsed_ms() -> u64 {
    STARTED_AT.get().unwrap().elapsed().as_millis() as u64
}

fn wait_for_previous_instance() {
    let mut args = std::env::args();
    while let Some(arg) = args.next() {
        if arg == "--relaunch-after-pid" {
            if let Some(pid) = args.next().and_then(|value| value.parse::<c_int>().ok()) {
                let deadline = Instant::now() + Duration::from_secs(5);
                while unsafe { kill(pid, 0) } == 0 && Instant::now() < deadline {
                    thread::sleep(Duration::from_millis(25));
                }
            }
            break;
        }
    }
}

fn acquire_instance_lock() -> bool {
    let path: PathBuf = std::env::temp_dir().join(format!("cmd-kana-{}.lock", unsafe { getuid() }));
    let Ok(file) = OpenOptions::new()
        .create(true)
        .read(true)
        .write(true)
        .truncate(false)
        .open(path)
    else {
        return false;
    };
    if unsafe { flock(file.as_raw_fd(), LOCK_EX | LOCK_NB) } != 0 {
        return false;
    }
    INSTANCE_LOCK.set(file).is_ok()
}

#[no_mangle]
pub extern "C" fn is_event_monitoring() -> bool {
    STATE
        .get()
        .is_some_and(|state| state.lock().unwrap().tap.is_some())
}

#[no_mangle]
pub extern "C" fn mark_update_ready() {
    update::mark_update_ready(&std::env::args_os().collect::<Vec<_>>());
}

#[no_mangle]
pub extern "C" fn start_event_monitoring() -> bool {
    let Some(state) = STATE.get() else {
        return false;
    };
    let mut state = state.lock().unwrap();
    if state.tap.is_some() {
        return true;
    }
    let mask = (1u64 << FLAGS_CHANGED)
        | (1u64 << KEY_DOWN)
        | (1u64 << LEFT_MOUSE_DOWN)
        | (1u64 << RIGHT_MOUSE_DOWN)
        | (1u64 << OTHER_MOUSE_DOWN);
    // Match cmd-eikana's proven architecture: session tap at head insert.
    let tap = unsafe { CGEventTapCreate(1, 0, 0, mask, event_callback, ptr::null_mut()) };
    if tap.is_null() {
        return false;
    }
    // A physical Kana may have been pressed before monitoring started.
    state.kana_timing.observe(elapsed_ms());
    unsafe {
        let source = CFMachPortCreateRunLoopSource(ptr::null(), tap, 0);
        CFRunLoopAddSource(CFRunLoopGetCurrent(), source, kCFRunLoopCommonModes);
        CFRelease(source);
        CGEventTapEnable(tap, true);
    }
    state.tap = Some(tap);
    eprintln!("cmd-kana: 入力監視を開始しました");
    true
}

unsafe fn post_switch_key(keycode: u16, proxy: Option<CGEventTapProxy>) {
    for down in [true, false] {
        let event = CGEventCreateKeyboardEvent(ptr::null(), keycode, down);
        if event.is_null() {
            continue;
        }
        CGEventSetFlags(event, 0);
        CGEventSetIntegerValueField(event, 42, SYNTHETIC_MARKER);
        if let Some(proxy) = proxy {
            CGEventTapPostEvent(proxy, event);
        } else {
            CGEventPost(0, event); // kCGHIDEventTap
        }
        CFRelease(event);
    }
}

unsafe fn switch_to_japanese(proxy: CGEventTapProxy) {
    let mut already_selected = false;
    let mut native_kana = false;
    if !prepare_japanese_input_source(&mut already_selected, &mut native_kana) {
        return;
    }
    let mutex = STATE.get().unwrap();
    let action = {
        let mut state = mutex.lock().unwrap();
        state.input.japanese_source_selected(!already_selected);
        if native_kana {
            state
                .kana_timing
                .native_action(elapsed_ms(), already_selected)
        } else {
            state.kana_timing.cancel_retry();
            if already_selected && state.kana_timing.reserve(elapsed_ms()) {
                NativeKanaAction::SendKana
            } else {
                NativeKanaAction::Suppress
            }
        }
    };

    match action {
        NativeKanaAction::SendKana => {
            // Google/Mozc needs the normal HID path so that macOS can
            // activate the IME for the focused application.
            post_switch_key(
                input::JIS_KANA,
                if native_kana { None } else { Some(proxy) },
            );
        }
        NativeKanaAction::Reselect => {
            if select_english_input_source_for_recovery() {
                // The source now shows English. Kana can perform a real
                // transition instead of reaching the same IME twice.
                post_switch_key(input::JIS_KANA, None);
                let mut state = mutex.lock().unwrap();
                state.kana_timing.observe_native_activation(elapsed_ms());
                state.input.japanese_source_selected(true);
            }
        }
        NativeKanaAction::Suppress => {}
    }
}

unsafe fn replace_with_english(keys: Vec<RecordedKey>) {
    let Some(roman) = roman_text(&keys) else {
        return;
    };
    let Some(expected) = hiragana_text(&roman) else {
        return;
    };
    let (Ok(expected), Ok(roman)) = (CString::new(expected), CString::new(roman)) else {
        return;
    };
    if replace_previous_text(expected.as_ptr(), roman.as_ptr()) {
        post_switch_key(JIS_EISU, None);
    }
}

extern "C" fn event_callback(
    proxy: CGEventTapProxy,
    event_type: u32,
    event: CGEventRef,
    _: *mut c_void,
) -> CGEventRef {
    unsafe {
        if event_type == TAP_DISABLED_TIMEOUT || event_type == TAP_DISABLED_USER_INPUT {
            if let Some(state) = STATE.get() {
                let mut state = state.lock().unwrap();
                // Releases and composition boundaries may have been missed.
                state.input = InputState::default();
                state.kana_timing.observe(elapsed_ms());
                state.kana_timing.cancel_retry();
                if let Some(tap) = state.tap {
                    CGEventTapEnable(tap, true);
                }
            }
            return event;
        }
        if CGEventGetIntegerValueField(event, 42) == SYNTHETIC_MARKER {
            return event;
        }

        let keycode = CGEventGetIntegerValueField(event, 9);
        let mut action = None;
        if let Some(mutex) = STATE.get() {
            let mut state = mutex.lock().unwrap();
            match event_type {
                FLAGS_CHANGED => {
                    let flags = CGEventGetFlags(event);
                    if keycode != input::RIGHT_COMMAND
                        || flags & (SHIFT_FLAG | CONTROL_FLAG | OPTION_FLAG) != 0
                    {
                        state.kana_timing.cancel_retry();
                    }
                    if keycode == input::LEFT_COMMAND {
                        state
                            .input
                            .set_native_english_conversion(uses_native_english_conversion());
                    }
                    action = state.input.flags_changed(
                        keycode,
                        elapsed_ms(),
                        flags & COMMAND_FLAG != 0,
                        flags & (SHIFT_FLAG | CONTROL_FLAG | OPTION_FLAG) != 0,
                    );
                }
                KEY_DOWN => {
                    state.kana_timing.cancel_retry();
                    if keycode == i64::from(input::JIS_KANA) {
                        state.kana_timing.observe_native_activation(elapsed_ms());
                    }
                    let flags = CGEventGetFlags(event);
                    state.input.key_down(
                        keycode,
                        flags & SHIFT_FLAG != 0,
                        flags & (COMMAND_FLAG | CONTROL_FLAG | OPTION_FLAG) != 0,
                    );
                }
                LEFT_MOUSE_DOWN | RIGHT_MOUSE_DOWN | OTHER_MOUSE_DOWN => {
                    state.input.interrupt_recording();
                    state.kana_timing.cancel_retry();
                }
                _ => {}
            }
        }

        match action {
            Some(Action::Switch(Side::English)) => post_switch_key(JIS_EISU, None),
            Some(Action::Switch(Side::Japanese)) => switch_to_japanese(proxy),
            Some(Action::ReplaceWithEnglish(keys)) => replace_with_english(keys),
            Some(Action::NativeEnglishDoubleTap) => {
                // Google's native double-tap window is 500 ms, while ours is
                // 550 ms. A fresh tight pair also handles the 500–550 ms edge.
                // Do not edit or delete IME-owned marked text through AX.
                post_switch_key(JIS_EISU, None);
                post_switch_key(JIS_EISU, None);
            }
            None => {}
        }
        event
    }
}

fn main() {
    if let Some(result) = update::run_installer(&std::env::args_os().collect::<Vec<_>>()) {
        if let Err(message) = result {
            eprintln!("cmd-kana: {message}");
            if let Ok(message) = CString::new(message) {
                unsafe { show_update_install_error(message.as_ptr()) };
            }
            std::process::exit(1);
        }
        return;
    }
    wait_for_previous_instance();
    if !acquire_instance_lock() {
        eprintln!("cmd-kana: すでに起動しています");
        return;
    }
    unsafe {
        STATE
            .set(Mutex::new(State {
                input: InputState::default(),
                kana_timing: KanaKeyTiming::default(),
                tap: None,
            }))
            .ok();
        STARTED_AT.set(Instant::now()).ok();
        CGRequestListenEventAccess();
        CGRequestPostEventAccess();
        if !start_event_monitoring() {
            eprintln!("cmd-kana: 入力監視を開始できません。入力監視とアクセシビリティを許可してください。");
        }
        eprintln!("cmd-kana: 起動しました（左⌘: 英数 / 右⌘: かな）");
        run_menu_bar_app();
    }
}
