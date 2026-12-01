// the error toast, a glass pill at the foot of the page saying what went wrong, gone after a few seconds

use super::Shell;
use crate::gfx::{Color, Rect, Scene, TextSystem};
use crate::theme::{bold, font, GLASS_BLUR, GLASS_SATURATION, GLASS_TINT, TEXT};
use crate::ui::{id, row, text, Ui};
use crate::widgets::icon_button;

// long enough to read a sentence twice
const SHOWN_FOR: f32 = 6.0;

impl Shell {
    pub(crate) fn toast(&mut self, message: String) {
        self.toast = Some((message, None));
    }
}

pub(super) fn draw(shell: &mut Shell, ui: &mut Ui, scene: &mut Scene, text_system: &mut TextSystem, main: Rect, now: f32) {
    if ui.clicked(id("toast-close")) {
        shell.toast = None;
    }
    // the clock starts the first frame it's seen, so a message raised between frames still gets its full time
    if let Some((_, shown)) = &mut shell.toast {
        let since = *shown.get_or_insert(now);
        if now - since > SHOWN_FOR {
            shell.toast = None;
        }
    }
    let on = ui.flag(id("toast"), shell.toast.is_some(), 0.4);
    let Some((message, _)) = shell.toast.as_ref().filter(|_| on > 0.001) else { return };
    let warn = row().size(20.0, 20.0).radius(10.0).center().no_shrink().bg(Color::hex(0xff453a)).child(text("!", bold(12.0, TEXT)));
    let pill = row()
        .gap(10.0)
        .pad(8.0, 8.0, 8.0, 12.0)
        .radius(999.0)
        .max_w(560.0)
        .glass(GLASS_BLUR, GLASS_SATURATION)
        .bg(GLASS_TINT)
        .stroke(0.75, Color::WHITE.with_alpha(0.055))
        .shadow(12.0, 32.0, Color::BLACK.with_alpha(0.48))
        .opacity(on)
        .offset(0.0, 16.0 * (1.0 - on))
        .child(warn)
        .child(text(message.clone(), font(13.0, TEXT).lines(2)).min_w(0.0))
        .child(icon_button(ui, id("toast-close"), "close", (12.0, 12.0), 24.0, 0.7));
    let bar = row().w_full().justify_center().px(24.0).child(pill);
    ui.render(scene, text_system, bar, Rect::new(main.x, main.bottom() - 76.0, main.w, 52.0));
}
