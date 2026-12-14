//! Frecuencia de la pantalla de la ventana activa, independiente de los FPS
//! producidos por el juego. No se consulta ni modifica el proceso en primer plano.
use std::mem::size_of;

use windows::Win32::Foundation::HWND;
use windows::Win32::Graphics::Dwm::{DWM_TIMING_INFO, DwmGetCompositionTimingInfo};
use windows::Win32::Graphics::Gdi::{
    DEVMODEW, ENUM_CURRENT_SETTINGS, EnumDisplaySettingsW, GetMonitorInfoW,
    MONITOR_DEFAULTTOPRIMARY, MONITORINFOEXW, MonitorFromWindow,
};
use windows::Win32::UI::WindowsAndMessaging::GetForegroundWindow;
use windows::core::PCWSTR;

pub(super) fn refresh_hz() -> Option<f32> {
    let mut info = MONITORINFOEXW::default();
    info.monitorInfo.cbSize = size_of::<MONITORINFOEXW>() as u32;
    let mut mode = DEVMODEW {
        dmSize: size_of::<DEVMODEW>() as u16,
        ..Default::default()
    };
    // SAFETY: MONITORINFOEXW empieza con MONITORINFO y cbSize incluye el
    // nombre del dispositivo. szDevice sigue vivo durante la consulta GDI.
    unsafe {
        let monitor = MonitorFromWindow(GetForegroundWindow(), MONITOR_DEFAULTTOPRIMARY);
        if GetMonitorInfoW(monitor, std::ptr::from_mut(&mut info).cast()).as_bool()
            && EnumDisplaySettingsW(
                PCWSTR(info.szDevice.as_ptr()),
                ENUM_CURRENT_SETTINGS,
                &mut mode,
            )
            .as_bool()
            && mode.dmDisplayFrequency > 1
        {
            return Some(mode.dmDisplayFrequency as f32);
        }
    }

    // 0 y 1 significan frecuencia predeterminada. Consultar la cadencia
    // de refresco del compositor cuando GDI no publique el modo actual.
    let mut timing = DWM_TIMING_INFO {
        cbSize: size_of::<DWM_TIMING_INFO>() as u32,
        ..Default::default()
    };
    unsafe { DwmGetCompositionTimingInfo(HWND::default(), &mut timing) }.ok()?;
    let rate = timing.rateRefresh;
    let hz = rate.uiNumerator as f32 / rate.uiDenominator as f32;
    (hz.is_finite() && hz > 1.0).then_some(hz)
}
