//! Stands in for Spotify's own app in checks: three made-up songs in Windows' media
//! controls, without any sound. Notes each button in the file it is given.
//!
//! `stand_in_app <log> <cover.png>`

use std::{
    fs::OpenOptions,
    io::Write,
    sync::{Arc, Mutex},
    time::Duration,
};

use windows::{
    Foundation::{TimeSpan, TypedEventHandler},
    Media::{
        MediaPlaybackStatus, MediaPlaybackType, Playback::MediaPlayer,
        PlaybackPositionChangeRequestedEventArgs, SystemMediaTransportControls,
        SystemMediaTransportControlsButton as Button,
        SystemMediaTransportControlsButtonPressedEventArgs,
        SystemMediaTransportControlsTimelineProperties,
    },
    Storage::{StorageFile, Streams::RandomAccessStreamReference},
    core::{HSTRING, Result},
};

const SONGS: [(&str, &str); 3] = [
    ("Paper Lanterns", "June Okafor"),
    ("Second Bus Home", "Low Balcony"),
    ("Static Garden", "Glass Tram"),
];

fn show(
    controls: &SystemMediaTransportControls,
    song: usize,
    at_ms: i64,
    cover: &str,
) -> Result<()> {
    let screen = controls.DisplayUpdater()?;
    screen.SetType(MediaPlaybackType::Music)?;
    let words = screen.MusicProperties()?;
    let (title, artist) = SONGS[song % SONGS.len()];
    words.SetTitle(&HSTRING::from(title))?;
    words.SetArtist(&HSTRING::from(artist))?;
    let file = StorageFile::GetFileFromPathAsync(&HSTRING::from(cover))?.join()?;
    screen.SetThumbnail(&RandomAccessStreamReference::CreateFromFile(&file)?)?;
    screen.Update()?;
    let line = SystemMediaTransportControlsTimelineProperties::new()?;
    let ms = |ms: i64| TimeSpan {
        Duration: ms * 10_000,
    };
    line.SetStartTime(ms(0))?;
    line.SetMinSeekTime(ms(0))?;
    line.SetPosition(ms(at_ms))?;
    line.SetMaxSeekTime(ms(200_000))?;
    line.SetEndTime(ms(200_000))?;
    controls.UpdateTimelineProperties(&line)
}

fn main() -> Result<()> {
    let args: Vec<String> = std::env::args().collect();
    let (log, cover) = (args[1].clone(), args[2].clone());
    let note = move |what: &str| {
        let file = OpenOptions::new().create(true).append(true).open(&log);
        let _ = file.and_then(|mut f| writeln!(f, "{what}"));
    };
    let player = MediaPlayer::new()?;
    player.CommandManager()?.SetIsEnabled(false)?;
    let controls = player.SystemMediaTransportControls()?;
    controls.SetIsEnabled(true)?;
    controls.SetIsPlayEnabled(true)?;
    controls.SetIsPauseEnabled(true)?;
    controls.SetIsNextEnabled(true)?;
    controls.SetIsPreviousEnabled(true)?;
    controls.SetPlaybackStatus(MediaPlaybackStatus::Playing)?;
    let song = Arc::new(Mutex::new(0usize));
    show(&controls, 0, 65_000, &cover)?;

    let (at, picture, said) = (song.clone(), cover.clone(), note.clone());
    controls.ButtonPressed(&TypedEventHandler::<
        SystemMediaTransportControls,
        SystemMediaTransportControlsButtonPressedEventArgs,
    >::new(move |controls, pressed| {
        let (Some(controls), Some(pressed)) = (controls.as_ref(), pressed.as_ref()) else {
            return Ok(());
        };
        let mut song = at.lock().unwrap();
        match pressed.Button()? {
            Button::Play => {
                said("play");
                controls.SetPlaybackStatus(MediaPlaybackStatus::Playing)?;
            }
            Button::Pause => {
                said("pause");
                controls.SetPlaybackStatus(MediaPlaybackStatus::Paused)?;
            }
            Button::Next | Button::Previous => {
                let next = pressed.Button()? == Button::Next;
                said(if next { "next" } else { "previous" });
                *song += if next { 1 } else { SONGS.len() - 1 };
                show(controls, *song, 0, &picture)?;
            }
            _ => said("another button"),
        }
        Ok(())
    }))?;
    controls.PlaybackPositionChangeRequested(&TypedEventHandler::<
        SystemMediaTransportControls,
        PlaybackPositionChangeRequestedEventArgs,
    >::new(move |controls, asked| {
        if let (Some(controls), Some(asked)) = (controls.as_ref(), asked.as_ref()) {
            let ms = asked.RequestedPlaybackPosition()?.Duration / 10_000;
            note(&format!("seek {ms}"));
            show(controls, *song.lock().unwrap(), ms, &cover)?;
        }
        Ok(())
    }))?;
    loop {
        std::thread::sleep(Duration::from_secs(60));
    }
}
