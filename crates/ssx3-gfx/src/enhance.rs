//! An optional stage between a texture's decoding and its upload: a front
//! end may install an [`Enhancer`] that returns another image for a texture
//! (any size, same aspect ratio, with its mip levels). Without one, nothing
//! here runs. The work is done on a thread of its own: a texture is drawn
//! as it is until its new image is ready.

use std::sync::OnceLock;
use std::sync::mpsc::{Receiver, Sender, channel};

use ssx3_core::hash::HashMap;

use crate::tex::{Decoded, TexKey};

/// What an enhancer knows of a texture.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Source {
    /// The address of its TexInfo.
    pub info: u32,
    /// Its name in the game (zero-padded).
    pub name: [u8; 8],
    /// TexInfo format (`tex::ti::FORMAT`).
    pub format: u32,
    /// Drawn in the 2D layers (menus, HUD), not in the 3D image.
    pub hud: bool,
}

#[derive(Clone, Copy)]
pub struct Enhancer {
    /// The settings for textures of the 2D layers (true) or the 3D image:
    /// 0 for "as it is", else any value that differs between settings.
    pub settings: fn(hud: bool) -> u32,
    /// The new image and its mip levels, or none to keep the texture.
    pub run: fn(&Source, &Decoded, settings: u32) -> Option<Vec<Decoded>>,
}

static ENHANCER: OnceLock<Enhancer> = OnceLock::new();

/// Install the enhancer (once; later calls are ignored).
pub fn set_enhancer(e: Enhancer) {
    let _ = ENHANCER.set(e);
}

/// The settings now in force for a texture of the 2D layers, or not.
pub fn settings(hud: bool) -> u32 {
    ENHANCER.get().map_or(0, |e| (e.settings)(hud))
}

type Key = (TexKey, u32);
type Image = Option<Vec<Decoded>>;

/// Textures of one TexInfo enhanced within [`WINDOW`] frames before it is
/// taken for an animation, and left as it is.
const REPEATS: u32 = 24;
const WINDOW: u64 = 600;
/// Frames after a change of settings whose images are waited for (the
/// overlay runs only a few frames to show a change).
const WAITED: u64 = 3;

pub(crate) enum Answer {
    /// Draw this image.
    Ready(Vec<Decoded>),
    /// Draw the texture as it is, for good.
    Keep,
    /// Draw the texture as it is, and ask again.
    Later,
}

#[derive(Default)]
pub(crate) struct Queue {
    worker: Option<(Sender<Job>, Receiver<(Key, Image)>)>,
    waiting: HashMap<Key, ()>,
    done: HashMap<Key, (Image, u64)>,
    seen: HashMap<u32, (u32, u64)>,
    last: Option<([u32; 2], u64)>,
}

struct Job(Key, Source, Decoded);

impl Queue {
    /// The image for texture `key` under `settings` (not 0).
    pub fn get(
        &mut self,
        key: TexKey,
        settings: u32,
        frame: u64,
        source: Source,
        decoded: impl FnOnce() -> Option<Decoded>,
    ) -> Answer {
        let Some(e) = ENHANCER.get().copied() else {
            return Answer::Keep;
        };
        let now = [self::settings(false), self::settings(true)];
        let changed = match self.last {
            Some((s, at)) if s == now => at,
            _ => {
                self.last = Some((now, frame));
                frame
            }
        };
        let wait = frame < changed + WAITED;
        self.collect(frame);
        let k = (key, settings);
        if let Some((image, _)) = self.done.remove(&k) {
            return image.map_or(Answer::Keep, Answer::Ready);
        }
        if !wait && self.waiting.contains_key(&k) {
            return Answer::Later;
        }
        let Some(d) = decoded() else {
            return Answer::Keep;
        };
        let s = self.seen.entry(source.info).or_insert((0, frame));
        if frame - s.1 > WINDOW {
            *s = (0, frame);
        }
        s.0 += 1;
        if s.0 > REPEATS {
            return Answer::Keep;
        }
        if wait {
            return (e.run)(&source, &d, settings).map_or(Answer::Keep, Answer::Ready);
        }
        if self.worker.is_none() {
            let (jobs, todo) = channel::<Job>();
            let (out, images) = channel();
            let thread = std::thread::Builder::new().name("ssx3-textures".into());
            let spawned = thread.spawn(move || {
                for Job(k, source, d) in todo {
                    if out.send((k, (e.run)(&source, &d, k.1))).is_err() {
                        break;
                    }
                }
            });
            if spawned.is_err() {
                return Answer::Keep;
            }
            self.worker = Some((jobs, images));
        }
        if let Some((jobs, _)) = &self.worker
            && jobs.send(Job(k, source, d)).is_ok()
        {
            self.waiting.insert(k, ());
            return Answer::Later;
        }
        Answer::Keep
    }

    /// Take what the worker has finished, and drop what nobody came for.
    fn collect(&mut self, frame: u64) {
        if let Some((_, images)) = &self.worker {
            while let Ok((k, image)) = images.try_recv() {
                self.waiting.remove(&k);
                self.done.insert(k, (image, frame));
            }
        }
        self.done.retain(|_, (_, at)| frame - *at < WINDOW);
        self.seen.retain(|_, (_, at)| frame - *at <= WINDOW);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn key(n: u32) -> TexKey {
        TexKey {
            info: n,
            pixels: 0,
            clut: 0,
            format: 0xb,
            tex0: 0,
            texa: 0,
            hash: n as u64,
        }
    }

    fn one() -> Option<Decoded> {
        Some(Decoded {
            width: 1,
            height: 1,
            rgba: vec![7],
        })
    }

    /// Waited for right after a change of settings, then done behind the
    /// frames; a texture that keeps changing is left alone.
    #[test]
    fn images_come_at_once_then_later_and_animations_are_left() {
        set_enhancer(Enhancer {
            settings: |hud| hud as u32,
            run: |_, d, s| {
                Some(vec![Decoded {
                    width: 1,
                    height: 1,
                    rgba: vec![d.rgba[0] + s],
                }])
            },
        });
        assert_eq!((settings(false), settings(true)), (0, 1));
        let src = Source {
            info: 1,
            name: *b"menu\0\0\0\0",
            format: 0xb,
            hud: true,
        };
        let mut q = Queue::default();
        let first = q.get(key(1), 1, 0, src, one);
        assert!(matches!(first, Answer::Ready(i) if i[0].rgba == [8]));
        assert!(matches!(q.get(key(2), 1, 100, src, one), Answer::Later));
        let mut frame = 101;
        loop {
            match q.get(key(2), 1, frame, src, || panic!("decoded twice")) {
                Answer::Ready(i) => break assert_eq!(i[0].rgba, [8]),
                Answer::Later => std::thread::sleep(std::time::Duration::from_millis(1)),
                Answer::Keep => panic!("lost"),
            }
            frame += (frame < 400) as u64;
        }
        let last = (3..40).map(|n| q.get(key(n), 1, 401, src, one)).last();
        assert!(matches!(last, Some(Answer::Keep)));
    }
}
