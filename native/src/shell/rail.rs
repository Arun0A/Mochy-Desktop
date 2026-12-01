// the corner nav (logo and rail toggle, which never move) and the glass rail that slides out under them

use super::{Metrics, Shell, Tab};
use crate::gfx::{Color, Rect, Scene, TextSystem};
use crate::theme::{GLASS_BLUR, GLASS_SATURATION, RAIL_W, RAIL_X, SURFACE, TEXT_SECONDARY};
use crate::ui::{col, div, icon, id, row, El, Id, Ui};
use crate::widgets::{bounce, hover};

// the rail's own glass is a little more see-through than the pill's
const RAIL_TINT: Color = Color::rgba(20.0 / 255.0, 20.0 / 255.0, 22.0 / 255.0, 0.62);

pub(super) fn corner_nav(shell: &mut Shell, ui: &mut Ui, scene: &mut Scene, text: &mut TextSystem, m: &Metrics) {
    let logo = id("corner-logo");
    let toggle = id("corner-toggle");
    let logo_scale = bounce(ui, logo, 1.08, 0.9);
    let toggle_scale = bounce(ui, toggle, 1.08, 0.9);
    let toggle_glow = hover(ui, toggle);
    let toggle_icon = if shell.sidebar_open { "sidebar" } else { "sidebarExpand" };
    let nav = col()
        .align_center()
        .gap(8.0)
        .pad(6.0, 0.0, 0.0, 0.0)
        .child(row().id(logo).size(34.0, 32.0).center().scale(logo_scale).child(icon("mochy", 26.0, Color::WHITE.with_alpha(0.94))))
        .child(
            row()
                .id(toggle)
                .size(34.0, 34.0)
                .radius(17.0)
                .center()
                .scale(toggle_scale)
                .child(icon(toggle_icon, 17.0, Color::WHITE.with_alpha(0.86 + 0.14 * toggle_glow))),
        );
    ui.render(scene, text, nav, Rect::new(RAIL_X, m.corner_top, RAIL_W, 6.0 + 32.0 + 8.0 + 34.0));
}

// the rail with home, library and search, then playlists, then the profile, and open is how far along its slide it is
pub(super) fn sidebar(shell: &mut Shell, ui: &mut Ui, scene: &mut Scene, text: &mut TextSystem, m: &Metrics, open: f32) {
    let top = m.corner_top - 4.0;
    let rect = Rect::new(RAIL_X, top, RAIL_W, m.height - top - 10.0);
    // it grows from its top edge (transform-origin 50% 0), so the scale's pull toward the centre is undone here
    let s = 0.94 + 0.06 * open;
    let from_top = rect.h * 0.5 * (s - 1.0);

    let nav = col()
        .align_center()
        .gap(5.0)
        .w_full()
        .child(nav_row(ui, id("nav-home"), if shell.tab == Tab::Home { "homeFilled" } else { "home" }, shell.tab == Tab::Home))
        .child(nav_row(ui, id("nav-library"), if shell.tab == Tab::Library { "libraryFilled" } else { "library" }, shell.tab == Tab::Library))
        .child(nav_row(ui, id("nav-search"), if shell.tab == Tab::Search { "searchFilled" } else { "search" }, shell.tab == Tab::Search));

    // your playlists join liked here once the native app reads your library
    let playlists = col()
        .scroll_y(id("rail-scroll"))
        .grow(1.0)
        .min_h(0.0)
        .w_full()
        .align_center()
        .gap(8.0)
        .pad(2.0, 0.0, 2.0, 0.0)
        .child(liked_button(ui))
        .child(new_button(ui));

    let gear = id("rail-settings");
    let gear_glow = hover(ui, gear);
    let gear_scale = bounce(ui, gear, 1.08, 0.9);
    let gear_btn = row()
        .id(gear)
        .size(36.0, 36.0)
        .radius(18.0)
        .center()
        .no_shrink()
        .bg(Color::WHITE.with_alpha(if shell.settings_ui.open { 0.16 } else { 0.08 * gear_glow }))
        .scale(gear_scale)
        .child(icon("settings", 16.0, Color::WHITE.with_alpha(if shell.settings_ui.open { 1.0 } else { 0.72 + 0.28 * gear_glow })));

    let profile = id("rail-profile");
    let profile_glow = hover(ui, profile);
    let footer = col()
        .align_center()
        .gap(6.0)
        .child(gear_btn)
        .child(
            row().id(profile).size(38.0, 38.0).radius(19.0).center().bg(Color::WHITE.with_alpha(0.08 * profile_glow)).child(
                row()
                    .size(30.0, 30.0)
                    .radius(15.0)
                    .center()
                    .scale(1.0 + 0.07 * profile_glow)
                    .bg_vertical(Color::rgba(0.894, 0.894, 0.91, 0.96), Color::rgba(0.569, 0.569, 0.596, 0.92))
                    .child(icon("profile", 15.0, Color::rgba(0.06, 0.06, 0.07, 0.85))),
            ),
        );

    let rail = col()
        .align_center()
        .pad(94.0, 7.0, 10.0, 7.0)
        .radius(20.0)
        .glass(GLASS_BLUR, GLASS_SATURATION)
        .bg(RAIL_TINT)
        .stroke(0.75, Color::WHITE.with_alpha(0.07))
        .shadow(14.0, 36.0, Color::BLACK.with_alpha(0.42))
        .clip()
        .opacity(open)
        .scale(s)
        .offset(-10.0 * (1.0 - open), -6.0 * (1.0 - open) + from_top)
        .child(nav)
        .child(divider())
        .child(playlists)
        .child(divider())
        .child(footer);
    ui.render(scene, text, rail, rect);
}

fn nav_row<'a>(ui: &mut Ui, me: Id, name: &'static str, selected: bool) -> El<'a> {
    let h = hover(ui, me);
    let lit = if selected { 1.0 } else { h };
    row()
        .id(me)
        .size(38.0, 38.0)
        .radius(19.0)
        .center()
        .no_shrink()
        .bg(Color::WHITE.with_alpha(if selected { 0.14 } else { 0.08 * h }))
        .child(icon(name, 17.0, Color::WHITE.with_alpha(0.7 + 0.3 * lit)))
}

fn divider<'a>() -> El<'a> {
    div().size(24.0, 1.0).no_shrink().margin(11.0, 0.0, 11.0, 0.0).bg(Color::WHITE.with_alpha(0.1))
}

fn liked_button<'a>(ui: &mut Ui) -> El<'a> {
    let me = id("rail-liked");
    let s = bounce(ui, me, 1.06, 0.92);
    let ring = hover(ui, me) * 0.22;
    row()
        .id(me)
        .size(32.0, 32.0)
        .radius(16.0)
        .center()
        .no_shrink()
        .bg(SURFACE)
        .stroke(1.5, Color::WHITE.with_alpha(ring))
        .scale(s)
        .child(icon("heartFilled", 15.0, Color::WHITE.with_alpha(0.86)))
}

fn new_button<'a>(ui: &mut Ui) -> El<'a> {
    let me = id("rail-new");
    let h = hover(ui, me);
    let s = bounce(ui, me, 1.08, 0.92);
    let rest = TEXT_SECONDARY.a;
    row()
        .id(me)
        .size(30.0, 30.0)
        .radius(15.0)
        .center()
        .no_shrink()
        .margin(2.0, 0.0, 0.0, 0.0)
        .stroke(1.5, Color::WHITE.with_alpha(0.07 + 0.18 * h))
        .scale(s)
        .child(icon("plus", 14.0, Color::WHITE.with_alpha(rest + (1.0 - rest) * h)))
}
