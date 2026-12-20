use crate::{catalog, library, player::Player};
use std::{
    thread,
    time::{Duration, Instant},
};
use windows::{
    Media::Playback::MediaPlaybackState,
    Win32::System::WinRT::{RO_INIT_MULTITHREADED, RoInitialize, RoUninitialize},
};

fn run(songs: Vec<library::Song>) {
    unsafe { RoInitialize(RO_INIT_MULTITHREADED).unwrap() };
    let mut p = Player::new(0, 0.).unwrap();
    p.queue = songs;
    p.start(0).unwrap();
    let since = Instant::now();
    let mut state = MediaPlaybackState::None;
    loop {
        let now = p.engine.PlaybackSession().unwrap().PlaybackState().unwrap();
        if now != state {
            println!("{:?} {now:?}", since.elapsed());
            state = now;
        }
        if p.timeline().0 > 0.5 {
            break;
        }
        assert!(
            since.elapsed().as_secs() < 50,
            "playback stalled at {:?}",
            p.timeline()
        );
        thread::sleep(Duration::from_millis(100));
    }
    println!(
        "Playback confirmed after {:?} at {:?}",
        since.elapsed(),
        p.timeline()
    );
    p.refresh();
    assert!(p.playing);
    p.publish().unwrap();
    let controls = p.engine.SystemMediaTransportControls().unwrap();
    assert!(controls.IsEnabled().unwrap());
    assert!(controls.DisplayUpdater().unwrap().Thumbnail().is_ok());
    assert_eq!(
        controls
            .DisplayUpdater()
            .unwrap()
            .MusicProperties()
            .unwrap()
            .Title()
            .unwrap()
            .to_string(),
        p.queue[0].title
    );
    p.toggle().unwrap();
    assert!(!p.playing);
    p.repeat = true;
    assert_eq!(p.next(false, true), Some(0));
    p.repeat = false;
    if p.queue.len() > 1 {
        assert_eq!(p.next(false, true), Some(1))
    }
    drop(p);
    unsafe { RoUninitialize() };
}

#[test]
#[ignore = "Requires Windows Media Foundation and an audio device"]
fn local_playback() {
    let path = std::env::temp_dir().join(format!("venava-silent-test-{}.wav", std::process::id()));
    let mut wav = Vec::from(b"RIFF".as_slice());
    wav.extend_from_slice(&160036u32.to_le_bytes());
    wav.extend_from_slice(
        b"WAVEfmt \x10\0\0\0\x01\0\x01\0\x40\x1f\0\0\x80\x3e\0\0\x02\0\x10\0data",
    );
    wav.extend_from_slice(&160000u32.to_le_bytes());
    wav.resize(160044, 0);
    std::fs::write(&path, wav).unwrap();
    let songs = library::scan(path.clone());
    assert_eq!(songs[0].secs, 10);
    run(songs);
    std::fs::remove_file(path).unwrap();
}

#[test]
#[ignore = "Streams a public Audius track at zero volume"]
fn online_playback() {
    let songs = catalog::search("synthwave").unwrap();
    println!("Direct Audius endpoint");
    run(songs.clone());
    let start = Instant::now();
    crate::streams::resolve(&songs[0]);
    if crate::streams::prepared(&songs[0]).is_none() {
        println!("This node requires the normal Audius redirect.");
        return;
    }
    println!(
        "Prepared stream (lookup took {:?} in advance)",
        start.elapsed()
    );
    run(songs);
}
