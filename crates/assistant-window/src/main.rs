//! The windows of the FeralOS assistant.
//!
//! - `assistant-window`: the ordinary window.
//! - `assistant-window --button`: the overlay. A small round button with the FeralOS logo in a
//!   corner of the screen (a layer-shell surface that never takes the keyboard). A click opens the
//!   conversation as a speech balloon beside it; a click again, Escape, or a click elsewhere
//!   closes the balloon, and the conversation stays. Nothing starts, and nothing is shown, before
//!   the first click: the assistant speaks only when asked. Afterwards the button shows one of
//!   two small marks: the assistant is working, or an answer came while the balloon was closed.
//! - `assistant-window --toggle`: what the one key (`Mod+A`) runs. With the overlay on in the
//!   settings it opens or closes the balloon; with it off it opens the ordinary window, or closes
//!   the one that is open.
//!
//! This file only draws. What is shown and what a key or a button sends is decided by
//! `assistant_proto::view::Front`, which is tested without a screen. Three rules of the drawing:
//! every text is plain text (no markup, no links); text of the system daemon (`untrusted`, `table`)
//! stands in a framed block of its own with a caption, in a fixed-width font, and never beside a
//! control; a destructive confirmation gets an entry field and no button.

use std::os::unix::net::{UnixListener, UnixStream};
use std::path::PathBuf;
use std::sync::{Arc, Mutex, OnceLock};

use assistant_proto::settings::{Corner, Form, Settings};
use assistant_proto::view::{table_lines, Escape, Front};
use assistant_proto::{
    toggle, write_line, Block, ByeReason, Client, ClientKind, Event, Input, Request, Typed, MAIN,
};
use cosmic::app::{Core, Settings as AppSettings, Task};
use cosmic::iced::event::wayland::{Event as WaylandEvent, LayerEvent};
use cosmic::iced::event::PlatformSpecific;
use cosmic::iced::futures::channel::mpsc;
use cosmic::iced::futures::{SinkExt, StreamExt};
use cosmic::iced::platform_specific::runtime::wayland::layer_surface::{
    IcedMargin, SctkLayerSurfaceSettings,
};
use cosmic::iced::platform_specific::shell::commands::layer_surface::{
    destroy_layer_surface, get_layer_surface, Anchor, KeyboardInteractivity, Layer,
};
use cosmic::iced::{window, Alignment, Background, Border, Color, Length, Size, Subscription};
use cosmic::widget;
use cosmic::ApplicationExt;
use cosmic::Element;

/// The button: its side, and its distance from the two edges of its corner.
const BUTTON: u32 = 56;
const EDGE: i32 = 16;
/// The balloon, tail included.
const BALLOON: (u32, u32) = (440, 560);
/// The balloon stands this far from the button.
const GAP: i32 = 6;

/// Where the toggles of the key arrive: taken in `main`, before any window exists.
static TOGGLES: OnceLock<UnixListener> = OnceLock::new();

#[derive(Debug, Clone, Hash)]
struct Flags {
    socket: PathBuf,
    form: Form,
    corner: Corner,
    /// The overlay: open the balloon at once (the key started this program).
    open: bool,
}

#[derive(Debug, Clone)]
enum Message {
    /// The connection to the service stands; this is its sending half.
    Connected(Arc<Mutex<UnixStream>>),
    Service(Event),
    Lost(String),
    /// The entry field changed. What is typed may be a password: `Typed` prints no content.
    Typed(Typed),
    Submit,
    Press(usize),
    /// The button was clicked, or the key pressed.
    Toggle,
    Unfocused,
}

struct Window {
    core: Core,
    flags: Flags,
    front: Front,
    /// The service is asked for only once the person opened the conversation.
    wanted: bool,
    out: Option<Arc<Mutex<UnixStream>>>,
    lost: Option<String>,
    entry: widget::Id,
    button: window::Id,
    balloon: Option<window::Id>,
}

fn corner_anchor(corner: Corner) -> Anchor {
    let vertical = if corner.top() {
        Anchor::TOP
    } else {
        Anchor::BOTTOM
    };
    let horizontal = if corner.left() {
        Anchor::LEFT
    } else {
        Anchor::RIGHT
    };
    vertical | horizontal
}

/// A margin of `vertical` from the corner's top or bottom edge and `EDGE` from its side edge.
fn corner_margin(corner: Corner, vertical: i32) -> IcedMargin {
    IcedMargin {
        top: if corner.top() { vertical } else { 0 },
        bottom: if corner.top() { 0 } else { vertical },
        left: if corner.left() { EDGE } else { 0 },
        right: if corner.left() { 0 } else { EDGE },
    }
}

fn colors() -> (Color, Color, Color) {
    let theme = cosmic::theme::active();
    let theme = theme.cosmic();
    (
        theme.bg_color().into(),
        theme.bg_divider().into(),
        theme.accent_color().into(),
    )
}

/// A filled, rounded shape in the colors of the theme: the button and the balloon.
fn rounded(radius: f32) -> cosmic::theme::Container<'static> {
    cosmic::theme::Container::custom(move |_| {
        let (fill, line, _) = colors();
        cosmic::iced::widget::container::Style {
            background: Some(Background::Color(fill)),
            border: Border {
                color: line,
                width: 1.0,
                radius: radius.into(),
            },
            ..Default::default()
        }
    })
}

impl Window {
    fn send(&mut self, request: Option<Request>) {
        let (Some(request), Some(out)) = (request, &self.out) else {
            return;
        };
        let sent = out
            .lock()
            .map_err(|e| e.to_string())
            .and_then(|mut out| write_line(&mut *out, &request).map_err(|e| e.to_string()));
        if let Err(why) = sent {
            self.lost = Some(format!("The assistant's service is gone ({why})."));
        }
    }

    /// The one line under the conversation: what is awaited, or what went wrong.
    fn status(&self) -> Option<String> {
        let view = &self.front.view;
        if let Some(lost) = &self.lost {
            return Some(lost.clone());
        }
        match view.ended {
            Some(ByeReason::Idle) => {
                return Some(
                    "The assistant went to sleep. Open the window again to wake it.".into(),
                )
            }
            Some(ByeReason::Stopped) => return Some("The assistant was stopped.".into()),
            None => {}
        }
        view.problem
            .clone()
            .or_else(|| view.progress.clone())
            .or_else(|| view.notice.clone())
            .or_else(|| {
                view.seq
                    .is_none()
                    .then(|| "Starting the assistant…".to_string())
            })
    }

    fn block<'a>(&self, block: &'a Block) -> Element<'a, Message> {
        // text of the system: a frame, a caption, a fixed-width font, and nothing else in the frame
        let framed = |lines: Vec<String>| -> Element<'a, Message> {
            let mut inside = widget::Column::new().spacing(2);
            inside = inside.push(widget::text::caption("From the system"));
            for line in lines {
                inside = inside.push(widget::text::monotext(line));
            }
            widget::container(inside)
                .class(cosmic::theme::Container::Card)
                .padding(10)
                .width(Length::Fill)
                .into()
        };
        match block {
            Block::Assistant { text } => widget::text::body(text.as_str()).into(),
            Block::Person { text } => widget::container(widget::text::body(text.as_str()))
                .class(cosmic::theme::Container::Primary)
                .padding(8)
                .into(),
            Block::Untrusted { lines } => framed(lines.clone()),
            Block::Table { columns, rows } => framed(table_lines(columns, rows)),
        }
    }

    /// The conversation and its entry field: the same in the ordinary window and in the balloon.
    fn conversation(&self) -> Element<'_, Message> {
        let view = &self.front.view;
        let mut conversation = widget::Column::new().spacing(10).padding(4);
        for block in &view.blocks {
            conversation = conversation.push(self.block(block));
        }
        let mut page = widget::Column::new().spacing(10).padding(14).push(
            cosmic::iced::widget::scrollable(conversation)
                .anchor_bottom()
                .width(Length::Fill)
                .height(Length::Fill),
        );
        if let Some(status) = self.status() {
            page = page.push(widget::text::caption(status));
        }
        if let Input::Choice { options } = &view.input {
            // the buttons of a choice; the same numbers answer from the keyboard
            for (i, option) in options.iter().enumerate() {
                let label = format!("{}. {option}", i + 1);
                page = page.push(widget::button::standard(label).on_press(Message::Press(i + 1)));
            }
        }
        if self.front.view.waits() {
            let placeholder = match &view.input {
                Input::Hidden => "Type the value; it is not shown",
                Input::TypedWord { .. } => "Type the word to confirm; anything else cancels",
                Input::Choice { .. } => "Type a number, or say it in words",
                _ => "Ask the assistant",
            };
            let field = if view.entry_hidden() {
                widget::secure_input(placeholder, self.front.entry.as_str(), None, true)
            } else {
                widget::text_input(placeholder, self.front.entry.as_str())
            };
            page = page.push(
                field
                    .id(self.entry.clone())
                    .on_input(|typed| Message::Typed(Typed(typed)))
                    .on_submit(|_| Message::Submit),
            );
        }
        page.into()
    }

    /// The button: the logo, and at most one small mark. It never moves by itself.
    fn button_view(&self) -> Element<'_, Message> {
        let logo = widget::icon::from_name("feralos-logo").size(36).icon();
        let (_, _, accent) = colors();
        let mark = if self.front.working() {
            "…"
        } else if self.front.unread {
            "●"
        } else {
            ""
        };
        let face = cosmic::iced::widget::stack![
            widget::container(logo).center(Length::Fill),
            widget::container(widget::text::body(mark).class(cosmic::theme::Text::Color(accent)))
                .align_x(Alignment::End)
                .align_y(Alignment::Start)
                .padding([0, 6])
                .width(Length::Fill)
                .height(Length::Fill),
        ];
        let round = widget::container(face)
            .class(rounded(BUTTON as f32 / 2.0))
            .width(Length::Fill)
            .height(Length::Fill);
        cosmic::iced::widget::mouse_area(round)
            .on_press(Message::Toggle)
            .into()
    }

    /// The balloon: a rounded body and a tail that points at the button.
    fn balloon_view(&self) -> Element<'_, Message> {
        let corner = self.flags.corner;
        let body: Element<'_, Message> = widget::container(self.conversation())
            .class(rounded(18.0))
            .width(Length::Fill)
            .height(Length::Fill)
            .into();
        let (fill, _, _) = colors();
        // shortcut: the tail is a triangle glyph in the balloon's color, not a drawn shape joined
        // to the outline. Upgrade to a canvas path when the look is settled on FeralOS.
        let glyph = if corner.top() { "▲" } else { "▼" };
        let tail =
            widget::container(widget::text::title3(glyph).class(cosmic::theme::Text::Color(fill)))
                .align_x(if corner.left() {
                    Alignment::Start
                } else {
                    Alignment::End
                })
                .padding([0, 16])
                .width(Length::Fill);
        let mut all = widget::Column::new().spacing(-8.0);
        all = if corner.top() {
            all.push(tail).push(body)
        } else {
            all.push(body).push(tail)
        };
        all.into()
    }

    fn open_balloon(&mut self) -> Task<Message> {
        let id = window::Id::unique();
        self.balloon = Some(id);
        self.wanted = true;
        let corner = self.flags.corner;
        Task::batch([
            get_layer_surface(SctkLayerSurfaceSettings {
                id,
                layer: Layer::Top,
                // focus on demand: a click elsewhere takes the focus away, and that closes it
                keyboard_interactivity: KeyboardInteractivity::OnDemand,
                anchor: corner_anchor(corner),
                margin: corner_margin(corner, EDGE + BUTTON as i32 + GAP),
                size: Some((Some(BALLOON.0), Some(BALLOON.1))),
                namespace: "feralos-assistant-balloon".into(),
                ..SctkLayerSurfaceSettings::default()
            }),
            widget::text_input::focus(self.entry.clone()),
        ])
    }

    fn close_balloon(&mut self) -> Task<Message> {
        self.front.close();
        match self.balloon.take() {
            Some(id) => destroy_layer_surface(id),
            None => Task::none(),
        }
    }

    /// The button was clicked or the key pressed.
    fn toggle(&mut self) -> Task<Message> {
        match self.flags.form {
            // the key closes the ordinary window that is open
            Form::Window => close(),
            Form::Overlay if self.front.toggle() => self.open_balloon(),
            Form::Overlay => self.close_balloon(),
        }
    }
}

/// The connection to the service, as a stream of messages. The service is started when none runs.
fn service(flags: &Flags) -> impl cosmic::iced::futures::Stream<Item = Message> {
    let flags = flags.clone();
    cosmic::iced::stream::channel(64, async move |mut output: mpsc::Sender<Message>| {
        let (events, mut received) = mpsc::unbounded();
        std::thread::spawn(move || {
            let tell = |m: Message| events.unbounded_send(m).is_ok();
            let lost = |why: String| drop(events.unbounded_send(Message::Lost(why)));
            let kind = match flags.form {
                Form::Overlay => ClientKind::Balloon,
                Form::Window => ClientKind::Window,
            };
            let connected = Client::connect(&flags.socket, kind).or_else(|_| {
                // no service: the one command starts it and returns when the models are loaded
                let started = std::process::Command::new("assistant")
                    .arg("start")
                    .arg("--socket")
                    .arg(&flags.socket)
                    .stdout(std::process::Stdio::null())
                    .status();
                match started {
                    Ok(status) if status.success() => Client::connect(&flags.socket, kind),
                    Ok(_) => Err(
                        "The assistant could not be started; `assistant start` in a terminal says why."
                            .into(),
                    ),
                    Err(e) => Err(format!("The program `assistant` could not be run: {e}")),
                }
            });
            let mut client = match connected {
                Ok(client) => client,
                Err(why) => return lost(why),
            };
            match client.sender() {
                Ok(out) => tell(Message::Connected(Arc::new(Mutex::new(out)))),
                Err(why) => return lost(why),
            };
            while let Ok(Some(event)) = client.event() {
                if !tell(Message::Service(event)) {
                    return;
                }
            }
            lost("The assistant's service closed the connection.".into());
        });
        while let Some(message) = received.next().await {
            if output.send(message).await.is_err() {
                return;
            }
        }
    })
}

/// The presses of the key that reach this program through its toggle socket.
fn toggles() -> impl cosmic::iced::futures::Stream<Item = Message> {
    cosmic::iced::stream::channel(8, async move |mut output: mpsc::Sender<Message>| {
        let (presses, mut received) = mpsc::unbounded();
        if let Some(listener) = TOGGLES.get().and_then(|l| l.try_clone().ok()) {
            std::thread::spawn(move || {
                for connection in listener.incoming().flatten() {
                    if toggle::is_press(connection)
                        && presses.unbounded_send(Message::Toggle).is_err()
                    {
                        return;
                    }
                }
            });
        }
        while let Some(message) = received.next().await {
            if output.send(message).await.is_err() {
                return;
            }
        }
    })
}

impl cosmic::Application for Window {
    type Executor = cosmic::executor::Default;
    type Flags = Flags;
    type Message = Message;

    const APP_ID: &'static str = "org.feralos.Assistant";

    fn core(&self) -> &Core {
        &self.core
    }

    fn core_mut(&mut self) -> &mut Core {
        &mut self.core
    }

    fn init(core: Core, flags: Flags) -> (Self, Task<Message>) {
        let overlay = flags.form == Form::Overlay;
        let mut window = Window {
            core,
            front: Front::new(MAIN, overlay),
            wanted: !overlay,
            flags,
            out: None,
            lost: None,
            entry: widget::Id::unique(),
            button: window::Id::unique(),
            balloon: None,
        };
        window.set_header_title("Assistant".to_string());
        if !overlay {
            return (window, Task::none());
        }
        let corner = window.flags.corner;
        let mut tasks = vec![get_layer_surface(SctkLayerSurfaceSettings {
            id: window.button,
            // above the windows, under a full-screen one: the button never covers a film
            layer: Layer::Top,
            // the button never takes the keyboard
            keyboard_interactivity: KeyboardInteractivity::None,
            anchor: corner_anchor(corner),
            margin: corner_margin(corner, EDGE),
            size: Some((Some(BUTTON), Some(BUTTON))),
            namespace: "feralos-assistant-button".into(),
            ..SctkLayerSurfaceSettings::default()
        })];
        if window.flags.open {
            tasks.push(window.toggle());
        }
        (window, Task::batch(tasks))
    }

    /// The surfaces of the overlay are see-through around the round button and the balloon.
    fn style(&self) -> Option<cosmic::iced::theme::Style> {
        let text: Color = cosmic::theme::active().cosmic().on_bg_color().into();
        (self.flags.form == Form::Overlay).then_some(cosmic::iced::theme::Style {
            background_color: Color::TRANSPARENT,
            text_color: text,
            icon_color: text,
        })
    }

    fn view(&self) -> Element<'_, Message> {
        widget::container(self.conversation())
            .class(cosmic::theme::Container::WindowBackground)
            .width(Length::Fill)
            .height(Length::Fill)
            .into()
    }

    fn view_window(&self, id: window::Id) -> Element<'_, Message> {
        if id == self.button {
            self.button_view()
        } else {
            self.balloon_view()
        }
    }

    fn subscription(&self) -> Subscription<Message> {
        let unfocused = cosmic::iced::event::listen_with(|event, _, _| match event {
            cosmic::iced::Event::PlatformSpecific(PlatformSpecific::Wayland(
                WaylandEvent::Layer(LayerEvent::Unfocused, ..),
            )) => Some(Message::Unfocused),
            _ => None,
        });
        let mut all = vec![unfocused, Subscription::run(toggles)];
        if self.wanted {
            all.push(Subscription::run_with(self.flags.clone(), service));
        }
        Subscription::batch(all)
    }

    fn on_escape(&mut self) -> Task<Message> {
        match self.front.escape() {
            Escape::Cancel(request) => self.send(Some(request)),
            Escape::Close => return self.close_balloon(),
            Escape::Nothing => {}
        }
        Task::none()
    }

    fn update(&mut self, message: Message) -> Task<Message> {
        match message {
            Message::Connected(out) => {
                self.out = Some(out);
                let conversation = MAIN.to_string();
                self.send(Some(Request::Open { conversation }));
            }
            Message::Service(event) => {
                self.front.apply(event);
                // the keyboard is always in the entry field: the window needs no pointer
                return widget::text_input::focus(self.entry.clone());
            }
            Message::Lost(why) => self.lost = Some(why),
            Message::Typed(typed) => {
                let request = self.front.typed(typed.0);
                self.send(request);
            }
            Message::Submit => {
                let request = self.front.submit();
                self.send(request);
            }
            Message::Press(number) => {
                let request = self.front.press(number);
                self.send(request);
            }
            Message::Toggle => return self.toggle(),
            Message::Unfocused if self.balloon.is_some() => return self.close_balloon(),
            Message::Unfocused => {}
        }
        Task::none()
    }
}

/// Ends the program. It holds nothing worth an orderly end: the conversation lives in the
/// service. (The toolkit's own exit panics at this revision when no main window exists.)
fn close() -> ! {
    std::process::exit(0)
}

const USAGE: &str = "usage: assistant-window [--button | --toggle] [--socket PATH]\n\n  (nothing)  the ordinary window\n  --button   the floating button with its balloon (the settings may switch it off)\n  --toggle   for the key: the balloon, or with the overlay off the ordinary window; again to close";

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let (mut button, mut pressed, mut socket) = (false, false, assistant_proto::socket_path());
    let mut args = std::env::args().skip(1);
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--button" => button = true,
            "--toggle" => pressed = true,
            "--socket" => socket = args.next().map(PathBuf::from),
            _ => return Err(USAGE.into()),
        }
    }
    let socket =
        socket.ok_or("XDG_RUNTIME_DIR is not set: the assistant's service has no socket")?;
    // a settings file that cannot be read is said, and the defaults hold
    let settings = Settings::load().unwrap_or_else(|why| {
        eprintln!("assistant-window: {why}");
        Settings::default()
    });
    let form = if button || (pressed && settings.toggled_form() == Form::Overlay) {
        Form::Overlay
    } else {
        Form::Window
    };
    if form == Form::Overlay && !settings.overlay {
        // `--button` at the start of the session, with the overlay switched off
        return Ok(());
    }
    // One overlay, and one window that the key knows: a press reaches the one that runs.
    let known = toggle::socket(&socket, form);
    match toggle::listen(&known)? {
        Some(listener) => drop(TOGGLES.set(listener)),
        None if pressed => {
            toggle::pass(&known);
            return Ok(());
        }
        // a second button is not needed; a second ordinary window is allowed
        None if button => return Ok(()),
        None => {}
    }
    let flags = Flags {
        socket,
        form,
        corner: settings.overlay_corner,
        open: pressed,
    };
    let app = AppSettings::default()
        .size(Size::new(760.0, 600.0))
        .no_main_window(form == Form::Overlay);
    cosmic::app::run::<Window>(app, flags)?;
    Ok(())
}
