//! Where the music comes out: this PC, a phone, a television. Spotify's own list of
//! devices, for connected accounts. While another one plays, Kelpline shows what is on
//! there and is its remote control.

use std::{
    cell::Cell,
    time::{Duration, Instant},
};

use gpui::{AnyElement, Context, Pixels, Point, SharedString, div, prelude::*};
use kelp_spotify::{
    api::{Speaker, SpeakerKind},
    soloist::protocol::{Command, Event, Status},
};

use super::{
    FromPlayer, Shell,
    browse::two_lines,
    view::{glyph, heading, label},
};
use crate::{
    assets::icon,
    player::NowPlaying,
    settings::jot,
    shape::{corner, px},
    theme::Theme,
};

/// How often the other device is asked about while the window is in front, and while it
/// isn't.
const LOOK: Duration = Duration::from_millis(2500);
const LOOK_AWAY: Duration = Duration::from_secs(10);
/// Spotify needs a moment to notice what it was told.
const SOON: Duration = Duration::from_millis(700);
/// After this many answers that nothing plays, nothing does.
const QUIET: u8 = 4;

#[derive(Default)]
pub(super) struct Speakers {
    found: Vec<Speaker>,
    loading: bool,
    problem: Option<SharedString>,
    /// The device that plays, if it isn't this PC.
    pub elsewhere: Option<Speaker>,
    turn: u64,
    quiet: u8,
    /// Set when something was just changed there, to look again soon.
    hasty: Cell<bool>,
    pub away: bool,
}

impl Speakers {
    /// Something was just changed on the other device.
    pub fn look_soon(&self) {
        self.hasty.set(true);
    }
}

pub(super) fn picture_of(kind: SpeakerKind) -> &'static str {
    match kind {
        SpeakerKind::Computer => icon::computer,
        SpeakerKind::Phone => icon::phone,
        SpeakerKind::Television => icon::television,
        SpeakerKind::Speaker => icon::loudspeaker,
        SpeakerKind::Other => icon::devices,
    }
}

impl Shell {
    /// Whether there is a choice of devices at all. That needs a connected account and
    /// Kelpline's own player.
    pub(super) fn has_speakers(&self) -> bool {
        self.has_account() && !self.is_borrowed() && !self.on_files
    }

    /// Asks Spotify which devices there are.
    pub(super) fn look_for_speakers(&mut self, cx: &mut Context<Self>) {
        let Some(client) = self.client() else { return };
        self.speakers.loading = true;
        cx.spawn(async move |this, cx| {
            let found = cx
                .background_spawn(async move { client.account().map(|c| c.speakers()) })
                .await;
            this.update(cx, |this, cx| {
                this.speakers.loading = false;
                match found {
                    Some(Ok(found)) => {
                        this.speakers.problem = None;
                        this.speakers.found = found;
                    }
                    Some(Err(problem)) => this.speakers.problem = Some(problem.to_string().into()),
                    None => {}
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
        cx.notify();
    }

    /// Moves the music to this device, with the song and its place.
    fn move_music(&mut self, to: Speaker, cx: &mut Context<Self>) {
        let Some(client) = self.client() else { return };
        let name = SharedString::from(to.name.clone());
        let playing = self.now.is_playing();
        cx.spawn(async move |this, cx| {
            let (id, own) = (to.id.clone(), to.own);
            let moved = cx.background_spawn(async move {
                client
                    .account()
                    .map(|account| account.move_to(&id, playing))
            });
            let moved = moved.await;
            this.update(cx, |this, cx| match moved {
                Some(Ok(())) if own => {
                    this.come_back();
                    this.announce("Playing on this PC.", cx);
                }
                Some(Ok(())) => {
                    this.announce(format!("Playing on {name}."), cx);
                    this.speakers.elsewhere = Some(to);
                    this.shape_sound(cx);
                    this.follow_elsewhere(cx);
                    this.ask_what_comes(cx);
                }
                Some(Err(problem)) => this.report(problem, cx),
                None => {}
            })
            .ok();
        })
        .detach();
    }

    /// The music is on this PC again, and Kelpline's own player says what is on.
    fn come_back(&mut self) {
        self.speakers.elsewhere = None;
        self.speakers.turn += 1;
        let known = self.now.logged_in;
        self.now = NowPlaying::default();
        self.now.logged_in = known;
        self.tell(Command::GetState);
    }

    /// Looks once whether something plays on another device already, such as a phone.
    pub(super) fn find_elsewhere(&mut self, cx: &mut Context<Self>) {
        if self.has_speakers() && self.speakers.elsewhere.is_none() && !self.now.is_playing() {
            self.follow_elsewhere(cx);
        }
    }

    /// Keeps up with the other device for as long as it plays.
    fn follow_elsewhere(&mut self, cx: &mut Context<Self>) {
        self.speakers.turn += 1;
        self.speakers.quiet = 0;
        let turn = self.speakers.turn;
        cx.spawn(async move |this, cx| {
            loop {
                let Ok(Some(client)) = this.read_with(cx, |this, _| {
                    let current = this.speakers.turn == turn && this.has_speakers();
                    this.client().filter(|_| current)
                }) else {
                    return;
                };
                let heard = cx
                    .background_spawn(async move { client.account().map(|c| c.elsewhere()) })
                    .await;
                let go_on = this.update(cx, |this, cx| {
                    this.speakers.turn == turn && this.hear_elsewhere(heard, cx)
                });
                if !matches!(go_on, Ok(true)) {
                    return;
                }
                let wait = this.read_with(cx, |this, _| match this.speakers.away {
                    _ if this.speakers.hasty.take() => SOON,
                    true => LOOK_AWAY,
                    false => LOOK,
                });
                let until = Instant::now() + wait.unwrap_or(LOOK);
                while Instant::now() < until {
                    cx.background_executor().timer(SOON).await;
                    if matches!(
                        this.read_with(cx, |this, _| this.speakers.hasty.get()),
                        Ok(true)
                    ) {
                        break;
                    }
                }
            }
        })
        .detach();
    }

    /// Returns whether to keep looking.
    fn hear_elsewhere(
        &mut self,
        heard: Option<Result<Option<kelp_spotify::api::Elsewhere>, kelp_spotify::api::ApiError>>,
        cx: &mut Context<Self>,
    ) -> bool {
        let followed = self.speakers.elsewhere.is_some();
        match heard {
            Some(Ok(Some((speaker, state)))) if !speaker.own => {
                let playing = state.status == Status::Playing;
                if !followed && !playing {
                    // Something paused on a phone long ago is nobody's concern.
                    return false;
                }
                self.speakers.quiet = 0;
                self.speakers.elsewhere = Some(speaker);
                let before = self.now.item().map(|item| item.uri.clone());
                let event = Event::PlaybackState(Box::new(state));
                self.hear(FromPlayer::Elsewhere(event), cx);
                let same = before == self.now.item().map(|item| item.uri.clone());
                if !same || !followed {
                    self.ask_what_comes(cx);
                }
                true
            }
            Some(Ok(Some(_))) => {
                // It was moved here, from the phone for example.
                if followed {
                    self.come_back();
                    cx.notify();
                }
                false
            }
            // Offline for a moment, or too many questions at once.
            Some(Err(_)) => followed,
            Some(Ok(None)) | None => {
                self.speakers.quiet += 1;
                if followed && self.speakers.quiet >= QUIET {
                    self.come_back();
                    cx.notify();
                    return false;
                }
                followed
            }
        }
    }

    /// What comes next on the other device. That only changes with the song.
    fn ask_what_comes(&mut self, cx: &mut Context<Self>) {
        let Some(client) = self.client() else { return };
        let turn = self.speakers.turn;
        cx.spawn(async move |this, cx| {
            let coming = cx
                .background_spawn(async move { client.account().map(|c| c.coming()) })
                .await;
            this.update(cx, |this, cx| {
                if this.speakers.turn == turn && this.speakers.elsewhere.is_some() {
                    let event = Event::QueueChanged {
                        previous: Vec::new(),
                        // The queue of this PC would be wrong here.
                        upcoming: coming.and_then(Result::ok).unwrap_or_default(),
                    };
                    this.hear(FromPlayer::Elsewhere(event), cx);
                }
            })
            .ok();
        })
        .detach();
    }

    /// What Kelpline's own player says is only of interest while it is the one that plays.
    /// Returns whether to go on with it.
    pub(super) fn is_from_here(&mut self, event: &Event) -> bool {
        if self.speakers.elsewhere.is_none() {
            return true;
        }
        let plays_here = match event {
            Event::PlaybackState(state) => state.is_active && state.status == Status::Playing,
            Event::DeviceChanged { is_active, .. } => *is_active,
            Event::AuthState { .. } => return true,
            _ => false,
        };
        if plays_here {
            self.come_back();
        }
        plays_here
    }

    /// Gives a command to the other device. Returns whether there is one.
    pub(super) fn steer(&self, command: &Command) -> bool {
        let Some(there) = &self.speakers.elsewhere else {
            return false;
        };
        let Some(client) = self.client() else {
            return false;
        };
        self.speakers.hasty.set(true);
        let (id, command) = (there.id.clone(), command.clone());
        std::thread::spawn(move || {
            if let Some(Err(problem)) = client.account().map(|c| c.steer(&id, &command)) {
                jot(&format!("steering another device: {problem}"));
            }
        });
        true
    }

    pub(super) fn speaker_items(&self, t: Theme, cx: &Context<Self>) -> Vec<AnyElement> {
        let there = self.speakers.elsewhere.as_ref();
        // This PC is always a choice, also before Spotify has noticed it.
        let own = Speaker {
            name: "This PC".to_owned(),
            own: true,
            kind: SpeakerKind::Computer,
            ..Speaker::default()
        };
        let listed = self.speakers.found.iter().filter(|s| !s.own).cloned();
        let here = self.speakers.found.iter().find(|s| s.own);
        let own = Speaker {
            id: here.map(|s| s.id.clone()).unwrap_or_default(),
            ..own
        };
        let mut all: Vec<Speaker> = [own].into_iter().chain(listed).collect();
        if let Some(there) = there
            && !all.iter().any(|s| s.id == there.id)
        {
            all.push(there.clone());
        }
        let alone = all.len() == 1;
        let rows = all.into_iter().enumerate().map(|(i, speaker)| {
            let plays = match there {
                Some(there) => there.id == speaker.id,
                None => speaker.own,
            };
            let about = match (plays, speaker.own) {
                (true, _) => "Playing here",
                (false, true) => "Kelpline",
                (false, false) => speaker.kind.word(),
            };
            let color = if plays { t.signal } else { t.muted };
            let (name, kind) = (speaker.name.clone(), speaker.kind);
            div()
                .id(("speaker", i))
                .tab_index(0)
                .h(px(54.0))
                .px(px(12.0))
                .flex()
                .flex_none()
                .items_center()
                .gap(px(14.0))
                .rounded(corner(12.0))
                .when(plays, |row| row.bg(t.wash(0.12)))
                .cursor_pointer()
                .hover(|s| s.bg(t.raised))
                .focus_visible(|s| s.bg(t.raised))
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.close_menu(cx);
                    if plays {
                        return;
                    }
                    if speaker.id.is_empty() {
                        return this.announce(
                            "Spotify doesn't list this PC yet. Play a song here, then it does.",
                            cx,
                        );
                    }
                    this.move_music(speaker.clone(), cx);
                }))
                .child(glyph(picture_of(kind), 22.0, color))
                .child(two_lines(name, about, t))
                .when(plays, |row| row.child(glyph(icon::check, 18.0, t.signal)))
                .into_any_element()
        });
        let note: Option<SharedString> = match (&self.speakers.problem, self.speakers.loading) {
            (Some(problem), _) => Some(problem.clone()),
            (None, true) if alone => Some("Looking for your devices.".into()),
            (None, false) if alone => {
                Some("Open Spotify on your phone or television, and it shows up here.".into())
            }
            _ => None,
        };
        let head = div()
            .px(px(12.0))
            .pt(px(8.0))
            .pb(px(6.0))
            .child(heading("Play on", t))
            .into_any_element();
        let foot = note.map(|note| {
            let words = label(note, t.muted).px(px(12.0)).py(px(8.0));
            words.into_any_element()
        });
        [head].into_iter().chain(rows).chain(foot).collect()
    }

    /// Opens the list of devices above the button that was pressed.
    pub(super) fn open_speakers(&mut self, at: Point<Pixels>, cx: &mut Context<Self>) {
        self.open_speaker_menu(at, cx);
        self.look_for_speakers(cx);
    }
}
