# Wiring the Library page and Home library rows into `native/src/shell/mod.rs`

Everything in `core/src/library/mod.rs`, `native/src/backend.rs`, `native/src/pages/library.rs`, `native/src/pages/home.rs`, `native/src/pages/shelves.rs`, and `native/src/pages/mod.rs` is in place and compiles cleanly. Apply the changes below in `native/src/shell/mod.rs` to turn on the Library tab, custom playlist covers, and Home's library-backed rows.

> `Backend` delivers library replies on `library_replies()` (`LibraryReply`) instead of adding a variant to `Reply`, so `shell/mod.rs` stayed compiling while edited in parallel. You can either drain `library_replies()` as shown below or fold `LibraryReply` into `Reply` once you own both files.

## 1. Imports

Add `LibraryReply` and `LibraryPage`:

```rust
use crate::backend::{Backend, LibraryReply, Reply, Wake};
use crate::pages::library::LibraryPage;
```

## 2. `Shell` fields and `Shell::new`

Add a `library: LibraryPage` field on `Shell`:

```rust
    home: Home,
    library: LibraryPage,
    backend: Backend,
```

In `Shell::new`, request the read-only library snapshot right after `backend.home();` and initialize `library`:

```rust
        backend.home();
        backend.library();
        Ok(Self {
            ...
            home: Home::new(gpu, renderer)?,
            library: LibraryPage::new(),
            backend,
            images: Images::default(),
        })
```

## 3. `Shell::pump`

Use `self.home.set_feed(...)` so Home builds its arranged rows once whenever the feed changes, and drain `self.backend.library_replies()` to feed both `Home` and `LibraryPage`:

```rust
        for reply in replies {
            match reply {
                Reply::Home(Ok(page)) => self.home.set_feed(Feed::Ready(page)),
                Reply::Home(Err(e)) => {
                    eprintln!("home feed failed: {e}");
                    self.home.set_feed(Feed::Failed);
                }
                ...
            }
        }
        let lib_replies: Vec<LibraryReply> = self.backend.library_replies().collect();
        for reply in lib_replies {
            match reply {
                LibraryReply::Snapshot(snapshot) => {
                    self.home.set_library(snapshot.clone());
                    self.library.accept(snapshot);
                }
                LibraryReply::CoverError(message) => self.toast(message),
            }
        }
```

Also update `home-retry` in `handle_clicks` from `self.home.feed = Feed::Loading;` to `self.home.set_feed(Feed::Loading);`.

## 4. Escape shortcut (optional)

In `Shell::shortcut` under `("escape", false, false)`, close the cover picker before returning `false`:

```rust
                } else if self.library.picker_open() {
                    self.library.close_picker();
                } else {
                    return false;
                }
```

## 5. `Tab::Library` in `Shell::page`

Replace the `Tab::Library` placeholder arm in `Shell::page`:

```rust
            Tab::Library => {
                let mut covers = Covers { images: &mut self.images, backend: &self.backend, scale, picked: None, opened: None };
                let frame = Frame { content_x, gutter: m.gutter, width: main.w };
                let (view, action) = self.library.view(ui, &mut covers, &frame);
                ui.render(scene, text, view, main);
                if let Some(opened) = self.library.handle(action, &self.backend) {
                    self.open(opened);
                }
            }
```

Clicking Liked songs or any local playlist opens it in `CollectionPage` straight from the local library (handled inside `backend::load_collection`).

## 6. Optional: right-click to open the cover picker

Right now `ui::Input` and `main.rs` only forward `MouseButton::Left`, so pressing `•••` on a playlist tile opens the cover picker. To also open it on right-click:

1. In `native/src/ui/input.rs`, add `pub right_pressed: bool` (set in a `right_button(down: bool)` method and cleared in `end_frame()`).
2. In `native/src/ui/mod.rs`, track `right_clicked: Option<Id>` in `begin()` when `self.input.right_pressed` is true (`self.right_clicked = self.hot;`) and expose `pub fn right_clicked(&self, id: Id) -> bool { self.right_clicked == Some(id) }`.
3. In `native/src/main.rs`, forward `WindowEvent::MouseInput { state, button: MouseButton::Right, .. }` to `r.ui.input.right_button(state == ElementState::Pressed)`.
4. In `native/src/pages/library.rs` inside `playlist_tile`, change `if ui.clicked(more)` to `if ui.clicked(more) || ui.right_clicked(me)`.

## 7. Cleanup once wired

After wiring the above into `shell/mod.rs`, you can remove the temporary `#[allow(dead_code)]` attributes in `native/src/pages/library.rs`, `native/src/pages/home.rs`, and `native/src/backend.rs`.
