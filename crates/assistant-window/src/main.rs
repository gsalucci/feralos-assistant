//! The window of the FeralOS assistant, in two forms: an ordinary window, and with `--floating` a
//! quick window at the top centre of the screen (a layer-shell surface, so the compositor needs
//! no rule for it) that closes on Escape and on the loss of focus. `--toggle` asks the service
//! first: when a floating window is open it is closed and this program ends.
//!
//! This file only draws. What is shown and what a key or a button sends is decided by
//! `assistant_proto::view::Front`, which is tested without a screen. Three rules of the drawing:
//! every text is plain text (no markup, no links); text of the system daemon (`untrusted`, `table`)
//! stands in a framed block of its own with a caption, in a fixed-width font, and never beside a
//! control; a destructive confirmation gets an entry field and no button.

use std::os::unix::net::UnixStream;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};

use assistant_proto::view::{table_lines, Effect, Escape, Front};
use assistant_proto::{
    write_line, Block, ByeReason, Client, ClientKind, Event, Input, Request, ToggleAction, Typed,
    MAIN,
};
use cosmic::app::{Core, Settings, Task};
use cosmic::iced::event::wayland::{Event as WaylandEvent, LayerEvent};
use cosmic::iced::event::PlatformSpecific;
use cosmic::iced::futures::channel::mpsc;
use cosmic::iced::futures::{SinkExt, StreamExt};
use cosmic::iced::platform_specific::runtime::wayland::layer_surface::{
    IcedMargin, SctkLayerSurfaceSettings,
};
use cosmic::iced::platform_specific::shell::commands::layer_surface::{
    get_layer_surface, Anchor, KeyboardInteractivity, Layer,
};
use cosmic::iced::{window, Length, Size, Subscription};
use cosmic::widget;
use cosmic::ApplicationExt;
use cosmic::Element;

/// The floating window: placed and sized like a launcher.
const FLOATING_SIZE: (u32, u32) = (720, 480);
const FLOATING_FROM_TOP: i32 = 96;

#[derive(Debug, Clone, Hash)]
struct Flags {
    socket: PathBuf,
    floating: bool,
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
    Unfocused,
}

struct Window {
    core: Core,
    flags: Flags,
    front: Front,
    out: Option<Arc<Mutex<UnixStream>>>,
    lost: Option<String>,
    entry: widget::Id,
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

    fn content(&self) -> Element<'_, Message> {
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
        widget::container(page)
            .class(cosmic::theme::Container::WindowBackground)
            .width(Length::Fill)
            .height(Length::Fill)
            .into()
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
            let kind = if flags.floating {
                ClientKind::FloatingWindow
            } else {
                ClientKind::Window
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
                    Ok(_) => Err("The assistant could not be started; `assistant start` in a terminal says why.".into()),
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
            tell(Message::Lost(
                "The assistant's service closed the connection.".into(),
            ));
        });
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
        let task = if flags.floating {
            get_layer_surface(SctkLayerSurfaceSettings {
                id: window::Id::unique(),
                // above a full-screen window too, as a launcher is
                layer: Layer::Overlay,
                // focus on demand: a click elsewhere takes the focus away, and that closes the window
                keyboard_interactivity: KeyboardInteractivity::OnDemand,
                anchor: Anchor::TOP,
                margin: IcedMargin {
                    top: FLOATING_FROM_TOP,
                    ..IcedMargin::default()
                },
                size: Some((Some(FLOATING_SIZE.0), Some(FLOATING_SIZE.1))),
                namespace: "feralos-assistant".into(),
                ..SctkLayerSurfaceSettings::default()
            })
        } else {
            Task::none()
        };
        let mut window = Window {
            core,
            front: Front::new(MAIN, flags.floating),
            flags,
            out: None,
            lost: None,
            entry: widget::Id::unique(),
        };
        window.set_header_title("Assistant".to_string());
        (window, task)
    }

    fn view(&self) -> Element<'_, Message> {
        self.content()
    }

    fn view_window(&self, _id: window::Id) -> Element<'_, Message> {
        self.content()
    }

    fn subscription(&self) -> Subscription<Message> {
        let unfocused = cosmic::iced::event::listen_with(|event, _, _| match event {
            cosmic::iced::Event::PlatformSpecific(PlatformSpecific::Wayland(
                WaylandEvent::Layer(LayerEvent::Unfocused, ..),
            )) => Some(Message::Unfocused),
            _ => None,
        });
        Subscription::batch([
            Subscription::run_with(self.flags.clone(), service),
            unfocused,
        ])
    }

    fn on_escape(&mut self) -> Task<Message> {
        match self.front.escape() {
            Escape::Cancel(request) => self.send(Some(request)),
            Escape::Close => close(),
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
                if self.front.apply(event) == Effect::Close {
                    close();
                }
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
            Message::Unfocused if self.flags.floating => close(),
            Message::Unfocused => {}
        }
        Task::none()
    }
}

const USAGE: &str = "usage: assistant-window [--floating [--toggle]] [--socket PATH]\n\n  --floating   the quick window at the top of the screen; Escape or a click elsewhere closes it\n  --toggle     close the floating window when one is open (for a key binding and the panel's logo)";

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let (mut floating, mut toggle, mut socket) = (false, false, assistant_proto::socket_path());
    let mut args = std::env::args().skip(1);
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--floating" => floating = true,
            "--toggle" => toggle = true,
            "--socket" => socket = args.next().map(PathBuf::from),
            _ => return Err(USAGE.into()),
        }
    }
    let socket =
        socket.ok_or("XDG_RUNTIME_DIR is not set: the assistant's service has no socket")?;
    if toggle {
        // no service means no window is open: this one opens
        if let Ok(mut control) = Client::connect(&socket, ClientKind::Control) {
            control.send(&Request::Toggle)?;
            while let Some(event) = control.event()? {
                match event {
                    Event::Toggled {
                        action: ToggleAction::Closed,
                    } => return Ok(()),
                    Event::Toggled {
                        action: ToggleAction::Open,
                    } => break,
                    _ => {}
                }
            }
        }
    }
    let settings = Settings::default()
        .size(Size::new(760.0, 600.0))
        .no_main_window(floating);
    cosmic::app::run::<Window>(settings, Flags { socket, floating })?;
    Ok(())
}

/// Closes the window. The process holds nothing worth an orderly end: the conversation lives in
/// the service. (The toolkit's own exit panics at this revision when no main window exists.)
fn close() -> ! {
    std::process::exit(0)
}
