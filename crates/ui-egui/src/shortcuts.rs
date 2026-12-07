//! The Keyboard shortcuts sheet (Help › Keyboard shortcuts…, ⌘/; Jonas, 2026-12-06): every key PingCraft takes, by
//! where it works. The window's own shortcuts come from the command catalog ([`AppCommand`]'s default keys), so the
//! sheet always says what is bound; the keys a message, a chat row and the composer take are listed here as their
//! handlers take them (`message::keys`, `view::row_keys`, `chat::composer_keys`).

use egui::{RichText, Ui, Vec2};

use crate::commands::AppCommand;
use crate::state::State;
use crate::theme::Tokens;
use crate::tl;
use crate::widgets::{Kind, button, hud, note};
use craft_ui::display::Shade;

/// A key as the platform writes it: craft-keymap's `Cmd` is ⌘ on macOS and Ctrl elsewhere.
fn shown(keys: &str) -> String {
    let mac = cfg!(target_os = "macos");
    keys.split('+')
        .map(|part| match (part, mac) {
            ("Cmd", true) => "⌘",
            ("Cmd", false) => "Ctrl",
            ("Ctrl", true) => "⌃",
            ("Alt", true) => "⌥",
            ("Shift", true) => "⇧",
            ("PageDown", _) => "Page Down",
            ("PageUp", _) => "Page Up",
            (other, _) => other,
        })
        .collect::<Vec<_>>()
        .join(if mac { "" } else { "+" })
}

/// The keys a hovered or focused message takes, the keys a chat row takes, the composer's, and the menus'.
fn groups() -> Vec<(&'static str, Vec<(String, &'static str)>)> {
    let window = AppCommand::ALL
        .into_iter()
        .filter(|c| !c.default_keys().is_empty())
        // One alternative per line.
        .map(|c| (c.default_keys().iter().map(|k| shown(k)).collect::<Vec<_>>().join("\n"), c.label()))
        .collect();
    let keys = |list: &[(&str, &'static str)]| list.iter().map(|(k, what)| (shown(k), *what)).collect::<Vec<_>>();
    vec![
        (tl!("Anywhere"), window),
        (
            tl!("A message, hovered or reached with Tab"),
            keys(&[
                ("R", tl!("Reply")),
                ("E", tl!("Edit your message")),
                ("F", tl!("Forward")),
                ("P", tl!("Pin in the chat, or unpin")),
                ("C", tl!("Copy its text")),
                ("I", tl!("Details")),
                ("S", tl!("Select messages")),
                ("+", tl!("More reactions")),
                ("Delete", tl!("Delete your message (asks first)")),
                ("Up", tl!("The message before")),
                ("Down", tl!("The message after")),
                ("Enter", tl!("Open its menu")),
                ("Escape", tl!("Leave the message")),
                ("Shift", tl!("Hold over a message: every action in its bar")),
                ("Alt", tl!("Hold over a message: each icon's key above it")),
                ("Alt+R", tl!("And the other keys: the same with Alt, while the menu bar would take Alt with a letter")),
                ("Shift+Alt+Delete", tl!("Delete your message without asking")),
                ("Shift+Click", tl!("On the bar's delete: delete without asking")),
            ]),
        ),
        (
            tl!("A chat in the inbox, hovered or reached with Tab"),
            keys(&[
                ("Enter", tl!("Open it")),
                ("P", tl!("Pin to the top of the inbox, or unpin")),
                ("U", tl!("Mark as read, or as unread")),
                ("A", tl!("Archive, or move back to the inbox")),
                ("M", tl!("Mute until you turn it back on, or unmute")),
            ]),
        ),
        (
            tl!("Writing a message"),
            keys(&[
                ("Enter", tl!("Send")),
                ("Up", tl!("Edit your last message, in an empty box")),
                ("Cmd+Shift+R", tl!("Reply to the last message")),
                ("Cmd+E", tl!("Emoji")),
                (":name:", tl!("Type an emoji by its name")),
            ]),
        ),
        (
            tl!("Menus"),
            keys(&[
                ("Menu", tl!("Open the menu of what has the keyboard (Shift+F10 too)")),
                ("Up", tl!("The row before")),
                ("Down", tl!("The row after")),
                ("Enter", tl!("Run the row")),
                ("Escape", tl!("Close the menu")),
            ]),
        ),
    ]
}

/// The Keyboard shortcuts sheet, while it is open.
pub fn sheet(ctx: &egui::Context, state: &mut State) {
    if !state.shortcuts {
        return;
    }
    let mut close = false;
    let dismissed = crate::widgets::sheet(
        ctx,
        "keyboard-shortcuts",
        640.0,
        (tl!("Keyboard shortcuts"), ""),
        |ui| {
            let t = Tokens::get(ui.ctx());
            let height = (ui.ctx().content_rect().height() - 220.0).max(200.0);
            egui::ScrollArea::vertical().max_height(height).show(ui, |ui| {
                for (group, rows) in groups() {
                    hud(ui, group, Shade::Muted);
                    for (keys, what) in rows {
                        ui.horizontal_top(|ui| {
                            // The keys in a left-aligned column of their own, one alternative per line.
                            ui.allocate_ui_with_layout(Vec2::new(180.0, 0.0), egui::Layout::top_down(egui::Align::Min), |ui| {
                                ui.set_width(180.0);
                                ui.add(egui::Label::new(RichText::new(&keys).size(t.label).color(t.ink_strong)).extend());
                            });
                            ui.add(egui::Label::new(RichText::new(what).size(t.label).color(t.ink)).wrap());
                        });
                    }
                    ui.add_space(8.0);
                }
                note(ui, tl!("A letter on a message or a chat works while no text field has the keyboard."));
            });
        },
        |ui: &mut Ui| {
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                close = button(ui, tl!("Close"), Kind::Primary, true).clicked();
            });
        },
    );
    if close || dismissed {
        state.shortcuts = false;
    }
}
