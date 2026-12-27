//! Cover art in memory, opened no larger than it is shown. How much is kept has a
//! limit, and nothing is saved to disk.

use std::{collections::HashMap, sync::Arc};

use gpui::{App, RenderImage};
use image::{DynamicImage, Frame, imageops::FilterType};

/// Room for about 55 covers at Spotify's usual 300 px, or over a thousand of the
/// small ones in lists. A picture on screen has always been used most recently.
const ROOM: usize = 20 * 1024 * 1024;
/// Fast scrolling asks for more than is worth loading; the newest win.
const QUEUE: usize = 48;
const PARALLEL: usize = 6;

/// How large a picture is needed. The same address can be kept in several sizes.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Size {
    /// In lists.
    Small,
    /// For the covers on pages. They take less than a third of a usual one.
    Medium,
    /// Everywhere else.
    Usual,
    /// On screens where the usual ones would look soft.
    Large,
}

impl Size {
    /// The least that is sharp when shown this many screen pixels wide.
    pub fn for_width(pixels: f32) -> Self {
        match pixels {
            ..=76.0 => Self::Small,
            ..=190.0 => Self::Medium,
            ..=360.0 => Self::Usual,
            _ => Self::Large,
        }
    }

    fn most(self) -> u32 {
        match self {
            Self::Small => 96,
            Self::Medium => 200,
            Self::Usual => 360,
            Self::Large => 720,
        }
    }
}

pub type Key = (String, Size);

enum Slot {
    Loading,
    Ready {
        image: Arc<RenderImage>,
        used: u64,
        /// Whether its bytes were handed back after the graphics card got them.
        rests: bool,
    },
    Failed,
}

#[derive(Default)]
pub struct Pictures {
    slots: HashMap<Key, Slot>,
    queue: Vec<Key>,
    loading: usize,
    clock: u64,
}

/// Opens a downloaded picture, shrunk if it is larger than this size needs. This
/// takes a moment, so keep it off the window's thread.
pub fn open(bytes: &[u8], size: Size) -> Option<Arc<RenderImage>> {
    let picture = image::load_from_memory(bytes).ok()?;
    let most = size.most();
    let picture = match picture.width().max(picture.height()) > most {
        true => picture.resize(most, most, FilterType::Triangle),
        false => picture,
    };
    Some(Arc::new(render(picture)))
}

fn render(picture: DynamicImage) -> RenderImage {
    let mut pixels = picture.into_rgba8();
    // The graphics card takes blue first.
    for pixel in pixels.as_chunks_mut::<4>().0 {
        pixel.swap(0, 2);
    }
    RenderImage::new(vec![Frame::new(pixels)])
}

fn weight(image: &RenderImage) -> usize {
    image.as_bytes(0).map_or(0, <[u8]>::len)
}

impl Pictures {
    /// The picture if it is ready. If not, it joins the queue.
    pub fn get(&mut self, address: &str, size: Size) -> Option<Arc<RenderImage>> {
        self.clock += 1;
        let key = (address.to_owned(), size);
        match self.slots.get_mut(&key) {
            Some(Slot::Ready { image, used, .. }) => {
                *used = self.clock;
                return Some(image.clone());
            }
            Some(_) => return None,
            None => {}
        }
        if !self.queue.contains(&key) {
            if self.queue.len() == QUEUE {
                self.queue.remove(0);
            }
            self.queue.push(key);
        }
        None
    }

    pub fn has_failed(&self, address: &str, size: Size) -> bool {
        let slot = self.slots.get(&(address.to_owned(), size));
        matches!(slot, Some(Slot::Failed))
    }

    /// The next one to download, if there is room for another.
    pub fn next(&mut self) -> Option<Key> {
        if self.loading >= PARALLEL {
            return None;
        }
        let key = self.queue.pop()?;
        self.loading += 1;
        self.slots.insert(key.clone(), Slot::Loading);
        Some(key)
    }

    /// Stores a finished download and returns the pictures that must be freed.
    fn finish(&mut self, key: Key, image: Option<Arc<RenderImage>>) -> Vec<Arc<RenderImage>> {
        self.loading = self.loading.saturating_sub(1);
        self.clock += 1;
        let slot = match image {
            Some(image) => Slot::Ready {
                image,
                used: self.clock,
                rests: false,
            },
            None => Slot::Failed,
        };
        self.slots.insert(key, slot);

        let mut ready: Vec<(u64, usize, Key)> = Vec::new();
        for (key, slot) in &self.slots {
            if let Slot::Ready { image, used, .. } = slot {
                ready.push((*used, weight(image), key.clone()));
            }
        }
        let mut total: usize = ready.iter().map(|(_, weight, _)| weight).sum();
        let mut freed = Vec::new();
        if total > ROOM {
            ready.sort_unstable_by_key(|(used, ..)| *used);
            for (_, weight, key) in ready {
                if total <= ROOM {
                    break;
                }
                total -= weight;
                if let Some(Slot::Ready { image, .. }) = self.slots.remove(&key) {
                    freed.push(image);
                }
            }
        }
        freed
    }

    /// Keeps a picture that didn't come from an address.
    pub fn put(&mut self, key: Key, image: Option<Arc<RenderImage>>, cx: &mut App) {
        self.queue.retain(|k| *k != key);
        self.loading += 1;
        self.store(key, image, cx);
    }

    pub fn store(&mut self, key: Key, image: Option<Arc<RenderImage>>, cx: &mut App) {
        for old in self.finish(key, image) {
            // The graphics card has a copy of its own.
            cx.drop_image(old, None);
        }
    }

    /// Hands back the memory of all pictures since the last time. The graphics card has
    /// copies of those that were shown, and those are what is drawn.
    pub fn rest(&mut self) {
        for slot in self.slots.values_mut() {
            if let Slot::Ready { image, rests, .. } = slot
                && !std::mem::replace(rests, true)
            {
                kelp_windows::memory::unload(image.as_bytes(0).unwrap_or_default());
            }
        }
    }

    /// Frees everything, for when an account is disconnected.
    pub fn clear(&mut self, cx: &mut App) {
        self.queue.clear();
        for (_, slot) in self.slots.drain() {
            if let Slot::Ready { image, .. } = slot {
                cx.drop_image(image, None);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn square(side: u32) -> Option<Arc<RenderImage>> {
        Some(Arc::new(render(DynamicImage::new_rgba8(side, side))))
    }

    fn key(n: usize) -> Key {
        (n.to_string(), Size::Usual)
    }

    #[test]
    fn the_least_recently_shown_pictures_are_freed_when_there_is_no_room() {
        let mut p = Pictures::default();
        // Four of these fill it.
        let side = ((ROOM / 4 / 4) as f64).sqrt() as u32;
        for i in 0..4 {
            assert!(p.finish(key(i), square(side)).is_empty());
        }
        assert!(p.get("0", Size::Usual).is_some());
        assert_eq!(p.finish(key(9), square(side)).len(), 1);
        assert!(p.get("0", Size::Usual).is_some() && p.get("9", Size::Usual).is_some());
        assert!(p.get("1", Size::Usual).is_none());
        // Many small ones fit where a large one was.
        for i in 100..200 {
            p.finish((i.to_string(), Size::Small), square(64));
        }
        assert!(p.get("100", Size::Small).is_some());
    }

    #[test]
    fn downloads_are_limited_and_never_repeated() {
        let mut p = Pictures::default();
        for i in 0..100 {
            assert!(p.get(&i.to_string(), Size::Usual).is_none());
        }
        assert_eq!(p.queue.len(), QUEUE);
        assert_eq!(p.next(), Some(key(99)));
        p.get("99", Size::Usual);
        assert!(!p.queue.contains(&key(99)));
        while p.next().is_some() {}
        assert_eq!(p.loading, PARALLEL);
        p.finish(key(99), open(b"<html>", Size::Usual));
        assert!(p.has_failed("99", Size::Usual) && !p.has_failed("99", Size::Small));
        assert!(p.get("99", Size::Usual).is_none());
        assert!(!p.queue.contains(&key(99)));
    }

    #[test]
    fn pictures_are_opened_no_larger_than_they_are_shown() {
        let mut file = std::io::Cursor::new(Vec::new());
        DynamicImage::new_rgb8(640, 640)
            .write_to(&mut file, image::ImageFormat::Png)
            .unwrap();
        let width = |size| u32::from(open(file.get_ref(), size).unwrap().size(0).width);
        assert_eq!(width(Size::Small), 96);
        assert_eq!(width(Size::Medium), 200);
        assert_eq!(width(Size::Usual), 360);
        assert_eq!(width(Size::Large), 640);
        assert_eq!(Size::for_width(40.0), Size::Small);
        assert_eq!(Size::for_width(153.0), Size::Medium);
        assert_eq!(Size::for_width(248.0), Size::Usual);
        assert_eq!(Size::for_width(496.0), Size::Large);
    }
}
