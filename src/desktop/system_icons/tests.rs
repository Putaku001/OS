use super::*;

#[test]
fn menu_staggers_the_sheets_and_closes_in_reverse() {
    let mut motion = MenuMotion::default();
    assert_eq!(motion.sample(1.0, true), [0.; 4]);
    let start = motion.sample(1.03, true);
    assert!(start[0] > 0.);
    assert_eq!(start[1..], [0.; 3]);
    assert_eq!(motion.sample(1.656, true), [1.; 4]);
    assert_eq!(motion.sample(2., false), [1.; 4]);
    let end = motion.sample(2.03, false);
    assert_eq!(end[..3], [1.; 3]);
    assert!(end[3] < 1.);
    assert_eq!(motion.sample(2.656, false), [0.; 4]);
}

#[test]
fn opening_can_reverse_midflight_without_jumping_or_sticking() {
    let mut motion = MenuMotion::default();
    motion.sample(2., true);
    let partial = motion.sample(2.17, true);
    assert!(partial.iter().all(|&x| x > 0. && x < 1.));
    assert_eq!(motion.sample(2.17, false), partial);
    let closing = motion.sample(2.30, false);
    assert!(closing[3] < partial[3]);
    assert_eq!(motion.sample(2.30, true), closing);
    assert_eq!(motion.sample(3., true), [1.; 4]);
}

#[test]
fn wifi_bars_keep_the_connection_distinct_from_internet_access() {
    for (pct, bars) in [(0, 0), (1, 1), (33, 1), (34, 2), (66, 2), (67, 3), (100, 3)] {
        assert_eq!(Wifi::signal(pct), Wifi::Connected(bars));
    }
    assert!(Wifi::NoInternet(2).connected());
    assert!(!Wifi::Disconnected.connected());
    assert!(!Wifi::Off.connected());
}
