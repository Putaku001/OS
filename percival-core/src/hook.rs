//! El hilo del hook solo reconoce el gesto y despierta su propia cola.
//! No descifra texto, abre procesos de juegos ni realiza E/S en el callback.
use std::cell::Cell;
use std::os::windows::io::OwnedHandle;

use crate::chord::Chord;
use crate::ipc::{Client, enqueue, owned, raw};
use anyhow::{Context, Result, bail, ensure};
use windows::Win32::Foundation::{
    HANDLE, HINSTANCE, LPARAM, LRESULT, WAIT_FAILED, WAIT_OBJECT_0, WPARAM,
};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::Threading::{
    GetCurrentThreadId, INFINITE, OpenProcess, PROCESS_SYNCHRONIZE,
};
use windows::Win32::UI::WindowsAndMessaging::{
    CallNextHookEx, DispatchMessageW, HC_ACTION, HHOOK, KBDLLHOOKSTRUCT, LLKHF_INJECTED, MSG,
    MWMO_INPUTAVAILABLE, MsgWaitForMultipleObjectsEx, PM_REMOVE, PeekMessageW, PostQuitMessage,
    PostThreadMessageW, QS_ALLINPUT, SetWindowsHookExW, UnhookWindowsHookEx, WH_KEYBOARD_LL,
    WM_APP, WM_KEYDOWN, WM_KEYUP, WM_QUIT, WM_SYSKEYDOWN, WM_SYSKEYUP,
};

const TOGGLE: u32 = WM_APP + 1;

thread_local! {
    static CHORD: Cell<Chord> = const { Cell::new(Chord::new()) };
}

fn recognize(event: u32, data: &KBDLLHOOKSTRUCT) -> bool {
    if data.flags.contains(LLKHF_INJECTED) {
        return false;
    }
    let down = match event {
        WM_KEYDOWN | WM_SYSKEYDOWN => true,
        WM_KEYUP | WM_SYSKEYUP => false,
        _ => return false,
    };
    CHORD.with(|slot| {
        let mut chord = slot.get();
        let fire = chord.update(data.vkCode, down);
        slot.set(chord);
        fire
    })
}

fn route(event: u32, data: &KBDLLHOOKSTRUCT) {
    if recognize(event, data) {
        // La cola se crea antes de instalar el hook. No enviamos el código de tecla.
        unsafe {
            if PostThreadMessageW(GetCurrentThreadId(), TOGGLE, WPARAM(0), LPARAM(0)).is_err() {
                PostQuitMessage(1);
            }
        }
    }
}

unsafe extern "system" fn callback(code: i32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    if code == HC_ACTION as i32 && lp.0 != 0 {
        // SAFETY: WH_KEYBOARD_LL proporciona el registro durante esta llamada.
        let event = unsafe { &*(lp.0 as *const KBDLLHOOKSTRUCT) };
        route(wp.0 as u32, event);
    }
    // No se retiene un modificador ni se deja a otra aplicación con una tecla atascada.
    unsafe { CallNextHookEx(None, code, wp, lp) }
}

struct Registration(HHOOK);

impl Drop for Registration {
    fn drop(&mut self) {
        let _ = unsafe { UnhookWindowsHookEx(self.0) };
    }
}

pub(crate) fn listen(client: Client, cancel: &OwnedHandle, ready: impl FnOnce()) -> Result<()> {
    let _exclusive = client.names.instance_lock("hook")?;
    let toggle = client.sender()?;
    let mut handles = vec![raw(cancel)];
    // En modo combinado cancel ya es el evento del demonio.
    let external;
    if client.pid != std::process::id() {
        let owner = owned(
            unsafe { OpenProcess(PROCESS_SYNCHRONIZE, false, client.pid) }
                .context("No se pudo observar la vida del demonio")?,
        );
        external = [client.shutdown_event()?, owner];
        handles.extend(external.iter().map(raw));
    }
    let mut msg = MSG::default();
    CHORD.set(Chord::new());
    let _hook = unsafe {
        let _ = PeekMessageW(&mut msg, None, 0, 0, Default::default());
        let module = GetModuleHandleW(None)?;
        Registration(
            SetWindowsHookExW(WH_KEYBOARD_LL, Some(callback), Some(HINSTANCE(module.0)), 0)
                .context("No se pudo registrar Win + Ctrl en el escritorio interactivo")?,
        )
    };
    ready();
    pump(&handles, &toggle)
}

fn pump(handles: &[HANDLE], toggle: &OwnedHandle) -> Result<()> {
    let mut msg = MSG::default();
    loop {
        let wait = unsafe {
            MsgWaitForMultipleObjectsEx(Some(handles), INFINITE, QS_ALLINPUT, MWMO_INPUTAVAILABLE)
        };
        if wait == WAIT_FAILED {
            return Err(windows::core::Error::from_thread()).context("Cola de Win + Ctrl");
        }
        let index = wait.0 - WAIT_OBJECT_0.0;
        if index < handles.len() as u32 {
            return Ok(());
        }
        ensure!(
            index == handles.len() as u32,
            "Resultado de espera inesperado {wait:?}"
        );
        // Límite por vuelta para respetar una salida aun con mensajes continuos.
        for _ in 0..64 {
            if !unsafe { PeekMessageW(&mut msg, None, 0, 0, PM_REMOVE) }.as_bool() {
                break;
            }
            match msg.message {
                TOGGLE if msg.hwnd.is_invalid() => enqueue(toggle)?,
                WM_QUIT if msg.wParam.0 != 0 => bail!("La cola del atajo se saturó"),
                WM_QUIT => return Ok(()),
                _ => {
                    unsafe { DispatchMessageW(&msg) };
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use windows::Win32::Foundation::WAIT_TIMEOUT;
    use windows::Win32::System::Threading::{CreateEventW, CreateSemaphoreW, WaitForSingleObject};
    use windows::Win32::UI::Input::KeyboardAndMouse::{VK_LCONTROL, VK_LWIN, VK_RCONTROL, VK_RWIN};

    #[test]
    fn mixed_key_messages_require_a_full_release_before_rearming() {
        for win in [VK_LWIN, VK_RWIN] {
            for ctrl in [VK_LCONTROL, VK_RCONTROL] {
                for (first, second) in [(win, ctrl), (ctrl, win)] {
                    CHORD.set(Chord::new());
                    let first = KBDLLHOOKSTRUCT {
                        vkCode: first.0.into(),
                        ..Default::default()
                    };
                    let second = KBDLLHOOKSTRUCT {
                        vkCode: second.0.into(),
                        ..Default::default()
                    };
                    for _ in 0..2 {
                        for _ in 0..32 {
                            assert!(!recognize(WM_SYSKEYDOWN, &first));
                            assert!(!recognize(WM_KEYDOWN, &second));
                        }
                        assert!(recognize(WM_KEYUP, &second));
                        // La primera tecla sigue pulsada. Un rebote no inicia otro gesto.
                        assert!(!recognize(WM_KEYDOWN, &second));
                        assert!(!recognize(WM_SYSKEYUP, &second));
                        assert!(!recognize(WM_SYSKEYUP, &first));
                    }
                }
            }
        }
    }

    #[test]
    fn one_gesture_posts_one_ipc_signal_through_win32_queue() -> Result<()> {
        // Solo la cola privada del hilo de prueba. No se generan pulsaciones en Windows.
        let stop = owned(unsafe { CreateEventW(None, true, false, None) }?);
        let toggle = owned(unsafe { CreateSemaphoreW(None, 0, 64, None) }?);
        let _ = unsafe { PeekMessageW(&mut MSG::default(), None, 0, 0, Default::default()) };
        CHORD.set(Chord::new());
        for (message, key) in [
            (WM_KEYDOWN, VK_RWIN),
            (WM_KEYDOWN, VK_LCONTROL),
            (WM_KEYDOWN, VK_LCONTROL),
            (WM_KEYUP, VK_RWIN),
            (WM_KEYUP, VK_LCONTROL),
        ] {
            route(
                message,
                &KBDLLHOOKSTRUCT {
                    vkCode: key.0.into(),
                    ..Default::default()
                },
            );
        }
        unsafe { PostQuitMessage(0) };
        pump(&[raw(&stop)], &toggle)?;
        assert_eq!(
            unsafe { WaitForSingleObject(raw(&toggle), 0) },
            WAIT_OBJECT_0
        );
        assert_eq!(
            unsafe { WaitForSingleObject(raw(&toggle), 0) },
            WAIT_TIMEOUT
        );
        Ok(())
    }

    #[test]
    fn synthetic_keys_do_not_arm_the_shortcut() {
        CHORD.set(Chord::new());
        let mut event = KBDLLHOOKSTRUCT {
            vkCode: VK_RWIN.0.into(),
            flags: LLKHF_INJECTED,
            ..Default::default()
        };
        assert!(!recognize(WM_KEYDOWN, &event));
        event.vkCode = VK_LCONTROL.0.into();
        event.flags = Default::default();
        assert!(!recognize(WM_SYSKEYDOWN, &event));
        assert!(!recognize(WM_SYSKEYUP, &event));
    }
}
