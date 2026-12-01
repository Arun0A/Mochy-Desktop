// the phone's song menu over the full player (YouTubeSongMenu.kt), download and play next as two cards, then its rows, in a panel rising from the more button

use super::Shell;
use crate::backend::{CollectionId, PlaylistEdit};
use crate::gfx::{Color, Rect, Scene, TextSystem};
use crate::pages::Opened;
use crate::theme::{bold, font, TEXT};
use crate::ui::{col, div, icon, id, id_at, row, text, El, Id, Ui};
use crate::widgets::{bounce, hover, text_field, TextFieldOpts};
use mochy_core::youtube::models::SongItem;

const PANEL: Color = Color::hex(0x232323);
const TILE: Color = Color::hex(0x333333);
const TILE_LIT: Color = Color::hex(0x414141);

// fixed sizes, so the panel's height is known before it's laid out and it can sit right on top of the button
const WIDTH: f32 = 290.0;
const PAD: f32 = 10.0;
const GAP: f32 = 8.0;
const CARD_H: f32 = 74.0;
const ROW_H: f32 = 40.0;

// what each piece says and shows in the phone's order, the two cards then two groups of rows
const CARDS: [(&str, &str, &str); 2] = [("sm-download", "download", "Download"), ("sm-play-next", "playlistPlay", "Play next")];
const GROUPS: [&[(&str, &str, &str)]; 2] = [
    &[("sm-playlist", "playlistAdd", "Add to a playlist"), ("sm-share", "share", "Share"), ("sm-album", "album", "View album"), ("sm-artist", "artist", "View artist")],
    &[("sm-radio", "radio", "Start radio"), ("sm-queue", "queueMusic", "Add to queue")],
];

// opens the menu for a song, beside the button it came from, or at the pointer for a right click
pub(super) fn open(shell: &mut Shell, song: SongItem, anchor: Id, at: Option<(f32, f32)>) {
    shell.song_menu = true;
    shell.menu_playlists = false;
    shell.menu_new_name.clear();
    shell.menu_song = Some(song);
    shell.menu_anchor = anchor;
    shell.menu_at = at;
}

// what the menu's clicks do, and each one puts the menu away
pub(super) fn clicks(shell: &mut Shell, ui: &Ui) {
    if ui.clicked(id("fp-more")) {
        match shell.current.clone().filter(|_| !shell.song_menu) {
            Some(song) => open(shell, song, id("fp-more"), None),
            None => shell.song_menu = false,
        }
    }
    if !shell.song_menu {
        return;
    }
    if ui.clicked(id("sm-scrim")) {
        shell.song_menu = false;
    }
    let Some(song) = shell.menu_song.clone().or_else(|| shell.current.clone()) else { return };
    if shell.menu_playlists {
        playlist_clicks(shell, ui, song);
        return;
    }
    let playing_now = shell.current.as_ref().is_some_and(|c| c.id == song.id);
    let Some(picked) = CARDS.iter().chain(GROUPS.iter().flat_map(|g| g.iter())).map(|(me, _, _)| *me).find(|me| ui.clicked(id(me))) else { return };
    // the playlist row opens the picker in the same panel instead of closing it
    if picked == "sm-playlist" {
        shell.menu_playlists = true;
        return;
    }
    shell.song_menu = false;
    match picked {
        "sm-download" => shell.toast("Downloads aren't in the desktop app yet.".into()),
        "sm-play-next" => {
            shell.play_next(song);
            shell.toast(if playing_now { "It'll play again right after this." } else { "It'll play next." }.into());
        }
        "sm-share" => {
            let link = format!("https://music.youtube.com/watch?v={}", song.id);
            let copied = arboard::Clipboard::new().and_then(|mut c| c.set_text(link)).is_ok();
            shell.toast(if copied { "Link copied." } else { "Couldn't copy the link. Try again in a moment." }.into());
        }
        "sm-album" => match song.album {
            Some(album) => {
                shell.full_open = false;
                shell.open(Opened { id: CollectionId::Album(album.id), title: album.name, cover: Some(song.thumbnail) }, ui.clicked_rect());
            }
            None => shell.toast("This song isn't on an album.".into()),
        },
        "sm-artist" => match song.artists.iter().find(|a| a.id.is_some()) {
            Some(a) => shell.open_artist(a.id.clone().unwrap_or_default(), a.name.clone(), ui.clicked_rect()),
            None => shell.toast("This song's artist doesn't have a page on YouTube Music.".into()),
        },
        "sm-radio" => {
            // the playing song keeps going with its radio behind it, and any other song starts its own
            if playing_now {
                shell.start_radio();
            } else {
                shell.pick(song);
            }
            shell.toast("Starting a radio from this song.".into());
        }
        "sm-queue" => {
            shell.add_to_queue(song);
            shell.toast("Added to the end of the queue.".into());
        }
        _ => {}
    }
}

// the picker's clicks, back, a new playlist with the song in it, or one of the playlists
fn playlist_clicks(shell: &mut Shell, ui: &Ui, song: SongItem) {
    if ui.clicked(id("smp-back")) {
        shell.menu_playlists = false;
        return;
    }
    let name = shell.menu_new_name.trim().to_string();
    if ui.clicked(id("smp-create")) && !name.is_empty() {
        shell.song_menu = false;
        shell.backend.playlist(PlaylistEdit::Create { name, song: Some(song) });
        return;
    }
    let lists = own_playlists(shell);
    if let Some((pid, pname)) = lists.iter().enumerate().find(|(i, _)| ui.clicked(id_at("smp-list", *i))).map(|(_, l)| l.clone()) {
        shell.song_menu = false;
        shell.backend.playlist(PlaylistEdit::Add { song, playlist_id: pid, name: pname });
    }
}

// the playlists made on this computer (the ones mirrored from a phone can't take new songs here)
fn own_playlists(shell: &Shell) -> Vec<(String, String)> {
    shell.library.snapshot().map(|s| s.playlists.iter().filter(|p| p.device_id.is_none()).map(|p| (p.id.clone(), p.name.clone())).collect()).unwrap_or_default()
}

pub(super) fn draw(shell: &mut Shell, ui: &mut Ui, scene: &mut Scene, text_system: &mut TextSystem, w: f32, h: f32) {
    let open = ui.flag(id("song-menu"), shell.song_menu, if shell.song_menu { 0.32 } else { 0.22 });
    if open < 0.001 {
        return;
    }
    if shell.menu_playlists {
        draw_picker(shell, ui, scene, text_system, w, h, open);
        return;
    }
    // a light dim, and a click anywhere outside puts the menu away
    let full = Rect::new(0.0, 0.0, w, h);
    scene.fill(full, 0.0, Color::BLACK.with_alpha(0.3 * open));
    ui.render(scene, text_system, div().id(id("sm-scrim")), full);

    let rows = GROUPS.iter().map(|g| g.len()).sum::<usize>() as f32;
    let ph = PAD * 2.0 + CARD_H + GAP * GROUPS.len() as f32 + ROW_H * rows;
    // under its button (or the pointer) when there's room, above it otherwise, always inside the window
    let anchor = match shell.menu_at {
        Some((x, y)) => Rect::new(x + WIDTH, y, 0.0, 0.0),
        None => ui.rect(shell.menu_anchor).unwrap_or(Rect::new(w - 64.0, h - 128.0, 36.0, 36.0)),
    };
    let below = anchor.bottom() + 8.0 + ph <= h - 16.0;
    let y = if below { anchor.bottom() + 8.0 } else { (anchor.y - 10.0 - ph).max(16.0) };
    let rect = Rect::new((anchor.right() - WIDTH).clamp(16.0, (w - WIDTH - 16.0).max(16.0)), y, WIDTH, ph);
    let rise = if below { -1.0 } else { 1.0 };

    let cards = CARDS.iter().fold(row().gap(GAP), |r, (me, glyph, name)| r.child(card(ui, me, glyph, name)));
    let mut panel = col()
        .id(id("sm-panel"))
        .w_full()
        .h_full()
        .p(PAD)
        .gap(GAP)
        .radius(24.0)
        .bg(PANEL)
        .stroke(0.75, Color::WHITE.with_alpha(0.06))
        .shadow(16.0, 40.0, Color::BLACK.with_alpha(0.45))
        .opacity(open)
        .scale(0.94 + 0.06 * open)
        .offset(WIDTH * 0.03 * (1.0 - open), rise * ph * 0.04 * (1.0 - open))
        .child(cards);
    for group in GROUPS {
        let list = group.iter().fold(col().radius(16.0).bg(TILE).clip(), |l, (me, glyph, name)| l.child(menu_row(ui, me, glyph, name)));
        panel = panel.child(list);
    }
    ui.render(scene, text_system, panel, rect);
}

// the playlist picker, in the same panel and place as the menu it came from
fn draw_picker(shell: &mut Shell, ui: &mut Ui, scene: &mut Scene, text_system: &mut TextSystem, w: f32, h: f32, open: f32) {
    let full = Rect::new(0.0, 0.0, w, h);
    scene.fill(full, 0.0, Color::BLACK.with_alpha(0.3 * open));
    ui.render(scene, text_system, div().id(id("sm-scrim")), full);
    let lists = own_playlists(shell);
    let list_h = (lists.len().max(1) as f32 * ROW_H).min(ROW_H * 7.0);
    let ph = PAD * 2.0 + 40.0 + GAP + 44.0 + GAP + list_h;
    let anchor = match shell.menu_at {
        Some((x, y)) => Rect::new(x + WIDTH, y, 0.0, 0.0),
        None => ui.rect(shell.menu_anchor).unwrap_or(Rect::new(w - 64.0, h - 128.0, 36.0, 36.0)),
    };
    let below = anchor.bottom() + 8.0 + ph <= h - 16.0;
    let y = if below { anchor.bottom() + 8.0 } else { (anchor.y - 10.0 - ph).max(16.0) };
    let rect = Rect::new((anchor.right() - WIDTH).clamp(16.0, (w - WIDTH - 16.0).max(16.0)), y, WIDTH, ph);

    let back = id("smp-back");
    let back_lit = hover(ui, back);
    let head = row()
        .h(40.0)
        .gap(10.0)
        .align_center()
        .child(row().id(back).size(32.0, 32.0).radius(16.0).center().bg(Color::WHITE.with_alpha(0.08 + 0.08 * back_lit)).child(icon("arrowLeft", 14.0, TEXT)))
        .child(text("Add to a playlist", bold(14.5, TEXT)));
    let (field, _, submitted) = text_field(ui, id("smp-name"), &mut shell.menu_new_name, TextFieldOpts { placeholder: "New playlist", max_len: 60, height: 44.0, radius: 16.0, ..TextFieldOpts::default() });
    let create = id("smp-create");
    let create_lit = hover(ui, create);
    let ready = !shell.menu_new_name.trim().is_empty();
    if submitted && ready {
        if let Some(song) = shell.menu_song.clone() {
            shell.song_menu = false;
            shell.backend.playlist(PlaylistEdit::Create { name: shell.menu_new_name.trim().to_string(), song: Some(song) });
        }
    }
    let new_row = row()
        .gap(8.0)
        .child(div().grow(1.0).min_w(0.0).child(field))
        .child(row().id(create).size(44.0, 44.0).radius(16.0).center().bg(if ready { Color::WHITE.with_alpha(0.9 + 0.1 * create_lit) } else { TILE }).child(icon("plus", 15.0, if ready { Color::BLACK } else { Color::WHITE.with_alpha(0.4) })));
    let mut list = col().scroll_y(id("smp-scroll")).h(list_h).radius(16.0).bg(TILE).clip();
    if lists.is_empty() {
        list = list.child(row().h(ROW_H).px(14.0).align_center().child(text("No playlists yet. Name one above.", font(13.0, Color::WHITE.with_alpha(0.6)))));
    }
    for (i, (_, name)) in lists.iter().enumerate() {
        let me = id_at("smp-list", i);
        let lit = hover(ui, me);
        list = list.child(
            row()
                .id(me)
                .h(ROW_H)
                .px(14.0)
                .gap(12.0)
                .align_center()
                .bg(TILE_LIT.with_alpha(lit))
                .child(icon("playlistAdd", 15.0, Color::WHITE.with_alpha(0.85)))
                .child(text(name.clone(), font(13.5, TEXT).lines(1)).grow(1.0).min_w(0.0)),
        );
    }
    let panel = col()
        .id(id("sm-panel"))
        .w_full()
        .h_full()
        .p(PAD)
        .gap(GAP)
        .radius(24.0)
        .bg(PANEL)
        .stroke(0.75, Color::WHITE.with_alpha(0.06))
        .shadow(16.0, 40.0, Color::BLACK.with_alpha(0.45))
        .opacity(open)
        .scale(0.94 + 0.06 * open)
        .child(head)
        .child(new_row)
        .child(list);
    ui.render(scene, text_system, panel, rect);
}

// a big card with its icon up top and its name along the bottom
fn card<'a>(ui: &mut Ui, me: &str, glyph: &'static str, name: &'static str) -> El<'a> {
    let me = id(me);
    let lit = hover(ui, me);
    let press = bounce(ui, me, 1.0, 0.95);
    col()
        .id(me)
        .grow(1.0)
        .h(CARD_H)
        .p(13.0)
        .radius(16.0)
        .justify_between()
        .bg(TILE.lerp(TILE_LIT, lit))
        .scale(press)
        .child(icon(glyph, 18.0, TEXT))
        .child(text(name, bold(13.5, TEXT)))
}

fn menu_row<'a>(ui: &mut Ui, me: &str, glyph: &'static str, name: &'static str) -> El<'a> {
    let me = id(me);
    let lit = hover(ui, me);
    row()
        .id(me)
        .h(ROW_H)
        .px(14.0)
        .gap(12.0)
        .align_center()
        .bg(TILE_LIT.with_alpha(lit))
        .child(icon(glyph, 16.0, Color::WHITE.with_alpha(0.85)))
        .child(text(name, font(13.5, TEXT)))
}
