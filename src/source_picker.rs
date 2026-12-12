//! Choosing what to share when an app asks to record the screen or a window, or to take a
//! screenshot. ShojiWM's portal asks the config, and ShojiWM's default config hands the question
//! to `shoji-bar-4 pick-source`; the same command also works as the portal's
//! `SHOJIWM_PORTAL_PICKER`.
//!
//! `shoji-bar-4 pick-source` reads the question as one JSON object on stdin:
//!
//! ```json
//! {"app_id": "com.obsproject.Studio", "prefer": "screen",
//!  "sources": [{"id": "DP-1", "kind": "output", "name": "DP-1", "description": "...",
//!               "width": 2560, "height": 1440, "refresh_mhz": 144000},
//!              {"id": "...", "kind": "window", "title": "...", "app_id": "...",
//!               "toplevel_identifier": "..."}]}
//! ```
//!
//! The dialog shows thumbnails through `ext-image-copy-capture-v1`: outputs by name, windows by
//! their `ext-foreign-toplevel-list-v1` identifier. Without one, or when the compositor can't take
//! them, the icon stays.
//!
//! It passes it to the running shell, which opens a dialog, and prints the id of the choice. It
//! exits with 1 when the dialog is dismissed and with 127 when no shell is running or the running
//! one does not know `pick-source`, which tells ShojiWM to let the portal ask with its own window. Closing its stdout or killing it withdraws
//! the question: the dialog closes.

use crate::appinfo::{app_for, app_id_icon};
use crate::theme::{TextStyle, colors, elevation};
use crate::ui::*;
use anti_webui::prelude::*;
use anti_webui::shell::prelude::*;
use anti_webui_md3e::components::text_button;
use anti_webui_md3e::icons::{self, Symbol};
use anti_webui_md3e::motion::fast_spatial;
use serde_json::Value;
use std::cell::{Cell, RefCell};
use std::io::{BufRead, BufReader, Read, Write};
use std::os::unix::net::UnixStream;
use std::rc::Rc;
use std::sync::{Arc, mpsc};
use std::time::Duration;

/// How often a question's thread looks whether the asker gave up.
const POLL: Duration = Duration::from_millis(100);
/// How big a thumbnail is, in logical pixels.
const THUMB_W: f32 = 104.0;
const THUMB_H: f32 = 58.0;
/// How long after the last picture a thumbnail is taken again, once what it shows has changed.
const THUMB_EVERY: Duration = Duration::from_secs(1);

#[derive(Clone, Debug, PartialEq)]
enum SourceKind {
    Output,
    Window,
}

#[derive(Clone, Debug, PartialEq)]
struct Source {
    id: String,
    kind: SourceKind,
    title: String,
    detail: String,
    app_id: String,
    /// What to take thumbnails of: the output's name, or the window's
    /// `ext-foreign-toplevel-list-v1` identifier. Empty for none.
    capture: String,
}

#[derive(Clone, Debug, PartialEq)]
struct Question {
    /// Who asks, as the app names itself; empty if unknown.
    app_id: String,
    prefer_windows: bool,
    sources: Vec<Source>,
}

impl Question {
    fn parse(json: &str) -> Option<Self> {
        let value: Value = serde_json::from_str(json).ok()?;
        let text =
            |v: &Value, key: &str| v.get(key).and_then(Value::as_str).unwrap_or("").to_owned();
        let number = |v: &Value, key: &str| v.get(key).and_then(Value::as_i64).unwrap_or(0);
        let sources = value
            .get("sources")?
            .as_array()?
            .iter()
            .filter_map(|source| {
                let id = text(source, "id");
                if id.is_empty() {
                    return None;
                }
                match source.get("kind").and_then(Value::as_str)? {
                    "output" => {
                        let (w, h) = (number(source, "width"), number(source, "height"));
                        let hz = number(source, "refresh_mhz") as f64 / 1000.0;
                        let mut detail = format!("{w} × {h}");
                        if hz > 0.0 {
                            detail.push_str(&format!(" · {hz:.0} Hz"));
                        }
                        let description = text(source, "description");
                        let name = text(source, "name");
                        Some(Source {
                            capture: name.clone(),
                            id,
                            kind: SourceKind::Output,
                            title: if description.is_empty() {
                                name
                            } else {
                                description
                            },
                            detail,
                            app_id: String::new(),
                        })
                    }
                    "window" => {
                        let app_id = text(source, "app_id");
                        let app_name = app_for(&app_id)
                            .map(|a| a.name)
                            .unwrap_or_else(|| app_id.clone());
                        let title = text(source, "title");
                        // No title: the app's name stands in, and nothing goes under it.
                        let (title, detail) = if title.is_empty() {
                            (app_name, String::new())
                        } else {
                            (title, app_name)
                        };
                        Some(Source {
                            capture: text(source, "toplevel_identifier"),
                            id,
                            kind: SourceKind::Window,
                            title,
                            detail,
                            app_id,
                        })
                    }
                    _ => None,
                }
            })
            .collect();
        Some(Self {
            app_id: text(&value, "app_id"),
            prefer_windows: value.get("prefer").and_then(Value::as_str) == Some("window"),
            sources,
        })
    }

    /// The asker, as people know it.
    fn asker(&self) -> String {
        if self.app_id.is_empty() {
            return "An app".into();
        }
        app_for(&self.app_id)
            .map(|a| a.name)
            .unwrap_or_else(|| self.app_id.clone())
    }
}

/// `shoji-bar-4 pick-source`: asks the running shell, prints the choice. Returns the exit code.
pub fn run_command() -> i32 {
    let mut question = String::new();
    if let Err(e) = std::io::stdin().read_to_string(&mut question) {
        eprintln!("shoji-bar-4: reading the question failed: {e}");
        return 1;
    }
    let question = question.trim();
    if Question::parse(question).is_none() {
        eprintln!("shoji-bar-4: the question is not a source pick");
        return 1;
    }
    let mut stream = match UnixStream::connect(crate::ipc::socket()) {
        Ok(stream) => stream,
        Err(e) => {
            // 127: as if there were no picker, so the portal's own asks.
            eprintln!("shoji-bar-4: no shell is running: {e}");
            return 127;
        }
    };
    if writeln!(stream, "pick-source {question}").is_err() {
        return 127;
    }
    let mut answer = String::new();
    if BufReader::new(&stream).read_line(&mut answer).is_err() {
        return 1;
    }
    let answer = answer.trim();
    match answer.strip_prefix("ok ") {
        Some(id) if !id.is_empty() => {
            println!("{id}");
            0
        }
        _ if answer == "cancelled" => 1,
        // A shell from before `pick-source` ("unknown command"), or none answering: as if there
        // were no picker, so the portal's own asks rather than the request being turned down.
        _ => {
            eprintln!("shoji-bar-4: the shell did not take the question: {answer:?}");
            127
        }
    }
}

/// What a question's thread tells the UI thread.
pub enum Message {
    Ask {
        id: u64,
        json: String,
        answer: mpsc::Sender<Option<String>>,
    },
    /// The asker gave up.
    Withdraw(u64),
}

struct Pending {
    id: u64,
    answer: mpsc::Sender<Option<String>>,
}

thread_local! {
    static PENDING: RefCell<Option<Pending>> = const { RefCell::new(None) };
    static QUESTION: Cell<Option<Signal<Option<Rc<Question>>>>> = const { Cell::new(None) };
}

fn question() -> Signal<Option<Rc<Question>>> {
    QUESTION.with(|q| {
        q.get().unwrap_or_else(|| {
            let (s, _) = create_root(|| signal(None));
            q.set(Some(s));
            s
        })
    })
}

/// Answers the open question, if any, and forgets it.
fn answer(choice: Option<String>) {
    if let Some(pending) = PENDING.with(|p| p.borrow_mut().take()) {
        let _ = pending.answer.send(choice);
    }
}

/// The way in for questions, made on the UI thread. Call once, from the root.
pub fn install() -> Arc<UiSender<Message>> {
    // A dismissed dialog (Escape, a click outside, another panel) is a "no".
    effect(|| {
        let open =
            crate::panels::current().is_some_and(|(_, p)| p == crate::panels::Panel::SourcePick);
        if !open {
            answer(None);
            question().set(None);
        }
    });
    Arc::new(ui_channel(|message: Message| match message {
        Message::Ask {
            id,
            json,
            answer: reply,
        } => {
            let Some(asked) = Question::parse(&json) else {
                let _ = reply.send(None);
                return;
            };
            // One at a time: a new question turns down the one before.
            answer(None);
            PENDING.with(|p| *p.borrow_mut() = Some(Pending { id, answer: reply }));
            question().set(Some(Rc::new(asked)));
            if let Some(output) = crate::ipc::focused_output() {
                crate::panels::open(&output, crate::panels::Panel::SourcePick);
            } else {
                answer(None);
            }
        }
        Message::Withdraw(id) => {
            let current = PENDING.with(|p| p.borrow().as_ref().map(|p| p.id));
            if current == Some(id) {
                PENDING.with(|p| p.borrow_mut().take());
                crate::panels::close();
            }
        }
    }))
}

/// Serves one `pick-source` connection on a thread of its own: questions wait for a person, so they
/// must not hold up the other commands.
pub fn serve(stream: UnixStream, json: String, to_ui: Arc<UiSender<Message>>) {
    static NEXT: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(1);
    let id = NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    let _ = std::thread::Builder::new()
        .name("shoji-bar-4 pick".into())
        .spawn(move || {
            let (reply, choice) = mpsc::channel();
            to_ui.send(Message::Ask {
                id,
                json,
                answer: reply,
            });
            if stream.set_nonblocking(true).is_err() {
                to_ui.send(Message::Withdraw(id));
                return;
            }
            let said = loop {
                match choice.recv_timeout(POLL) {
                    Ok(Some(source)) => break format!("ok {source}"),
                    Ok(None) | Err(mpsc::RecvTimeoutError::Disconnected) => {
                        break "cancelled".into();
                    }
                    Err(mpsc::RecvTimeoutError::Timeout) => {}
                }
                if hung_up(&stream) {
                    to_ui.send(Message::Withdraw(id));
                    return;
                }
            };
            let _ = stream.set_nonblocking(false);
            let _ = writeln!(&stream, "{said}");
        });
}

/// Whether the asker closed its end; anything more it sends is dropped. `stream` is non-blocking.
fn hung_up(stream: &UnixStream) -> bool {
    let mut buffer = [0u8; 64];
    loop {
        match (&*stream).read(&mut buffer) {
            Ok(0) => return true,
            Ok(_) => {}
            Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => return false,
            Err(e) if e.kind() == std::io::ErrorKind::Interrupted => {}
            Err(_) => return true,
        }
    }
}

/// A question to look at in `shoji-bar-4 preview source-pick`.
pub fn preview_question() {
    let asked = Question::parse(
        r#"{"app_id":"com.obsproject.Studio","prefer":"screen","sources":[
            {"id":"eDP-1","kind":"output","name":"eDP-1","description":"Built-in display","width":2560,"height":1600,"refresh_mhz":165000},
            {"id":"DP-1","kind":"output","name":"DP-1","description":"","width":3840,"height":2160,"refresh_mhz":60000},
            {"id":"1","kind":"window","title":"ShojiWM — GitHub","app_id":"google-chrome"},
            {"id":"2","kind":"window","title":"~/Documents/development","app_id":"kitty"},
            {"id":"3","kind":"window","title":"","app_id":"org.gnome.Nautilus"}]}"#,
    );
    // No thumbnails: the preview runs in the session, whose screens these names may be.
    let asked = asked.map(|mut asked| {
        for source in &mut asked.sources {
            source.capture.clear();
        }
        asked
    });
    question().set(asked.map(Rc::new));
}

const WIDTH: f32 = 520.0;
const LIST_HEIGHT: f32 = 420.0;

/// The dialog: who asks, then the screens and the windows, in the order the app prefers.
pub fn panel() -> Div {
    let Some(asked) = question().get_untracked() else {
        return div();
    };
    let (outputs, windows): (Vec<_>, Vec<_>) = asked
        .sources
        .iter()
        .cloned()
        .partition(|s| s.kind == SourceKind::Output);
    let mut sections = vec![("Screens", outputs), ("Windows", windows)];
    if asked.prefer_windows {
        sections.reverse();
    }
    // In the order they are shown, for the arrow keys.
    let ordered: Rc<Vec<String>> = Rc::new(
        sections
            .iter()
            .flat_map(|(_, sources)| sources.iter().map(|s| s.id.clone()))
            .collect(),
    );
    let chosen = signal(0usize);
    let mut list = div()
        .max_h(LIST_HEIGHT)
        .overflow_y_scroll()
        // Clear of the scroll bar.
        .pr(8.0_f32)
        .flex()
        .flex_col()
        .gap(4.0_f32);
    let mut order = 0;
    for (heading, sources) in sections {
        if sources.is_empty() {
            continue;
        }
        list = list.child(
            static_txt(TextStyle::LABEL_LARGE, heading)
                .pt(8.0_f32)
                .px(12.0_f32)
                .dyn_style(|s| s.text_color(colors().primary)),
        );
        for source in sources {
            list = list.child(settle_in(order, row(source, order, chosen)));
            order += 1;
        }
    }
    // It takes the keys: ↑↓ move the choice, Enter shares it, Escape turns the request down.
    let focus = node_ref();
    request_frame(move |_| focus.focus());
    let keys = ordered.clone();
    div()
        .node_ref(focus)
        .focusable()
        .on_key_down(move |e| {
            let n = keys.len();
            match &e.key {
                Key::Named(NamedKey::ArrowDown) if n > 0 => {
                    chosen.update(|c| *c = (*c + 1).min(n - 1))
                }
                Key::Named(NamedKey::ArrowUp) => chosen.update(|c| *c = c.saturating_sub(1)),
                Key::Named(NamedKey::Enter) => {
                    if let Some(id) = keys.get(chosen.get_untracked()) {
                        answer(Some(id.clone()));
                        crate::panels::close();
                    }
                }
                Key::Named(NamedKey::Escape) => crate::panels::close(),
                _ => return,
            }
            e.stop_propagation();
        })
        .w(WIDTH)
        .p(24.0_f32)
        .rounded(28.0_f32)
        .flex()
        .flex_col()
        .gap(16.0_f32)
        .shadows(elevation(3))
        .dyn_style(|s| {
            let c = colors();
            s.bg(c.surface_container_high).text_color(c.on_surface)
        })
        // Clicks on it are not clicks outside it.
        .on_click(|e| e.stop_propagation())
        .child(
            div()
                .flex()
                .flex_row()
                .items_center()
                .gap(12.0_f32)
                .child(sym(icons::SCREEN_SHARE, 28.0, |c| c.primary))
                .child(static_txt(TextStyle::HEADLINE_SMALL, "Share your screen")),
        )
        .child(
            TextStyle::BODY_MEDIUM
                .apply(div().child(format!(
                    "{} wants to see what is on a screen or in a window.",
                    asked.asker()
                )))
                .w_full()
                .dyn_style(|s| s.text_color(colors().on_surface_variant)),
        )
        .child(list)
        .child(
            div()
                .w_full()
                .flex()
                .flex_row()
                .justify_end()
                .child(text_button("Cancel").on_click(|_| crate::panels::close())),
        )
}

/// One source: its icon, what it is, and a detail under it. It lights up while it is the choice,
/// which the pointer and the arrow keys move.
fn row(source: Source, index: usize, chosen: Signal<usize>) -> Div {
    let pressed = signal(false);
    let lit = follow(
        move || if chosen.get() == index { 1.0 } else { 0.0 },
        fast_spatial(),
    );
    let squash = follow(
        move || if pressed.get() { 0.97 } else { 1.0 },
        fast_spatial(),
    );
    let id = source.id.clone();
    div()
        .w_full()
        .h(THUMB_H + 16.0)
        .flex_none()
        .px(12.0_f32)
        .flex()
        .flex_row()
        .items_center()
        .gap(14.0_f32)
        .rounded(16.0_f32)
        .cursor(CursorIcon::Pointer)
        .on_hover(move |h| {
            if h {
                chosen.set(index);
            } else {
                pressed.set(false);
            }
        })
        .on_active(move |a| pressed.set(a))
        .dyn_style(move |s| {
            let c = colors();
            s.bg(c.secondary_container.with_alpha(lit.get()))
                .scale(squash.get())
        })
        .on_click(move |_| {
            answer(Some(id.clone()));
            crate::panels::close();
        })
        .child(thumb(&source))
        .child(
            div()
                .flex()
                .flex_col()
                .min_w(0.0)
                .flex_1()
                .overflow_hidden()
                .child(static_txt(TextStyle::TITLE_SMALL, source.title.clone()))
                .child(
                    static_txt(TextStyle::BODY_SMALL, source.detail.clone())
                        .dyn_style(|s| s.text_color(colors().on_surface_variant)),
                ),
        )
}

/// What the shell knows `source` as, to take its thumbnails, with a key that stays the same while
/// it is there. Reading it tracks the windows: one the portal offers may reach the shell a moment
/// later.
fn capture_target(source: &Source) -> Option<(u64, CaptureTarget)> {
    if source.capture.is_empty() {
        return None;
    }
    match source.kind {
        SourceKind::Output => outputs()
            .into_iter()
            .find(|o| o.name == source.capture)
            .map(|o| (0, o.into())),
        SourceKind::Window => toplevels()
            .all()
            .into_iter()
            .find(|t| t.identifier.as_deref() == Some(source.capture.as_str()))
            .map(|t| (t.id(), t.into())),
    }
}

/// A live picture of `source`, which fades in over its icon once there is one. A window's carries
/// its app's icon in a corner.
fn thumb(source: &Source) -> Div {
    let found = {
        let source = source.clone();
        memo(move || capture_target(&source).map(|(key, _)| key))
    };
    let source = source.clone();
    div()
        .w(THUMB_W)
        .h(THUMB_H)
        .flex_none()
        .relative()
        .rounded(10.0_f32)
        .overflow_hidden()
        .dyn_style(|s| s.bg(colors().surface_container_highest))
        .child(dyn_view(move || {
            let shot = found
                .get()
                .and_then(|_| untrack(|| capture_target(&source)))
                .map(|(_, target)| {
                    // Up to three device pixels to a logical one: sharp at any scale people use.
                    let options = CaptureOptions::default()
                        .max_size((THUMB_W * 3.0) as u32, (THUMB_H * 3.0) as u32)
                        .every(THUMB_EVERY);
                    capture(target, options)
                });
            thumb_layers(&source, shot)
        }))
}

/// The icon until there is a picture, then the picture.
fn thumb_layers(source: &Source, shot: Option<Capture>) -> Div {
    let pictured = {
        let shot = shot.clone();
        move || shot.as_ref().is_some_and(|s| s.picture().is_some())
    };
    let fallback = source.clone();
    let layers = div().absolute().inset(0.0).child(show(
        {
            let pictured = pictured.clone();
            move || !pictured()
        },
        move || {
            div()
                .absolute()
                .inset(0.0)
                .flex()
                .items_center()
                .justify_center()
                .child(icon(&fallback))
        },
    ));
    let Some(shot) = shot else {
        return layers;
    };
    let badge = (source.kind == SourceKind::Window)
        .then(|| app_id_icon(&source.app_id, 64))
        .flatten();
    layers.child(
        show(pictured, move || {
            let shot = shot.clone();
            let mut picture = div().absolute().inset(0.0).child(
                bitmap_view(move || shot.picture())
                    .absolute()
                    .inset(0.0)
                    .object_fit(ObjectFit::Contain),
            );
            if let Some(path) = badge.clone() {
                picture = picture.child(
                    div()
                        .absolute()
                        .right(4.0)
                        .bottom(4.0)
                        .size(22.0)
                        .rounded(11.0_f32)
                        .flex()
                        .items_center()
                        .justify_center()
                        .shadows(elevation(1))
                        .dyn_style(|s| s.bg(colors().surface_container_high))
                        .child(img(path).object_fit(ObjectFit::Contain).size(16.0)),
                );
            }
            picture
        })
        .enter(|s| s.opacity(0.0_f32))
        .transition(emphasized(300)),
    )
}

fn icon(source: &Source) -> Div {
    let symbol: &'static Symbol = match source.kind {
        SourceKind::Output => icons::MONITOR,
        SourceKind::Window => icons::WEB_ASSET,
    };
    let frame = div()
        .size(36.0)
        .flex_none()
        .flex()
        .items_center()
        .justify_center();
    match (source.kind == SourceKind::Window)
        .then(|| app_id_icon(&source.app_id, 64))
        .flatten()
    {
        Some(path) => frame.child(img(path).object_fit(ObjectFit::Contain).size(32.0)),
        None => frame.child(sym(symbol, 28.0, |c| c.on_surface_variant)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_question_lists_its_screens_and_windows() {
        let asked = Question::parse(
            r#"{"app_id":"obs","prefer":"window","sources":[
                {"id":"DP-1","kind":"output","name":"DP-1","description":"","width":2560,"height":1440,"refresh_mhz":143998},
                {"id":"w-1","kind":"window","title":"","app_id":"zzz.unknown","toplevel_identifier":"ext-7"},
                {"id":"","kind":"window"},
                {"id":"x","kind":"other"}]}"#,
        )
        .unwrap();
        assert!(asked.prefer_windows);
        assert_eq!(asked.app_id, "obs");
        assert_eq!(asked.sources.len(), 2);
        assert_eq!(asked.sources[0].title, "DP-1");
        assert_eq!(asked.sources[0].detail, "2560 × 1440 · 144 Hz");
        // No title: the app stands in.
        assert_eq!(asked.sources[1].title, "zzz.unknown");
        assert_eq!(asked.sources[1].detail, "");
        // Thumbnails: outputs by name, windows by their foreign-toplevel identifier.
        assert_eq!(asked.sources[0].capture, "DP-1");
        assert_eq!(asked.sources[1].capture, "ext-7");
        assert!(Question::parse("{}").is_none());
        assert!(Question::parse("not json").is_none());
    }
}
