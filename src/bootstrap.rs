//! Configure graphics before iced starts. Startup errors must be visible even
//! when no terminal, application window or renderer is available.
use std::{
    env,
    ffi::OsString,
    path::Path,
    process::Command,
    ptr::null_mut,
    sync::{
        OnceLock,
        atomic::{AtomicBool, Ordering},
    },
};
use windows_sys::Win32::UI::{
    Input::KeyboardAndMouse::{GetAsyncKeyState, VK_SHIFT},
    WindowsAndMessaging::{MB_ICONERROR, MB_OK, MB_SETFOREGROUND, MessageBoxW},
};

static ORIGINAL: OnceLock<Environment> = OnceLock::new();
static STARTING: AtomicBool = AtomicBool::new(true);
struct Environment {
    iced: Option<OsString>,
    wgpu: Option<OsString>,
}

// An explicit ICED_BACKEND overrides iced's normal automatic fallback.
// Keep recognized preferences, and always offer the built-in CPU renderer.
fn backends(preference: Option<&str>, software: bool) -> &'static str {
    if software {
        return "tiny-skia";
    }
    match preference.and_then(|s| s.split(',').map(str::trim).find(|s| !s.is_empty())) {
        None | Some("wgpu") => "wgpu,tiny-skia",
        Some(_) => "tiny-skia",
    }
}

pub(crate) fn configure() {
    crate::i18n::select(crate::i18n::Language::system());
    let previous = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |details| {
        if STARTING.swap(false, Ordering::Relaxed) {
            report("GJ-START");
        }
        previous(details);
    }));
    // SAFETY: only the current state of Shift is queried, once at startup.
    let software = env::args_os().skip(1).any(|arg| arg == "--software")
        || unsafe { GetAsyncKeyState(VK_SHIFT.into()) < 0 };
    let original = ORIGINAL.get_or_init(|| Environment {
        iced: env::var_os("ICED_BACKEND"),
        wgpu: env::var_os("WGPU_BACKEND"),
    });
    let backend = backends(original.iced.as_deref().and_then(|v| v.to_str()), software);
    // SAFETY: Windows-only process environment, set before iced starts.
    // Let wgpu load DX12 on demand instead of requiring d3d12.dll at process load.
    unsafe {
        env::set_var("ICED_BACKEND", backend);
        if original.wgpu.is_none() && original.iced.is_none() && !software {
            env::set_var("WGPU_BACKEND", "dx12");
        }
    }
}

pub(crate) fn ready() {
    STARTING.store(false, Ordering::Relaxed);
}

pub(crate) fn client_process(exe: &Path) -> Command {
    let mut command = Command::new(exe);
    if let Some(original) = ORIGINAL.get() {
        original.restore(&mut command);
    }
    command
}

impl Environment {
    fn restore(&self, command: &mut Command) {
        for (key, value) in [("ICED_BACKEND", &self.iced), ("WGPU_BACKEND", &self.wgpu)] {
            if let Some(value) = value {
                command.env(key, value);
            } else {
                command.env_remove(key);
            }
        }
    }
}

fn message(code: &str, text: &str) {
    let title = format!("GameJetty {} · {code}", env!("CARGO_PKG_VERSION"));
    let wide = |s: &str| s.encode_utf16().chain([0]).collect::<Vec<_>>();
    // SAFETY: both UTF-16 strings are NUL-terminated and live through the call.
    unsafe {
        MessageBoxW(
            null_mut(),
            wide(text).as_ptr(),
            wide(&title).as_ptr(),
            MB_OK | MB_ICONERROR | MB_SETFOREGROUND,
        );
    }
}

pub(crate) fn busy() {
    message(
        "GJ-BUSY",
        crate::tr!(
            "GameJetty не удалось открыть окно. Проверьте значок в трее и диспетчер задач. Если GameJetty уже запущен, закройте его через меню «Выход» и повторите запуск.",
            "GameJetty could not open its window. Check the system tray and Task Manager. If GameJetty is running, choose Quit from its menu and try again."
        ),
    );
}

fn report(code: &str) {
    message(
        code,
        crate::tr!(
            "Не удалось открыть окно GameJetty. Попробуйте запустить GameJetty.exe, удерживая Shift, чтобы отключить аппаратное ускорение.\n\nЕсли это не помогло, сообщите код из заголовка, версию Windows и модель видеокарты.",
            "GameJetty could not open its window. Hold Shift while launching GameJetty.exe to turn off hardware acceleration.\n\nIf this doesn't help, report the code in the title, your Windows version and your graphics card model."
        ),
    );
}

pub(crate) fn failed(error: &iced::Error) {
    ready();
    report(match error {
        iced::Error::GraphicsCreationFailed(_) => "GJ-GRAPHICS",
        iced::Error::WindowCreationFailed(_) => "GJ-WINDOW",
        _ => "GJ-START",
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn blocked_or_invalid_graphics_preference_cannot_disable_software_fallback() {
        for preference in [None, Some(""), Some("wgpu"), Some("wgpu,tiny-skia")] {
            assert_eq!(backends(preference, false), "wgpu,tiny-skia");
            assert_eq!(backends(preference, true), "tiny-skia");
        }
        for preference in ["dx12", "tiny-skia", "tiny-skia,wgpu", "unknown"] {
            assert_eq!(backends(Some(preference), false), "tiny-skia");
        }
    }

    #[test]
    fn renderer_overrides_are_not_passed_to_steam() {
        let original = Environment {
            iced: Some("wgpu".into()),
            wgpu: None,
        };
        let mut command = Command::new("steam.exe");
        original.restore(&mut command);
        let vars: std::collections::BTreeMap<_, _> = command.get_envs().collect();
        assert_eq!(
            vars[std::ffi::OsStr::new("ICED_BACKEND")],
            Some("wgpu".as_ref())
        );
        assert_eq!(vars[std::ffi::OsStr::new("WGPU_BACKEND")], None);
    }
}
