use windows::Media::Control::GlobalSystemMediaTransportControlsSessionManager;
use windows::Win32::System::Com::{CoInitializeEx, CoTaskMemFree, COINIT_MULTITHREADED};
use windows::Win32::UI::Shell::{
    FOLDERID_AppsFolder, IShellItem, SHCreateItemInKnownFolder, KF_FLAG_DEFAULT,
    SIGDN_NORMALDISPLAY,
};

fn shell_name(source: &str) -> windows::core::Result<String> {
    let wide = source.encode_utf16().chain(Some(0)).collect::<Vec<_>>();
    unsafe {
        let item: IShellItem = SHCreateItemInKnownFolder(
            &FOLDERID_AppsFolder,
            KF_FLAG_DEFAULT,
            windows::core::PCWSTR(wide.as_ptr()),
        )?;
        let name = item.GetDisplayName(SIGDN_NORMALDISPLAY)?;
        let text = name.to_string();
        CoTaskMemFree(Some(name.0.cast()));
        Ok(text?)
    }
}

fn main() -> windows::core::Result<()> {
    unsafe {
        let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
    }
    let manager = GlobalSystemMediaTransportControlsSessionManager::RequestAsync()?.get()?;
    let sessions = manager.GetSessions()?;
    println!("sessions={}", sessions.Size()?);
    for index in 0..sessions.Size()? {
        let session = sessions.GetAt(index)?;
        let source = session.SourceAppUserModelId()?;
        let name = windows::ApplicationModel::AppInfo::GetFromAppUserModelId(&source)
            .and_then(|app| app.DisplayInfo())
            .and_then(|info| info.DisplayName());
        println!(
            "source={source:?} registered={name:?} shell={:?}",
            shell_name(&source.to_string())
        );
        if let Ok(info) = session.GetPlaybackInfo() {
            println!(
                "status={:?} type={:?}",
                info.PlaybackStatus(),
                info.PlaybackType().and_then(|kind| kind.Value())
            );
        }
        if let Ok(properties) = session.TryGetMediaPropertiesAsync().and_then(|op| op.get()) {
            println!(
                "title={:?} artist={:?} album={:?}",
                properties.Title(),
                properties.Artist(),
                properties.AlbumTitle()
            );
        }
    }
    Ok(())
}
