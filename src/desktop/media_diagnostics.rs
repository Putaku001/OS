// Opt-in integration check of the production Windows media path. No fixture
// snapshot, global multimedia key or inferred browser window is used here.
pub(crate) fn run_media_diagnostics_if_requested() -> bool {
    if !std::env::args().any(|arg| arg == "--mbs-media-diagnose") {
        return false;
    }
    let Some(media) = platform::media_snapshot() else {
        eprintln!("No identified music session is available");
        std::process::exit(2);
    };
    println!(
        "source={:?} source_id={:?} title={:?} playing={}",
        media.source, media.source_id, media.title, media.is_playing
    );
    #[cfg(windows)]
    if std::env::args().any(|arg| arg == "--mbs-media-check-controls") {
        let Some(session) = media.session.as_ref() else {
            std::process::exit(3);
        };
        let playing = || {
            session.GetPlaybackInfo().ok()
            .and_then(|info| info.PlaybackStatus().ok())
            .map(|status| status == windows::Media::Control::GlobalSystemMediaTransportControlsSessionPlaybackStatus::Playing)
        };
        let initial = playing().unwrap_or(media.is_playing);
        let wait_for = |expected: bool| {
            let deadline = Instant::now() + Duration::from_secs(4);
            while Instant::now() < deadline {
                if playing() == Some(expected) {
                    return true;
                }
                std::thread::sleep(Duration::from_millis(50));
            }
            false
        };
        platform::media_play_pause(&media);
        let changed = wait_for(!initial);
        if changed {
            platform::media_play_pause(&media);
        }
        let mut restored = wait_for(initial);
        if !restored {
            // Restore the user's initial playback state even if the second
            // asynchronous toggle failed. This still targets the same session.
            let operation = if initial {
                session.TryPlayAsync()
            } else {
                session.TryPauseAsync()
            };
            let _ = operation.and_then(|operation| operation.get());
            restored = wait_for(initial);
        }
        println!("controls_changed={changed} original_state_restored={restored}");
        if !changed || !restored {
            std::process::exit(4);
        }
    }
    true
}
