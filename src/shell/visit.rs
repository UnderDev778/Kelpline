//! Spotify's own pages inside Kelpline, for the few things that only its user can do
//! there: signing in, making the entry that Spotify asks for before it shows playlists,
//! and agreeing to that. Kelpline fills in what it can and notices by itself when each is
//! done, so nothing has to be copied. It never sees a password, and never presses what
//! makes someone agree to something.

use std::{
    rc::Rc,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
    thread,
};

use gpui::{AnyElement, Context, div, prelude::*};
use kelp_embed::{Ask, Errand, Heard, Line};
use kelp_spotify::{
    account,
    auth::{ClientId, REGISTERED_REDIRECT},
};

use super::{
    Shell,
    browse::Place,
    small::Spotted,
    view::{button, heading, label},
};
use crate::{
    settings::{beside_settings, jot},
    shape::px,
    theme::Theme,
};

/// The page of Spotify's that is open.
pub(super) struct Visit {
    errand: Errand,
    line: Line,
    place: Rc<Spotted>,
    alone: Option<Alone>,
}

/// A browser that is there only for a visit, while the small player isn't on.
struct Alone {
    line: Line,
    ends: Arc<AtomicBool>,
}

impl Drop for Alone {
    fn drop(&mut self) {
        self.ends.store(true, Ordering::Relaxed);
        self.line.ask(Ask::Leave);
    }
}

impl Shell {
    /// The one button for everybody: whole songs of Spotify's, in its small player. It
    /// needs no code and no key, and a Free account is enough.
    pub(super) fn log_in(&mut self, cx: &mut Context<Self>) {
        if !self.settings.small_player {
            self.use_small(cx);
        }
        self.sign_in_small(cx);
    }

    /// Connects the account, so that its playlists are here. The user's own entry with
    /// Spotify is made first if there is none.
    pub(super) fn bring_playlists(&mut self, cx: &mut Context<Self>) {
        match account::known_app() {
            Some(_) => self.connect_again(cx),
            None => self.visit(Errand::MakeApp, cx),
        }
    }

    /// Opens one of Spotify's pages in place of Kelpline's.
    pub(super) fn visit(&mut self, errand: Errand, cx: &mut Context<Self>) {
        let small = self.small.line();
        let alone = match (&small, self.visit.take().and_then(|open| open.alone)) {
            (Some(_), _) => None,
            (None, Some(alone)) => Some(alone),
            (None, None) => self.open_alone(cx),
        };
        let Some(line) = small.or_else(|| Some(alone.as_ref()?.line.clone())) else {
            return self.go_outside(errand, cx);
        };
        line.ask(Ask::Visit(errand.clone()));
        self.visit = Some(Visit {
            errand,
            // The window that was told before is gone.
            place: Spotted::new(Some(line.clone()), Ask::Site),
            line,
            alone,
        });
        if !matches!(self.place, Place::SignIn) {
            self.go_to(Place::SignIn, cx);
        }
        cx.notify();
    }

    fn open_alone(&mut self, cx: &mut Context<Self>) -> Option<Alone> {
        let (parent, folder) = (self.handle?, beside_settings("browser")?);
        let (line, end) = kelp_embed::line();
        let ends = Arc::new(AtomicBool::new(false));
        let (outbox, messages) = async_channel::unbounded();
        let until = ends.clone();
        thread::spawn(move || {
            let ended = kelp_embed::run(parent, &folder, None, false, end, &until, |heard| {
                match heard {
                    Heard::SignedIn | Heard::Made(_) => outbox.send_blocking(Ok(heard)).is_ok(),
                    // Nothing plays in this one.
                    _ => true,
                }
            });
            if let Err(problem) = ended {
                let _ = outbox.send_blocking(Err(problem));
            }
        });
        cx.spawn(async move |this, cx| {
            while let Ok(message) = messages.recv().await {
                let told = this.update(cx, |this, cx| match message {
                    Ok(Heard::Made(id)) => this.made_app(&id, cx),
                    Ok(_) => this.signed_in(cx),
                    Err(problem) => {
                        jot(&format!("Spotify's page: {problem}"));
                        if let Some(visit) = this.visit.take() {
                            this.go_back(cx);
                            this.go_outside(visit.errand, cx);
                        }
                    }
                });
                if told.is_err() {
                    return;
                }
            }
        })
        .detach();
        Some(Alone { line, ends })
    }

    /// Does the same in the user's own browser. Only the small player can't be signed in
    /// from there.
    fn go_outside(&mut self, errand: Errand, cx: &mut Context<Self>) {
        match errand {
            Errand::SignIn => self.announce("Windows' web view can't be opened.", cx),
            Errand::MakeApp => {
                crate::outside::copy(REGISTERED_REDIRECT.to_owned(), cx);
                crate::outside::open(super::CREATE_URL, cx);
                let lossless = self.assist.as_ref().is_some_and(|assist| assist.lossless);
                self.begin_assist(lossless, cx);
                if let Some(assist) = &mut self.assist {
                    assist.outside = true;
                }
            }
            Errand::Agree(address) => crate::outside::open(&address, cx),
        }
    }

    /// Closes Spotify's page and goes back to where the user was. Returns whether one was
    /// open.
    pub(super) fn end_visit(&mut self, cx: &mut Context<Self>) -> bool {
        let open = self.close_visit();
        if matches!(self.place, Place::SignIn) {
            self.go_back(cx);
        }
        self.back.retain(|place| !matches!(place, Place::SignIn));
        open
    }

    fn close_visit(&mut self) -> bool {
        let Some(visit) = self.visit.take() else {
            return false;
        };
        visit.place.show(false);
        visit.line.ask(Ask::Leave);
        true
    }

    /// Spotify has made the user's entry. All that is left is agreeing to it.
    pub(super) fn made_app(&mut self, id: &str, cx: &mut Context<Self>) {
        let Ok(id) = ClientId::parse(id) else { return };
        // It was made by someone who signed in, in the browser that the player uses too.
        self.settings.signed_in = true;
        self.save_settings();
        // If the rest is put off, it needn't be made again.
        if let Err(problem) = account::remember_app(&id) {
            jot(&format!("the client ID can't be kept: {problem}"));
        }
        self.sign_in_to(id, cx);
    }

    /// Closes the page when the user has gone elsewhere, and hides it while something of
    /// Kelpline's would lie under it.
    pub(super) fn tend_visit(&mut self, covered: bool) {
        let Some(visit) = &self.visit else { return };
        if matches!(self.place, Place::SignIn) {
            return visit.place.show(!covered);
        }
        if matches!(visit.errand, Errand::Agree(_)) {
            self.cancel_sign_in();
        }
        self.close_visit();
        self.back.retain(|place| !matches!(place, Place::SignIn));
    }

    fn put_off(&mut self, cx: &mut Context<Self>) {
        match self.visit.as_ref().map(|visit| &visit.errand) {
            Some(Errand::SignIn) => return self.sign_in_later(cx),
            Some(Errand::Agree(_)) => self.cancel_sign_in(),
            _ => {}
        }
        self.end_visit(cx);
    }

    /// Spotify's page, with a line about it on top.
    pub(super) fn visit_page(&self, t: Theme, cx: &Context<Self>) -> AnyElement {
        let errand = self.visit.as_ref().map(|visit| &visit.errand);
        let lossless = self.assist.as_ref().is_some_and(|assist| assist.lossless);
        let (name, about) = match errand {
            Some(Errand::MakeApp) if lossless => (
                "The first step to lossless",
                "Spotify wants an entry of your own for this, which needs Premium. Kelpline fills it in: read Spotify's terms, tick them and press Save. If you have an entry already, open it in Spotify's list instead.",
            ),
            Some(Errand::MakeApp) => (
                "Bring your playlists here",
                "Spotify wants an entry of your own for this, which needs Premium. Kelpline fills it in: read Spotify's terms, tick them and press Save. If you have an entry already, open it in Spotify's list instead.",
            ),
            Some(Errand::Agree(_)) => (
                "One last press",
                "Press Agree on Spotify's page, and your playlists and liked songs are here.",
            ),
            _ => (
                "Log in with Spotify",
                "Once, with a Free or Premium account. This is Spotify's own page, so Kelpline never sees your password.",
            ),
        };
        let outside = errand.is_some_and(|errand| *errand != Errand::SignIn);
        let row = div()
            .px(px(24.0))
            .pt(px(20.0))
            .pb(px(14.0))
            .flex()
            .flex_none()
            .items_center()
            .gap(px(12.0))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .child(heading(name, t))
                    .child(label(about, t.muted)),
            )
            .when(outside, |row| {
                row.child(button(
                    "visit-outside",
                    "Use my browser",
                    false,
                    t,
                    cx.listener(|this, _, _, cx| {
                        let errand = this.visit.as_ref().map(|visit| visit.errand.clone());
                        this.end_visit(cx);
                        if let Some(errand) = errand {
                            this.go_outside(errand, cx);
                        }
                    }),
                ))
            })
            .child(button(
                "sign-in-cancel",
                "Later",
                false,
                t,
                cx.listener(|this, _, _, cx| this.put_off(cx)),
            ));
        let site = div()
            .relative()
            .flex_1()
            .min_h_0()
            .mx(px(12.0))
            .mb(px(12.0))
            .child(
                label("Opening Spotify's page.", t.muted)
                    .absolute()
                    .top(px(20.0))
                    .left(px(12.0)),
            )
            .children(self.visit.as_ref().map(|visit| visit.place.hold()));
        div()
            .size_full()
            .flex()
            .flex_col()
            .child(row)
            .child(site)
            .into_any_element()
    }
}
