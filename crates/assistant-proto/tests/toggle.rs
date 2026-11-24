//! The one key, `assistant-window --toggle`, under both settings: which window it means, and
//! that a second press reaches the window the first one opened.

use assistant_proto::settings::{Form, Settings};
use assistant_proto::toggle;

#[test]
fn the_key_means_the_balloon_with_the_overlay_on_and_the_ordinary_window_with_it_off() {
    let folder = std::env::temp_dir().join(format!("fa-toggle-{}", std::process::id()));
    let service = folder.join("feralos-assistant/service.sock");
    for (text, form, file) in [
        ("overlay = on", Form::Overlay, "overlay.sock"),
        ("overlay = off", Form::Window, "window.sock"),
    ] {
        let mut settings = Settings::default();
        settings.apply(text, "test").unwrap();
        assert_eq!(settings.toggled_form(), form);
        let path = toggle::socket(&service, settings.toggled_form());
        assert_eq!(path, folder.join("feralos-assistant").join(file));
        // first press: nothing listens, so the pressing program becomes the window
        assert!(!toggle::pass(&path));
        let window = toggle::listen(&path).unwrap().expect("no other window");
        // second press: the window hears it, and the pressing program does not become a second one
        assert!(toggle::pass(&path));
        assert!(toggle::is_press(window.accept().unwrap().0));
        // a program that only asks whether a window runs presses nothing
        assert!(toggle::listen(&path).unwrap().is_none());
        assert!(!toggle::is_press(window.accept().unwrap().0));
        // the window is gone, its socket file is left behind: the next press opens a new one
        drop(window);
        assert!(!toggle::pass(&path));
        assert!(toggle::listen(&path).unwrap().is_some());
    }
    std::fs::remove_dir_all(&folder).unwrap();
}
