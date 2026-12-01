// an artist's page, apple music's moving banner (or its still, or youtube's) behind the round photo and name, about and latest release side by side, then the phone's sections

use super::sections::Look;
use super::shelves::{self, Frame};
use super::Covers;
use crate::backend::ArtistData;
use crate::canvas::apple_art;
use crate::gfx::{Color, Fill, ImageId, Rect};
use crate::theme::{bold, font, SURFACE, TEXT, TEXT_SECONDARY};
use crate::ui::{col, div, icon, id, image, paint, row, text, El, Painter, Ui};
use crate::widgets::{bounce, hover};
use mochy_core::youtube::models::{SongItem, YTItem};

const CARD: Color = Color::hex(0x2e2e2e);
// artist shelves keep their scroll ids apart from home's
const SHELF_BASE: usize = 700;

pub struct ArtistView {
    pub id: String,
    pub name: String,
    pub loaded: Option<Result<ArtistData, String>>,
}

pub enum ArtistAction {
    None,
    Back,
    Retry,
    Play(Vec<SongItem>, bool),
    Radio,
    Open(YTItem),
}

impl ArtistView {
    pub fn new(id: String, name: String) -> Self {
        Self { id, name, loaded: None }
    }

    // the songs the play and shuffle buttons start, from the first section that has songs in it
    pub fn songs(&self) -> Vec<SongItem> {
        let Some(Ok(data)) = &self.loaded else { return Vec::new() };
        data.page
            .sections
            .iter()
            .find_map(|s| {
                let songs: Vec<SongItem> = s.items.iter().filter_map(|i| if let YTItem::Song(x) = i { Some(x.clone()) } else { None }).collect();
                (!songs.is_empty()).then_some(songs)
            })
            .unwrap_or_default()
    }

    // the link to the moving banner, if apple music has one
    pub fn video(&self) -> Option<&str> {
        let Some(Ok(data)) = &self.loaded else { return None };
        data.apple.as_ref()?.video.as_deref()
    }

    // a still for behind the name, apple's banner, youtube's, or the artist's own photo
    fn still(&self, w: f32, h: f32) -> Option<String> {
        let Some(Ok(data)) = &self.loaded else { return None };
        if let Some(t) = data.apple.as_ref().and_then(|a| a.banner.as_deref()) {
            return Some(apple_art(t, (w * 2.0) as u32, (h * 2.0) as u32));
        }
        data.page.banner.clone().or_else(|| data.page.artist.thumbnail.clone())
    }

    #[allow(clippy::too_many_arguments)]
    pub fn view<'a>(&'a self, ui: &mut Ui, covers: &mut Covers<'_>, frame: &Frame, area: Rect, top: f32, live: Option<ImageId>, live_fade: f32) -> (El<'a>, ArtistAction) {
        let mut action = ArtistAction::None;
        if ui.clicked(id("artist-back")) {
            action = ArtistAction::Back;
        }
        if ui.clicked(id("artist-retry")) {
            action = ArtistAction::Retry;
        }
        if ui.clicked(id("artist-play")) {
            action = ArtistAction::Play(self.songs(), false);
        }
        if ui.clicked(id("artist-shuffle")) {
            action = ArtistAction::Play(self.songs(), true);
        }
        if ui.clicked(id("artist-radio")) {
            action = ArtistAction::Radio;
        }
        let hero_h = (area.h * 0.62).clamp(380.0, 620.0);
        let scroll = ui.scroll_offset(id("artist"));
        let still = self.still(area.w, hero_h).and_then(|url| covers.get(&url, area.w, hero_h));
        let thumb = match &self.loaded {
            Some(Ok(d)) => d.page.artist.thumbnail.clone(),
            _ => None,
        };
        let photo = thumb.as_deref().and_then(|u| covers.get(u, 124.0, 124.0));

        // the picture moves at half the page's speed, and fades into black underneath the name
        let backdrop = paint(move |p: &mut Painter<'_>, r: Rect| {
            let drift = scroll * 0.45;
            let pic = Rect::new(r.x, r.y + drift, r.w, r.h);
            p.scene.push_clip(r, 0.0);
            match (still, live) {
                (_, Some(video)) if live_fade > 0.999 => draw_cover(p, video, pic, 16.0 / 9.0, 1.0),
                (Some(s), video) => {
                    p.scene.image(s, pic, 0.0, 1.0);
                    if let Some(v) = video {
                        draw_cover(p, v, pic, 16.0 / 9.0, live_fade);
                    }
                }
                (None, Some(v)) => draw_cover(p, v, pic, 16.0 / 9.0, live_fade),
                (None, None) => p.scene.fill(pic, 0.0, SURFACE),
            }
            p.scene.fill(r, 0.0, Color::BLACK.with_alpha(0.22));
            p.scene.fill(r, 0.0, Fill::Linear { from: (0.0, r.y + r.h * 0.38), to: (0.0, r.bottom()), start: Color::TRANSPARENT, end: Color::BLACK });
            p.scene.pop_clip();
        })
        .absolute(Some(0.0), Some(0.0), None, Some(0.0))
        .h(hero_h);

        let (subscribers, listeners) = match &self.loaded {
            Some(Ok(d)) => (d.page.subscribers.clone(), d.page.monthly_listeners.clone()),
            _ => (None, None),
        };
        let line = [subscribers, listeners].into_iter().flatten().collect::<Vec<_>>().join(" · ");
        let avatar = match photo {
            Some(img) => image(img).size(124.0, 124.0).radius(62.0).stroke(2.0, Color::WHITE.with_alpha(0.18)),
            None => row().size(124.0, 124.0).radius(62.0).center().bg(SURFACE).child(icon("artist", 40.0, TEXT_SECONDARY)),
        };
        let buttons = row()
            .gap(12.0)
            .align_center()
            .child(pill(ui, "artist-play", "play", "Play"))
            .child(round(ui, "artist-shuffle", "shuffle"))
            .child(round(ui, "artist-radio", "radio"));
        let name_block = col()
            .grow(1.0)
            .min_w(0.0)
            .gap(6.0)
            .child(avatar.margin(0.0, 0.0, 14.0, 0.0).shadow(16.0, 40.0, Color::BLACK.with_alpha(0.4)))
            .child(text(self.name.as_str(), bold(64.0, TEXT).tracking(-0.05).lines(2)))
            .child_if(!line.is_empty(), || text(line, bold(16.0, Color::WHITE.with_alpha(0.86)).lines(1)));
        let hero = div()
            .w_full()
            .h(hero_h)
            .no_shrink()
            .child(backdrop)
            .child(row().absolute(None, Some(frame.gutter + 8.0), Some(28.0), Some(frame.content_x + 32.0)).align_end().gap(20.0).child(name_block).child(buttons));

        let mut page = col().scroll_y(id("artist")).w_full().h_full().child(hero);
        match &self.loaded {
            None => page = page.child(text("Opening...", font(14.0, TEXT_SECONDARY)).margin(20.0, 0.0, 0.0, frame.content_x + 32.0)),
            Some(Err(message)) => {
                let retry = pill(ui, "artist-retry", "update", "Try again");
                page = page.child(col().gap(14.0).pad(20.0, 0.0, 0.0, frame.content_x + 32.0).child(text(message.clone(), font(14.0, TEXT_SECONDARY))).child(retry));
            }
            Some(Ok(data)) => {
                page = page.child(self.cards(ui, covers, data, frame, &mut action));
                for (i, section) in data.page.sections.iter().enumerate() {
                    if section.items.is_empty() {
                        continue;
                    }
                    page = page.child(shelves::shelf(ui, covers, section, Look::Auto, SHELF_BASE + i, frame, None));
                }
                page = page.child(div().h(140.0));
            }
        }
        let back_me = id("artist-back");
        let lit = hover(ui, back_me);
        let back = row()
            .id(back_me)
            .gap(6.0)
            .px(14.0)
            .py(8.0)
            .radius(999.0)
            .bg(Color::BLACK.with_alpha(0.3 + 0.15 * lit))
            .child(icon("arrowLeft", 14.0, TEXT))
            .child(text("Back", bold(13.0, TEXT)))
            .absolute(Some(top), None, None, Some((frame.content_x + 20.0).max(72.0)));
        (div().w_full().h_full().child(page).child(back), action)
    }

    // about and the latest release, side by side as in the mockup
    fn cards<'a>(&'a self, ui: &mut Ui, covers: &mut Covers<'_>, data: &'a ArtistData, frame: &Frame, action: &mut ArtistAction) -> El<'a> {
        let bio = data.apple.as_ref().and_then(|a| a.bio.clone()).or_else(|| data.page.description.clone()).unwrap_or_else(|| format!("{} on YouTube Music.", self.name));
        // the card shows the first paragraph, since the clamp counts lines per paragraph and the rest would spill past it
        let bio = bio.split('\n').map(str::trim).find(|p| !p.is_empty()).unwrap_or_default().to_string();
        let about = col()
            .w(0.0)
            .grow(1.0)
            .min_w(0.0)
            .h(168.0)
            .p(24.0)
            .gap(10.0)
            .radius(30.0)
            .bg(CARD)
            .clip()
            .child(text("About", bold(19.0, TEXT).tracking(-0.03)))
            .child(text(bio, font(14.0, TEXT_SECONDARY).line_height(1.42).lines(4)));

        // youtube's newest album or single when it has one since that's what can open, and apple's details fill in the rest
        let latest_item = data.page.sections.iter().filter(|s| s.items.iter().any(|i| matches!(i, YTItem::Album(_)))).flat_map(|s| s.items.iter()).find(|i| matches!(i, YTItem::Album(_)));
        let apple_latest = data.apple.as_ref().and_then(|a| a.latest.clone());
        let me = id("artist-latest");
        let lit = hover(ui, me);
        let press = bounce(ui, me, 1.0, 0.98);
        if ui.clicked(me) {
            if let Some(item) = latest_item {
                *action = ArtistAction::Open(item.clone());
            }
        }
        let (name, detail, cover) = match (latest_item, &apple_latest) {
            (Some(YTItem::Album(a)), apple) => {
                let kind = apple.as_ref().map(|r| if r.single { "Single" } else { "Album" }).unwrap_or("Album");
                let when = apple.as_ref().and_then(|r| r.date.clone()).or_else(|| a.year.map(|y| y.to_string())).unwrap_or_default();
                (a.title.clone(), if when.is_empty() { kind.to_string() } else { format!("{kind} · {when}") }, Some(a.thumbnail.clone()))
            }
            (_, Some(r)) => (r.name.clone(), r.date.clone().unwrap_or_default(), r.artwork.as_deref().map(|t| apple_art(t, 300, 300))),
            _ => ("Nothing new yet".to_string(), String::new(), None),
        };
        let art = match cover.as_deref().and_then(|u| covers.get(u, 104.0, 104.0)) {
            Some(img) => image(img).size(104.0, 104.0).radius(16.0).shadow(8.0, 22.0, Color::BLACK.with_alpha(0.4)),
            None => div().size(104.0, 104.0).radius(16.0).bg(SURFACE).no_shrink(),
        };
        let latest = col()
            .id(me)
            .w(0.0)
            .grow(1.0)
            .min_w(0.0)
            .h(168.0)
            .p(24.0)
            .gap(12.0)
            .radius(30.0)
            .bg(CARD.lerp(Color::hex(0x383838), lit))
            .scale(press)
            .child(text("Latest Release", bold(19.0, TEXT).tracking(-0.03)))
            .child(row().gap(16.0).align_center().child(art.size(84.0, 84.0)).child(col().grow(1.0).min_w(0.0).gap(4.0).child(text(name, bold(15.5, TEXT).lines(2))).child(text(detail, font(13.0, TEXT_SECONDARY).lines(1)))));
        row().w_full().no_shrink().gap(24.0).pad(10.0, frame.gutter + 8.0, 18.0, frame.content_x + 32.0).child(about).child(latest)
    }
}

// a video frame cropped from the middle to fill the rect, like css object-fit cover
fn draw_cover(p: &mut Painter<'_>, img: ImageId, r: Rect, aspect: f32, alpha: f32) {
    let want = r.w / r.h.max(1.0);
    let uv = if want > aspect {
        let v = aspect / want;
        [0.0, 0.5 - v * 0.5, 1.0, 0.5 + v * 0.5]
    } else {
        let u = want / aspect;
        [0.5 - u * 0.5, 0.0, 0.5 + u * 0.5, 1.0]
    };
    p.scene.image_uv(img, r, uv, 0.0, alpha);
}

fn pill<'a>(ui: &mut Ui, me: &'static str, glyph: &'static str, label: &'static str) -> El<'a> {
    let me = id(me);
    let lit = hover(ui, me);
    let press = bounce(ui, me, 1.04, 0.95);
    row()
        .id(me)
        .h(46.0)
        .px(24.0)
        .gap(8.0)
        .radius(23.0)
        .center()
        .bg(Color::WHITE.with_alpha(0.92 + 0.08 * lit))
        .scale(press)
        .child(icon(glyph, 15.0, Color::BLACK))
        .child(text(label, bold(15.0, Color::BLACK)))
}

fn round<'a>(ui: &mut Ui, me: &'static str, glyph: &'static str) -> El<'a> {
    let me = id(me);
    let lit = hover(ui, me);
    let press = bounce(ui, me, 1.06, 0.92);
    row().id(me).size(46.0, 46.0).radius(23.0).center().bg(Color::WHITE.with_alpha(0.86 + 0.14 * lit)).scale(press).child(icon(glyph, 17.0, Color::BLACK))
}
