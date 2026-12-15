//! Description gallery for a direct Kitty terminal. Document slots are stable
//! before any I/O. The renderer never owns a GitHub URL or parses image data.
use crate::{
    app::{App, Page},
    description::{self, Images},
    document::{Band, DocRow, RowPlacement, Section},
    domain::{PrSummary, Repo},
    github::GitHub,
    ui::{self, Geometry},
};
use image::{DynamicImage, ImageReader, RgbaImage};
use ratatui::{
    Frame,
    layout::{Rect, Size},
    text::Line,
};
use ratatui_image::{
    protocol::kitty::{Kitty, KittyOptions},
    sliced::{SlicedImage, SlicedProtocol},
};
use resvg::{tiny_skia, usvg};
use std::{
    io::{self, Cursor, Write},
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
        mpsc,
    },
    thread,
};

const HEIGHT: u16 = 12;
const WIDTH: u16 = 88;

#[derive(Clone)]
struct Description {
    repo: Repo,
    pr: PrSummary,
    sources: Vec<String>,
}

#[derive(Default)]
pub struct Layout {
    enabled: bool,
    description: Option<Arc<Description>>,
    starts: Vec<usize>,
}

impl Layout {
    pub(crate) fn for_navigation(&self) -> Self {
        Self {
            enabled: self.enabled,
            ..Self::default()
        }
    }

    pub(crate) fn refresh(&mut self) {
        // The new identity also retries a failed download for an unchanged PR.
        if let Some(d) = &mut self.description {
            Arc::make_mut(d);
        }
    }

    pub fn detect() -> Self {
        let term = std::env::var("TERM").unwrap_or_default();
        Self {
            enabled: (term == "xterm-kitty" || std::env::var_os("KITTY_WINDOW_ID").is_some())
                && std::env::var_os("TMUX").is_none()
                && std::env::var_os("STY").is_none()
                && !term.starts_with("screen")
                && !term.starts_with("tmux"),
            ..Self::default()
        }
    }

    pub(crate) fn reserve(&mut self, repo: &Repo, pr: Option<&PrSummary>, rows: &mut Vec<DocRow>) {
        let Some(pr) = pr.filter(|_| self.enabled) else {
            self.description = None;
            return;
        };
        let Some(start) = rows
            .iter()
            .position(|r| r.band == Some(Band::Section(Section::Ci)))
        else {
            self.description = None;
            return;
        };
        if !self.description.as_ref().is_some_and(|d| {
            d.repo == *repo
                && d.pr.number == pr.number
                && d.pr.head_sha == pr.head_sha
                && d.pr.body == pr.body
        }) {
            self.description = Some(Arc::new(Description {
                repo: repo.clone(),
                pr: pr.clone(),
                sources: description::references(&pr.body),
            }));
        }
        let count = self.description.as_ref().unwrap().sources.len();
        self.starts.clear();
        if count == 0 {
            return;
        }
        // Anchor each preview to its caption, including mixed Markdown/HTML.
        // If a renderer omitted a caption, retain the image before CI instead.
        let mut positions = vec![start; count];
        for (row, line) in rows[..start].iter().enumerate().rev() {
            if let RowPlacement::ImageCaption(mask) = line.placement {
                for (index, pos) in positions.iter_mut().enumerate() {
                    if mask & (1 << index) != 0 {
                        *pos = row + 1;
                    }
                }
            }
        }
        // Shift a potentially huge diff once. All remaining moves are
        // confined to the description prefix.
        let mut slots: Vec<_> = positions.into_iter().enumerate().collect();
        slots.sort_by_key(|&(_, pos)| pos);
        self.starts.resize(count, 0);
        rows.splice(
            start..start,
            (0..count * HEIGHT as usize).map(|_| DocRow::prose(Line::default())),
        );
        for (prior, (index, pos)) in slots.into_iter().enumerate() {
            let at = pos + prior * HEIGHT as usize;
            self.starts[index] = at;
            rows[at..start + count * HEIGHT as usize].rotate_right(HEIGHT as usize);
        }
    }

    fn current(&self, page: Page) -> Option<&Arc<Description>> {
        self.description
            .as_ref()
            .filter(|d| page == Page::Review && !d.sources.is_empty())
    }
}

struct Picture {
    id: u32,
    protocol: SlicedProtocol,
    visible_once: bool,
}

struct Job {
    handle: thread::JoinHandle<Images>,
    receiver: mpsc::Receiver<Option<(u32, Kitty)>>,
}

struct Session {
    owner: Arc<Description>,
    cancel: Arc<AtomicBool>,
    job: Option<Job>,
    bytes: Option<Images>,
    width: u16,
    pictures: Vec<Option<Picture>>,
}

impl Session {
    fn release(&mut self, output: &mut impl Write) -> io::Result<()> {
        for picture in self.pictures.drain(..).flatten().filter(|p| p.visible_once) {
            write!(output, "\x1b_Ga=d,d=I,i={},q=2\x1b\\", picture.id)?;
        }
        output.flush()
    }
}

pub struct Gallery {
    host: String,
    session: Option<Session>,
    retiring: Option<thread::JoinHandle<Images>>,
}

impl Gallery {
    pub fn new(host: String) -> Self {
        Self {
            host,
            session: None,
            retiring: None,
        }
    }

    pub fn is_active(&self) -> bool {
        self.retiring.is_some() || self.session.as_ref().is_some_and(|s| s.job.is_some())
    }

    pub fn clear(&mut self, output: &mut impl Write) -> io::Result<()> {
        if let Some(mut session) = self.session.take() {
            session.cancel.store(true, Ordering::Relaxed);
            self.retiring = session.job.take().map(|j| j.handle);
            session.release(output)?;
        }
        Ok(())
    }

    pub fn drive(
        &mut self,
        app: &App,
        geometry: Geometry,
        output: &mut impl Write,
    ) -> io::Result<bool> {
        // At most one decoder/download at a time, even while flipping between
        // PRs. Never wait for cancelled I/O on the interactive thread.
        if let Some(job) = &self.retiring {
            if !job.is_finished() {
                return Ok(false);
            }
            let _ = self.retiring.take().unwrap().join();
        }
        let Some(owner) = app.pictures.current(app.page) else {
            self.clear(output)?;
            return Ok(false);
        };
        if self
            .session
            .as_ref()
            .is_some_and(|s| !Arc::ptr_eq(&s.owner, owner))
        {
            self.clear(output)?;
            return Ok(true);
        }
        let width = geometry.content.width.saturating_sub(2).min(WIDTH);
        let session = self.session.get_or_insert_with(|| Session {
            owner: owner.clone(),
            cancel: Arc::new(AtomicBool::new(false)),
            job: None,
            bytes: None,
            width: 0,
            pictures: Vec::new(),
        });
        if let Some(job) = &session.job {
            // Test completion before draining to never miss a last message.
            let finished = job.handle.is_finished();
            let previous = session.pictures.len();
            session
                .pictures
                .extend(job.receiver.try_iter().map(|entry| {
                    entry.map(|(id, kitty)| Picture {
                        id,
                        protocol: SlicedProtocol::Kitty(kitty),
                        visible_once: false,
                    })
                }));
            if finished {
                session.bytes = session.job.take().unwrap().handle.join().ok();
            }
            return Ok(finished || previous != session.pictures.len());
        }
        if width == 0 || width == session.width {
            return Ok(false);
        }
        session.release(output)?;
        session.width = width;
        let host = self.host.clone();
        let owner = owner.clone();
        let cancel = session.cancel.clone();
        let cached = session.bytes.take();
        let demo = app.demo;
        let (sender, receiver) = mpsc::channel();
        let handle = thread::spawn(move || {
            let fonts = usvg::FontdbResolver::system();
            let ready = |bytes: Option<&[u8]>| {
                if !cancel.load(Ordering::Relaxed) {
                    let _ = sender.send(bytes.and_then(|b| encode(b, width, &fonts)));
                }
            };
            if let Some(images) = cached.or_else(|| demo.then(Images::demo)) {
                for src in &owner.sources {
                    ready(images.get(src));
                }
                images
            } else {
                GitHub::new(owner.repo.clone(), host, cancel.clone()).read_description_images(
                    &owner.pr,
                    &owner.sources,
                    ready,
                )
            }
        });
        session.job = Some(Job { handle, receiver });
        Ok(true)
    }

    // Paint after selection capture. Neither copied text nor a frozen
    // selection may retain image transfers or Unicode placeholder cells.
    pub fn draw(&mut self, frame: &mut Frame, app: &App, geometry: Geometry) {
        let Some(owner) = app.pictures.current(app.page) else {
            return;
        };
        if geometry.draft_overview
            || app.selection.active()
            || !ui::canonical_keys_available(app)
            || geometry.content.width < 3
        {
            return;
        }
        let area = Rect {
            x: geometry.content.x + 1,
            width: geometry.content.width - 2,
            ..geometry.content
        };
        let ready = self
            .session
            .as_mut()
            .filter(|s| Arc::ptr_eq(&s.owner, owner) && s.width == area.width.min(WIDTH));
        let finished = ready.as_ref().is_some_and(|s| s.job.is_none());
        let mut ready = ready.map(|s| &mut s.pictures);
        for index in 0..owner.sources.len() {
            let start = app.pictures.starts[index];
            let top = geometry.content_start;
            if start + HEIGHT as usize <= top || start >= top + area.height as usize {
                continue;
            }
            let offset = (start as isize - top as isize) as i16;
            if let Some(picture) = ready
                .as_mut()
                .and_then(|p| p.get_mut(index))
                .and_then(Option::as_mut)
            {
                picture.visible_once = true;
                frame.render_widget(
                    SlicedImage::new(&picture.protocol, (0, offset).into()),
                    area,
                );
            } else {
                let label = if finished || ready.as_ref().is_some_and(|p| index < p.len()) {
                    "Image unavailable"
                } else {
                    "Loading image…"
                };
                frame.render_widget(
                    Line::raw(label),
                    Rect::new(area.x, area.y + offset.max(0) as u16, area.width, 1),
                );
            }
        }
    }
}

impl Drop for Gallery {
    fn drop(&mut self) {
        // Normal exit clears the terminal before joining the last read.
        if let Some(mut session) = self.session.take() {
            session.cancel.store(true, Ordering::Relaxed);
            self.retiring = session.job.take().map(|j| j.handle);
        }
        if let Some(job) = self.retiring.take() {
            let _ = job.join();
        }
    }
}

fn encode(bytes: &[u8], width: u16, fonts: &usvg::FontdbResolver) -> Option<(u32, Kitty)> {
    // The terminal scales to the cell rectangle. Supersample the preview
    // slightly, never rasterize the full intrinsic dimensions of a diagram.
    let w = u32::from(width) * 12;
    let h = u32::from(HEIGHT) * 24;
    let image = if description::mime(bytes)? == "image/svg+xml" {
        let resolvers = usvg::Resolvers {
            font: fonts,
            image_href: usvg::ImageHrefResolver {
                resolve_string: Box::new(|_, _, _| None),
                resolve_data: Box::new(|_, _, _, _| None),
            },
        };
        let options = usvg::Options {
            max_depth: 64,
            ..Default::default()
        };
        let tree =
            usvg::Tree::from_str(std::str::from_utf8(bytes).ok()?, &options, &resolvers).ok()?;
        // Patterns allocate their own, potentially enormous, tile surfaces.
        // Filters also require intermediate surfaces outside our viewport.
        if !tree.patterns().is_empty() || !tree.filters().is_empty() {
            return None;
        }
        let size = tree.size();
        let scale = (w as f32 / size.width()).min(h as f32 / size.height());
        if !scale.is_finite() {
            return None;
        }
        let mut pixmap = tiny_skia::Pixmap::new(
            ((size.width() * scale).ceil() as u32).clamp(1, w),
            ((size.height() * scale).ceil() as u32).clamp(1, h),
        )?;
        resvg::render(
            &tree,
            tiny_skia::Transform::from_scale(scale, scale),
            &mut pixmap.as_mut(),
        );
        let rgba = RgbaImage::from_fn(pixmap.width(), pixmap.height(), |x, y| {
            let p = pixmap.pixel(x, y).unwrap().demultiply();
            image::Rgba([p.red(), p.green(), p.blue(), p.alpha()])
        });
        DynamicImage::ImageRgba8(rgba)
    } else {
        let mut reader = ImageReader::new(Cursor::new(bytes))
            .with_guessed_format()
            .ok()?;
        let mut limits = image::Limits::default();
        limits.max_image_width = Some(16384);
        limits.max_image_height = Some(16384);
        limits.max_alloc = Some(96 * 1024 * 1024);
        reader.limits(limits);
        reader.decode().ok()?.thumbnail(w, h)
    };
    let size = Size::new(
        image.width().div_ceil(12) as u16,
        image.height().div_ceil(24) as u16,
    );
    let id = fastrand::u32(1..=0xffffff);
    let mut options = KittyOptions::default();
    options.compress = true;
    Some((id, Kitty::new(image, size, id, options).ok()?))
}

#[cfg(test)]
#[path = "../tests/unit/pictures.rs"]
mod tests;
