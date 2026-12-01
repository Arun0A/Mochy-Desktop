// search, empty it shows your history on the left and categories as cards on the right, and with a query the results take the left with filter chips and a big top answer while history moves right

use super::artwork;
use super::shelves::Frame;
use super::Covers;
use crate::backend::SearchOutcome;
use crate::gfx::{Color, Fill, Rect};
use crate::theme::{bold, font, TEXT, TEXT_SECONDARY, TEXT_TERTIARY};
use crate::ui::{col, div, icon, id, id_at, paint, row, sub, text, El, Painter, Ui};
use crate::widgets::{bounce, hover, text_field, TextFieldOpts};
use mochy_core::youtube::models::{MoodSection, YTItem};

pub const FIELD: &str = "search-field";
const FIELD_W: f32 = 420.0;
const CARD_GREY: Color = Color::hex(0x333333);
const CHIP_GREY: Color = Color::hex(0x2c2c2c);

// how long typing rests before a search goes out on its own
const SETTLE: f32 = 0.45;

pub const FILTERS: [(&str, Option<&str>); 6] = [("All", None), ("Songs", Some("songs")), ("Videos", Some("videos")), ("Albums", Some("albums")), ("Artists", Some("artists")), ("Playlists", Some("playlists"))];

// a category opened from the cards, shown as a page of its playlists
pub struct Category {
    pub title: String,
    pub color: Color,
    pub browse_id: String,
    pub items: Option<Result<Vec<YTItem>, String>>,
}

#[derive(Default)]
pub struct SearchPage {
    pub query: String,
    // what the results on screen are for
    pub shown: Option<(String, usize)>,
    pub results: Option<Result<SearchOutcome, String>>,
    pub loading: bool,
    pub filter: usize,
    pub moods: Option<Result<Vec<MoodSection>, String>>,
    pub moods_asked: bool,
    pub category: Option<Category>,
    typed_at: f32,
    last_query: String,
}

pub enum SearchAction {
    None,
    Search(String, Option<&'static str>),
    Moods,
    OpenCategory { browse_id: String, params: Option<String>, title: String, color: Color },
    CloseCategory,
    Forget(usize),
}

impl SearchPage {
    pub fn accept(&mut self, query: String, filter: Option<String>, result: Result<SearchOutcome, String>) {
        let index = FILTERS.iter().position(|(_, f)| f.map(str::to_string) == filter).unwrap_or(0);
        if self.query.trim() == query && self.filter == index {
            self.loading = false;
            self.shown = Some((query, index));
            self.results = Some(result);
        }
    }

    pub fn accept_category(&mut self, browse_id: String, result: Result<Vec<YTItem>, String>) {
        if let Some(c) = self.category.as_mut().filter(|c| c.browse_id == browse_id) {
            c.items = Some(result);
        }
    }

    pub fn view<'a>(&'a mut self, ui: &mut Ui, covers: &mut Covers<'_>, frame: &Frame, history: &'a [String], top: f32) -> (El<'a>, SearchAction) {
        let mut action = SearchAction::None;
        if !self.moods_asked {
            self.moods_asked = true;
            action = SearchAction::Moods;
        }
        if self.category.is_some() {
            if ui.clicked(id("search-category-back")) {
                action = SearchAction::CloseCategory;
            }
            let this: &'a Self = self;
            return (this.category_view(ui, covers, frame, top), action);
        }

        let (field, changed, submitted) = text_field(
            ui,
            id(FIELD),
            &mut self.query,
            TextFieldOpts { placeholder: "Songs, artists, albums, playlists", max_len: 120, icon: Some("search"), clearable: true, height: 46.0, radius: 23.0, font_size: 15.0, ..TextFieldOpts::default() },
        );
        let now = ui.time();
        if changed {
            self.typed_at = now;
        }
        let query = self.query.trim().to_string();
        let wanted = (query.clone(), self.filter);
        let settled = now - self.typed_at > SETTLE;
        if !query.is_empty() && (submitted || settled) && self.shown.as_ref() != Some(&wanted) && !(self.loading && self.last_query == query) {
            self.loading = true;
            self.last_query = query.clone();
            action = SearchAction::Search(query.clone(), FILTERS[self.filter].1);
        } else if !query.is_empty() && !settled && self.shown.as_ref() != Some(&wanted) {
            ui.keep_moving();
        }
        if query.is_empty() {
            self.shown = None;
            self.results = None;
            self.loading = false;
        }
        for (i, item) in history.iter().enumerate() {
            if ui.clicked(id_at("search-history", i)) {
                self.query = item.clone();
                self.typed_at = now - SETTLE;
                ui.blur();
            }
            if ui.clicked(id_at("search-forget", i)) {
                action = SearchAction::Forget(i);
            }
        }

        self.chip_clicks(ui, &mut action);
        let this: &'a Self = self;
        let usable = (frame.width - frame.content_x - frame.gutter).max(320.0);
        let wide = usable > 760.0;
        let left_w = if wide { (usable * 0.54).min(640.0) } else { usable };
        let title = text("Search", bold(44.0, TEXT).tracking(-0.05)).margin(0.0, 0.0, 18.0, 0.0);
        let mut left = col().w(left_w).no_shrink().child(title).child(div().w(FIELD_W.min(left_w)).child(field));
        let right;
        if query.is_empty() {
            left = left.child(history_list(ui, history).margin(26.0, 0.0, 0.0, 0.0));
            right = Some(this.categories(ui, &mut action));
        } else {
            left = left.child(this.chips(ui, left_w).margin(22.0, 0.0, 0.0, 0.0)).child(this.results_view(ui, covers, left_w).margin(20.0, 0.0, 0.0, 0.0));
            right = Some(history_list(ui, history).margin(84.0, 0.0, 0.0, 0.0));
        }
        let body = if wide {
            row().w_full().gap(40.0).align_start().child(left).child_opt(right.map(|r| col().grow(1.0).min_w(0.0).child(r)))
        } else {
            col().w_full().child(left).child_opt(right.map(|r| r.margin(28.0, 0.0, 0.0, 0.0)))
        };
        let page = col().scroll_y(id("search")).w_full().h_full().pad(top + 16.0, frame.gutter, 140.0, frame.content_x + 8.0).child(body);
        (page, action)
    }

    // a filter chip pressed, the same words searched again for one kind of thing
    fn chip_clicks(&mut self, ui: &Ui, action: &mut SearchAction) {
        for (i, (_, filter)) in FILTERS.iter().enumerate() {
            if ui.clicked(id_at("search-chip", i)) && self.filter != i {
                self.filter = i;
                let query = self.query.trim().to_string();
                if !query.is_empty() {
                    self.loading = true;
                    self.last_query = query.clone();
                    *action = SearchAction::Search(query, *filter);
                }
            }
        }
    }

    fn chips<'a>(&self, ui: &mut Ui, width: f32) -> El<'a> {
        let mut strip = row().gap(10.0).scroll_x(id("search-chips")).pad(0.0, 40.0, 0.0, 0.0);
        for (i, (label, _)) in FILTERS.iter().enumerate() {
            let me = id_at("search-chip", i);
            let on = self.filter == i;
            let lit = hover(ui, me);
            let press = bounce(ui, me, 1.03, 0.95);
            strip = strip.child(
                row()
                    .id(me)
                    .h(40.0)
                    .px(22.0)
                    .radius(20.0)
                    .center()
                    .no_shrink()
                    .bg(if on { Color::WHITE } else { CHIP_GREY.lerp(Color::hex(0x3a3a3a), lit) })
                    .scale(press)
                    .child(text(*label, bold(14.0, if on { Color::BLACK } else { TEXT }))),
            );
        }
        // the chips run off under a soft fade on the right, like the mockup's last chip
        let fade = paint(|p: &mut Painter<'_>, r: Rect| {
            p.scene.fill(r, 0.0, Fill::Linear { from: (r.x, 0.0), to: (r.right(), 0.0), start: Color::TRANSPARENT, end: Color::BLACK });
        })
        .absolute(Some(0.0), Some(0.0), Some(0.0), None)
        .w(56.0);
        div().w(width).h(40.0).clip().child(strip).child(fade)
    }

    fn results_view<'a>(&'a self, ui: &mut Ui, covers: &mut Covers<'_>, width: f32) -> El<'a> {
        let mut list = col().w(width).gap(6.0);
        match &self.results {
            None => return list.child(text("Searching...", font(14.0, TEXT_SECONDARY))),
            Some(Err(message)) => return list.child(text(message.clone(), font(14.0, TEXT_SECONDARY))),
            Some(Ok(found)) => {
                let mut index = 0usize;
                if let Some(top) = &found.top {
                    list = list.child(top_card(ui, covers, top).margin(0.0, 0.0, 14.0, 0.0));
                }
                for section in &found.sections {
                    if section.items.is_empty() {
                        continue;
                    }
                    list = list.child(text(section.title.clone(), bold(17.0, TEXT_SECONDARY)).margin(12.0, 0.0, 4.0, 4.0));
                    for item in section.items.iter().take(4) {
                        list = list.child(result_row(ui, covers, item, index));
                        index += 1;
                    }
                }
                for item in &found.items {
                    list = list.child(result_row(ui, covers, item, index));
                    index += 1;
                }
                if index == 0 && found.top.is_none() {
                    list = list.child(text("Nothing came up. Try other words.", font(14.0, TEXT_SECONDARY)));
                }
            }
        }
        list.opacity(if self.loading { 0.55 } else { 1.0 })
    }

    // the moods and genres, two to a row, each card tinted with its own colour like a playlist cover
    fn categories<'a>(&self, ui: &mut Ui, action: &mut SearchAction) -> El<'a> {
        let Some(Ok(sections)) = &self.moods else {
            let line = if matches!(self.moods, Some(Err(_))) { "Couldn't load the categories." } else { "" };
            return col().child(text(line, font(14.0, TEXT_SECONDARY)));
        };
        let mut grid = col().w_full().gap(26.0);
        let mut n = 0usize;
        for section in sections.iter().take(3) {
            let mut rows = col().w_full().gap(14.0).child(text(section.title.clone(), bold(17.0, TEXT_SECONDARY)).margin(0.0, 0.0, 0.0, 4.0));
            for pair in section.items.chunks(2) {
                let mut r = row().w_full().gap(14.0);
                for item in pair {
                    let me = id_at("search-mood", n);
                    n += 1;
                    let color = item.stripe_color.map(|c| Color::hex((c & 0xff_ffff) as u32)).unwrap_or(CARD_GREY);
                    if ui.clicked(me) {
                        *action = SearchAction::OpenCategory { browse_id: item.browse_id.clone(), params: item.params.clone(), title: item.title.clone(), color };
                    }
                    let lit = hover(ui, me);
                    let press = bounce(ui, me, 1.02, 0.97);
                    let dark = Color::rgba(color.r * 0.55, color.g * 0.55, color.b * 0.55, 1.0);
                    let card = div()
                        .id(me)
                        .grow(1.0)
                        .min_w(0.0)
                        .h(84.0)
                        .radius(26.0)
                        .clip()
                        .scale(press)
                        .child(paint(move |p: &mut Painter<'_>, rect: Rect| {
                            p.scene.fill(rect, 26.0, Fill::Linear { from: (rect.x, rect.y), to: (rect.right(), rect.bottom()), start: color.lerp(dark, 0.35 - 0.2 * lit), end: dark });
                            // a tilted stand-in cover in the corner, the way the phone's genre tiles carry a picture
                            let tile = Rect::new(rect.right() - 58.0, rect.bottom() - 52.0, 64.0, 64.0);
                            p.scene.fill(tile, 12.0, Color::WHITE.with_alpha(0.14 + 0.06 * lit));
                        }).absolute(Some(0.0), Some(0.0), Some(0.0), Some(0.0)))
                        .child(text(item.title.clone(), bold(16.0, TEXT).lines(2)).absolute(Some(16.0), Some(70.0), None, Some(18.0)));
                    r = r.child(card);
                }
                if pair.len() == 1 {
                    r = r.child(div().grow(1.0));
                }
                rows = rows.child(r);
            }
            grid = grid.child(rows);
        }
        grid
    }

    // a category's playlists, under a wash of its colour, with a way back
    fn category_view<'a>(&'a self, ui: &mut Ui, covers: &mut Covers<'_>, frame: &Frame, top: f32) -> El<'a> {
        let Some(cat) = &self.category else { return col() };
        let color = cat.color;
        let wash = paint(move |p: &mut Painter<'_>, r: Rect| {
            p.scene.fill(r, 0.0, Fill::Linear { from: (0.0, r.y), to: (0.0, r.bottom()), start: Color::rgba(color.r * 0.7, color.g * 0.7, color.b * 0.7, 0.85), end: Color::TRANSPARENT });
        })
        .absolute(Some(0.0), Some(0.0), None, Some(0.0))
        .h(360.0);
        let back_me = id("search-category-back");
        let lit = hover(ui, back_me);
        let back = row()
            .id(back_me)
            .self_start()
            .gap(6.0)
            .px(14.0)
            .py(8.0)
            .radius(999.0)
            .bg(Color::BLACK.with_alpha(0.25 + 0.15 * lit))
            .child(icon("arrowLeft", 14.0, TEXT))
            .child(text("Search", bold(13.0, TEXT)));
        let mut body = col().w_full().gap(18.0).child(back).child(text(cat.title.clone(), bold(48.0, TEXT).tracking(-0.05)));
        match &cat.items {
            None => body = body.child(text("Opening...", font(14.0, TEXT_SECONDARY))),
            Some(Err(message)) => body = body.child(text(message.clone(), font(14.0, TEXT_SECONDARY))),
            Some(Ok(items)) => {
                let usable = (frame.width - frame.content_x - frame.gutter - 8.0).max(200.0);
                let per_row = ((usable + 18.0) / (190.0 + 18.0)).floor().max(2.0) as usize;
                let card_w = (usable - 18.0 * (per_row as f32 - 1.0)) / per_row as f32;
                let mut grid = col().w_full().gap(22.0);
                for (r, chunk) in items.chunks(per_row).enumerate() {
                    let mut line = row().w_full().gap(18.0).align_start();
                    for (k, item) in chunk.iter().enumerate() {
                        line = line.child(grid_card(ui, covers, item, r * per_row + k, card_w));
                    }
                    grid = grid.child(line);
                }
                body = body.child(grid);
            }
        }
        col().scroll_y(id("search-category")).w_full().h_full().child(wash).child(col().w_full().pad(top + 16.0, frame.gutter, 140.0, frame.content_x + 8.0).child(body))
    }
}

fn history_list<'a>(ui: &mut Ui, history: &'a [String]) -> El<'a> {
    let mut list = col().gap(4.0);
    if history.is_empty() {
        return list.child(text("Your searches show up here.", font(14.0, TEXT_TERTIARY)).margin(6.0, 0.0, 0.0, 4.0));
    }
    for (i, item) in history.iter().enumerate().take(12) {
        let me = id_at("search-history", i);
        let forget = id_at("search-forget", i);
        let lit = hover(ui, me).max(hover(ui, forget));
        list = list.child(
            row()
                .id(me)
                .gap(16.0)
                .pad(9.0, 10.0, 9.0, 6.0)
                .radius(22.0)
                .align_center()
                .bg(Color::WHITE.with_alpha(0.05 * lit))
                .child(row().size(36.0, 36.0).radius(18.0).center().no_shrink().bg(Color::hex(0xd9d9d9)).child(icon("clock", 16.0, Color::hex(0x1a1a1a))))
                .child(text(item.as_str(), bold(16.0, TEXT).lines(1)).grow(1.0).min_w(0.0))
                .child_if(lit > 0.01, || row().id(forget).size(28.0, 28.0).radius(14.0).center().opacity(lit).bg(Color::WHITE.with_alpha(0.1)).child(icon("close", 11.0, TEXT))),
        );
    }
    list
}

// the big rounded card for the best answer, with a play button when it's something that plays
fn top_card<'a>(ui: &mut Ui, covers: &mut Covers<'_>, item: &'a YTItem) -> El<'a> {
    let me = id("search-top");
    let play = sub(me, 4);
    let lit = hover(ui, me);
    if ui.clicked(me) || ui.clicked(play) {
        covers.activate(item);
    }
    if let (true, YTItem::Song(s)) = (ui.context_clicked(me), item) {
        covers.menu = Some(s.clone());
    }
    let round = matches!(item, YTItem::Artist(_));
    let art = artwork::artwork(covers, artwork::item_art(item), artwork::shape(item, 20.0), 112.0, 112.0).shadow(10.0, 28.0, Color::BLACK.with_alpha(0.4));
    let kind = match item {
        YTItem::Song(_) => "Song",
        YTItem::Album(_) => "Album",
        YTItem::Artist(_) => "Artist",
        YTItem::Playlist(_) => "Playlist",
    };
    let words = col()
        .grow(1.0)
        .min_w(0.0)
        .gap(6.0)
        .child(text(item_title(item), bold(26.0, TEXT).tracking(-0.04).lines(2)))
        .child(row().gap(8.0).align_center().child(row().px(9.0).py(3.0).radius(999.0).bg(Color::WHITE.with_alpha(0.14)).child(text(kind, bold(11.5, TEXT)))).child(text(item_subtitle(item), font(13.5, TEXT_SECONDARY).lines(1)).min_w(0.0)));
    let plays = !round;
    let play_lit = hover(ui, play);
    row()
        .id(me)
        .w_full()
        .p(22.0)
        .gap(20.0)
        .radius(36.0)
        .align_center()
        .bg(CARD_GREY.lerp(Color::hex(0x3d3d3d), lit))
        .child(art)
        .child(words)
        .child_if(plays, || row().id(play).size(52.0, 52.0).radius(26.0).center().no_shrink().bg(Color::WHITE).scale(1.0 + 0.06 * play_lit).child(icon("play", 18.0, Color::BLACK).margin(0.0, 0.0, 0.0, 3.0)))
}

fn result_row<'a>(ui: &mut Ui, covers: &mut Covers<'_>, item: &'a YTItem, index: usize) -> El<'a> {
    let me = id_at("search-row", index);
    let more = id_at("search-more", index);
    let lit = hover(ui, me).max(hover(ui, more));
    if ui.clicked(me) {
        covers.activate(item);
    }
    if let YTItem::Song(s) = item {
        if ui.context_clicked(me) || ui.clicked(more) {
            covers.menu = Some(s.clone());
        }
    }
    let art = artwork::artwork(covers, artwork::item_art(item), artwork::shape(item, 16.0), 62.0, 62.0);
    row()
        .id(me)
        .w_full()
        .gap(16.0)
        .p(6.0)
        .radius(22.0)
        .align_center()
        .bg(Color::WHITE.with_alpha(0.05 * lit))
        .child(art)
        .child(col().grow(1.0).min_w(0.0).gap(4.0).child(text(item_title(item), bold(15.5, TEXT).lines(1))).child(text(item_subtitle(item), font(13.0, TEXT_SECONDARY).lines(1))))
        .child_if(matches!(item, YTItem::Song(_)) && lit > 0.01, || row().id(more).size(32.0, 32.0).radius(16.0).center().opacity(lit).bg(Color::WHITE.with_alpha(0.1)).child(icon("more", 15.0, TEXT)))
}

// a card in a category's grid, the cover on top with its name and who made it under
fn grid_card<'a>(ui: &mut Ui, covers: &mut Covers<'_>, item: &'a YTItem, index: usize, w: f32) -> El<'a> {
    let me = id_at("search-grid", index);
    let lit = hover(ui, me);
    let press = bounce(ui, me, 1.0, 0.97);
    if ui.clicked(me) {
        covers.activate(item);
    }
    let art = artwork::artwork(covers, artwork::item_art(item), artwork::shape(item, 18.0), w, w).shadow(8.0 + 4.0 * lit, 22.0, Color::BLACK.with_alpha(0.4)).scale(1.0 + 0.02 * lit);
    col()
        .id(me)
        .w(w)
        .no_shrink()
        .gap(8.0)
        .scale(press)
        .child(art)
        .child(text(item_title(item), bold(14.0, TEXT).lines(2)))
        .child(text(item_subtitle(item), font(12.5, TEXT_SECONDARY).lines(1)))
}

fn item_title(item: &YTItem) -> String {
    match item {
        YTItem::Song(s) => s.title.clone(),
        YTItem::Album(a) => a.title.clone(),
        YTItem::Artist(a) => a.title.clone(),
        YTItem::Playlist(p) => p.title.clone(),
    }
}

fn item_subtitle(item: &YTItem) -> String {
    match item {
        YTItem::Song(s) => {
            let names = s.artist_names();
            if !names.is_empty() {
                names
            } else if let Some(album) = &s.album {
                album.name.clone()
            } else if s.music_video_type.as_deref().is_some_and(|t| t.contains("UGC") || t.contains("OMV")) {
                "Video".into()
            } else {
                "Song".into()
            }
        }
        YTItem::Album(a) => {
            let names = a.artists.iter().map(|x| x.name.as_str()).collect::<Vec<_>>().join(", ");
            match a.year {
                Some(y) if !names.is_empty() => format!("{names} · {y}"),
                Some(y) => y.to_string(),
                None => names,
            }
        }
        YTItem::Artist(a) => a.subtitle.clone().unwrap_or_else(|| "Artist".into()),
        YTItem::Playlist(p) => p.author.clone().or_else(|| p.song_count_text.clone()).unwrap_or_else(|| "Playlist".into()),
    }
}
