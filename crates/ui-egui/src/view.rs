//! The screens: the window's header and footer, the sign-in and unlock sheets, the inbox with the open chat, and
//! the encryption sheets (recovery key, entering it, verifying a device). Each turns what the user does into
//! [`Command`]s; nothing here talks to a server.

use egui::{Align, Color32, Layout, Margin, RichText, ScrollArea, Sense, Stroke, Ui, Vec2};
use pingcraft_core::app::{Command, SignInProblem};
use pingcraft_core::encryption::{CancelReason, RecoveryKey, RecoveryStatus, SasSymbol, Verification};
use pingcraft_core::{Chat, ConnectionState, Filter, MessageBody};
use zeroize::Zeroizing;

use crate::commands::AppCommand;
use crate::i18n::{fmt, trn};
use crate::state::{NetworkEntry, Screen, State, Tab};
use crate::theme::Tokens;
use crate::time::short_time;
use crate::tl;
use crate::widgets::{Kind, avatar, button, field, hud, mark, network_name, note, problem, unread};
use craft_ui::buttons::ToggleButton;
use craft_ui::choice::{Checkbox, Segmented};
use craft_ui::contract::{Bind, Entry, Props as _, Show as _};
use craft_ui::display::Shade;

/// The commands the screens collected in one frame.
pub type Out = Vec<Command>;

pub fn header(ui: &mut Ui, state: &mut State) {
    let t = Tokens::get(ui.ctx());
    ui.horizontal_centered(|ui| {
        ui.add_space(16.0);
        mark(ui, 24.0);
        ui.label(RichText::new("Ping").size(t.title).strong().color(t.ink_strong));
        ui.add_space(-ui.spacing().item_spacing.x);
        ui.label(RichText::new("Craft").size(t.title).strong().color(t.accent_ink));
        if state.screen == Screen::Inbox {
            ui.add_space(24.0);
            for (label, tab, command) in [
                (tl!("Inbox"), Tab::Inbox, AppCommand::Inbox),
                (tl!("Accounts"), Tab::Accounts, AppCommand::Accounts),
                (tl!("Settings"), Tab::Settings, AppCommand::Settings),
            ] {
                if nav_cell(ui, label, state.tab == tab, true) && state.tab != tab {
                    state.requested.push(command);
                }
            }
        }
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            ui.add_space(16.0);
            let (word, dot) = status(state, &t);
            ui.label(RichText::new(word).size(t.body).color(t.ink));
            let (rect, _) = ui.allocate_exact_size(Vec2::splat(8.0), Sense::hover());
            ui.painter().circle_filled(rect.center(), 4.0, dot);
            // On every tab: reconnect now, and ask the bridges again.
            if state.screen == Screen::Inbox {
                ui.add_space(12.0);
                if button(ui, tl!("Refresh"), Kind::Secondary, true).clicked() {
                    state.requested.push(AppCommand::Refresh);
                }
            }
        });
    });
}

/// One of the header's tabs: a craft-ui toggle button, on while its screen shows. Its accessible name is the label,
/// and it says whether it is on. Whether it was clicked.
fn nav_cell(ui: &mut Ui, label: &str, on: bool, enabled: bool) -> bool {
    let shown = ToggleButton::new(label.to_owned(), Bind::given(on)).enabled(enabled).show(ui);
    craft_ui::contract::clicked(&shown.response)
}

/// Shows the ACCOUNTS tab, and asks the bridges what they offer and which accounts the user has.
pub fn open_accounts(state: &mut State, out: &mut Out) {
    state.tab = Tab::Accounts;
    for id in crate::accounts::NETWORKS {
        state.accounts.networks.entry(pingcraft_core::Network::from_id(id)).or_insert(NetworkEntry::Loading);
    }
    out.push(Command::LoadNetworks);
}

/// The word and the dot colour for the header's status cell.
fn status(state: &State, t: &Tokens) -> (String, Color32) {
    match (&state.screen, &state.connection) {
        (Screen::Locked { .. }, _) => (tl!("Locked").to_owned(), t.muted),
        (Screen::AlreadyRunning, _) => (tl!("Already open").to_owned(), t.muted),
        (Screen::SignIn | Screen::Starting, _) => (tl!("Not signed in").to_owned(), t.muted),
        (Screen::Inbox, ConnectionState::Online) => (tl!("Connected").to_owned(), t.good),
        (Screen::Inbox, ConnectionState::Connecting) => (tl!("Connecting…").to_owned(), t.warn),
        (Screen::Inbox, ConnectionState::Offline) => (tl!("Offline").to_owned(), t.bad),
        (Screen::Inbox, ConnectionState::Stopped) => (tl!("Stopped").to_owned(), t.muted),
        (Screen::Inbox, ConnectionState::Error(_)) => (tl!("Not connected").to_owned(), t.bad),
    }
}

pub fn footer(ui: &mut Ui, state: &State) {
    let t = Tokens::get(ui.ctx());
    ui.horizontal_centered(|ui| {
        ui.add_space(20.0);
        let who = state.user.clone().unwrap_or_else(|| tl!("Not signed in").to_owned());
        // Matrix IDs are shown as typed, never in capitals.
        ui.label(RichText::new(format!("PINGCRAFT {} · {who}", env!("CARGO_PKG_VERSION"))).size(t.caption).color(t.muted));
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            ui.add_space(20.0);
            let right = match state.screen {
                Screen::Inbox if state.tab == Tab::Accounts => trn(state.accounts.count() as u64, "{n} account", "{n} accounts"),
                Screen::Inbox => trn(state.inbox.len() as u64, "{n} chat", "{n} chats"),
                Screen::Locked { .. } => tl!("Locked").to_owned(),
                _ => tl!("Your server, your messages").to_owned(),
            };
            ui.label(RichText::new(right).size(t.label).color(t.muted));
        });
    });
}

// -----------------------------------------------------------------------------------------------------------------
// Signing in and unlocking

pub fn sign_in(ctx: &egui::Context, state: &mut State, out: &mut Out) {
    let form = &mut state.sign_in;
    let ready = !form.server.trim().is_empty() && !form.username.trim().is_empty() && !form.password.is_empty() && !form.busy;
    let submit = std::cell::Cell::new(false);
    let busy = form.busy;
    crate::widgets::sheet(
        ctx,
        "sign-in",
        520.0,
        (tl!("Sign in"), tl!("To your PingCraft server")),
        |ui| {
            field(ui, tl!("Server address"), &mut form.server, false, "example.org");
            note(
                ui,
                tl!(
                    "The server you run, or the one your admin runs for you. PingCraft talks only to this server, and your messages are kept there, not with us or anyone else."
                ),
            );
            field(ui, tl!("Username"), &mut form.username, false, "");
            let password = field(ui, tl!("Password"), &mut form.password, true, "");
            if password.submitted {
                submit.set(true);
            }
            if let Some(p) = &form.problem {
                problem(ui, &sign_in_problem(p));
            }
        },
        |ui| {
            note(ui, tl!("Forgot your password? Ask your server's admin."));
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                let label = if busy { tl!("Signing in…") } else { tl!("Sign in") };
                if button(ui, label, Kind::Primary, ready).clicked() {
                    submit.set(true);
                }
            });
        },
    );
    if submit.get() && ready {
        let form = &mut state.sign_in;
        out.push(Command::SignIn {
            server: form.server.trim().to_owned(),
            username: form.username.trim().to_owned(),
            password: std::mem::take(&mut form.password),
        });
    }
}

fn sign_in_problem(p: &SignInProblem) -> String {
    match p {
        SignInProblem::ServerNotFound => tl!("No PingCraft server answered at that address. Check it, or ask your admin.").to_owned(),
        SignInProblem::Unreachable => tl!("Could not reach the server. Check your internet connection and the address, then try again.").to_owned(),
        SignInProblem::WrongPassword => tl!("The server did not accept that username and password.").to_owned(),
        SignInProblem::Secrets => tl!("PingCraft could not keep your sign-in safely on this computer.").to_owned(),
        SignInProblem::Other(why) => fmt(tl!("Signing in did not work: {why}"), &[("why", why)]),
    }
}

pub fn unlock(ctx: &egui::Context, state: &mut State, first: bool, out: &mut Out) {
    if state.unlock.confirm_forget {
        return confirm_forget(ctx, state, out);
    }
    let form = &mut state.unlock;
    let same = !first || *form.passphrase == *form.again;
    let ready = !form.passphrase.is_empty() && same;
    let submit = std::cell::Cell::new(false);
    let mut forget = false;
    let (title, caption) = if first {
        (tl!("Choose a passphrase"), tl!("No keychain on this computer"))
    } else {
        (tl!("Unlock PingCraft"), tl!("No keychain on this computer"))
    };
    crate::widgets::sheet(
        ctx,
        "unlock",
        520.0,
        (title, caption),
        |ui| {
            if first {
                note(
                    ui,
                    tl!(
                        "This computer has no keychain, so PingCraft locks what it keeps here (your sign-in and your messages) with a passphrase you choose. You type it each time PingCraft starts."
                    ),
                );
            } else {
                note(
                    ui,
                    tl!(
                        "Type your passphrase to open the messages kept on this computer. There is no keychain here, so PingCraft locks them with your passphrase instead."
                    ),
                );
            }
            let response = field(ui, tl!("Passphrase"), &mut form.passphrase, !form.show, "");
            if first {
                field(ui, tl!("The same passphrase again"), &mut form.again, !form.show, "");
                if !same && !form.again.is_empty() {
                    problem(ui, tl!("The two passphrases are not the same."));
                }
            } else if response.submitted {
                submit.set(true);
            }
            let show = if form.show { tl!("Hide") } else { tl!("Show") };
            if button(ui, show, Kind::Secondary, true).clicked() {
                form.show = !form.show;
            }
            if form.wrong {
                problem(ui, tl!("That passphrase does not unlock PingCraft."));
            }
            if !first {
                note(
                    ui,
                    tl!(
                        "Forgot it? Sign out, then sign in again with your password and recovery key. What's kept on this computer is cleared and comes back from your server."
                    ),
                );
            }
        },
        |ui| {
            if !first {
                forget = button(ui, tl!("Sign out"), Kind::Secondary, true).clicked();
            }
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                let label = if first { tl!("Continue") } else { tl!("Unlock") };
                if button(ui, label, Kind::Primary, ready).clicked() {
                    submit.set(true);
                }
            });
        },
    );
    if forget {
        state.unlock.confirm_forget = true;
    } else if submit.get() && ready {
        let passphrase = std::mem::take(&mut state.unlock.passphrase);
        state.unlock.again = Zeroizing::default();
        state.unlock.wrong = false;
        out.push(Command::Unlock { passphrase });
    }
}

/// Another PingCraft has this computer's data open. Two at once could lose the keys to the messages kept here, so
/// this one stops before touching anything, and says so.
pub fn already_running(ctx: &egui::Context) {
    crate::widgets::sheet(
        ctx,
        "already-running",
        520.0,
        (tl!("PingCraft is already open"), tl!("On this computer")),
        |ui| {
            ui.label(RichText::new(tl!("Another PingCraft window is using your messages on this computer.")).size(Tokens::get(ui.ctx()).body));
            note(
                ui,
                tl!(
                    "Only one can use them at a time, so that neither overwrites what the other keeps. Switch to the PingCraft that is already open, or close it and start PingCraft again."
                ),
            );
        },
        |_| {},
    );
}

/// Signing out without the passphrase clears everything kept on this computer, so it is asked twice.
fn confirm_forget(ctx: &egui::Context, state: &mut State, out: &mut Out) {
    let mut cancel = false;
    let mut clear = false;
    let dismissed = crate::widgets::sheet(
        ctx,
        "unlock",
        520.0,
        (tl!("Sign out on this computer?"), tl!("No keychain on this computer")),
        |ui| {
            ui.label(
                RichText::new(tl!("Without the passphrase, PingCraft can only clear everything it keeps on this computer."))
                    .size(Tokens::get(ui.ctx()).body),
            );
            note(
                ui,
                tl!(
                    "Your messages stay on your server. When you sign in again, encrypted ones come back only with your recovery key, or from another device where you're signed in. If this is your only device and you don't have your recovery key, your encrypted history is lost."
                ),
            );
        },
        |ui| {
            cancel = button(ui, tl!("Cancel"), Kind::Secondary, true).clicked();
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                clear = button(ui, tl!("Clear and sign out"), Kind::Primary, true).clicked();
            });
        },
    );
    cancel |= dismissed;
    if cancel {
        state.unlock.confirm_forget = false;
    } else if clear {
        state.unlock.confirm_forget = false;
        out.push(Command::SignOut);
    }
}

// -----------------------------------------------------------------------------------------------------------------
// The inbox

pub fn inbox(ui: &mut Ui, state: &mut State, out: &mut Out) {
    let t = Tokens::get(ui.ctx());
    egui::Panel::left("inbox").exact_size(380.0).resizable(false).frame(egui::Frame::new().fill(t.bg)).show(ui, |ui| {
        inbox_list(ui, state, out);
    });
    let mut leave = false;
    // The chat is the window's content, on its background; the inbox list beside it is a panel (craft-ui's surfaces).
    egui::CentralPanel::default().frame(egui::Frame::new().fill(t.sunken)).show(ui, |ui| match state.open.as_mut() {
        Some(open) => {
            let chat = state.inbox.get(&open.id).cloned();
            let network = chat.as_ref().and_then(|c| state.network_alerts.get(&c.network).copied()).unwrap_or_default();
            leave = crate::chat::chat_view(ui, open, chat.as_ref(), network, out);
        }
        None => empty_chat(ui, state, out),
    });
    if leave {
        // The chat's menu already sent CloseChat and MarkUnread.
        out.extend(state.leaving());
        state.open = None;
    }
    forward_sheet(ui.ctx(), state, out);
}

/// Opens the next (`forward`) or previous chat in the inbox's order, with its filter and search, wrapping at the
/// ends; `unread` skips the read ones. With no chat open, the first or the last. Opening marks it read, as a click
/// does.
pub fn step_chat(state: &mut State, forward: bool, unread: bool, out: &mut Out) {
    let order: Vec<(pingcraft_core::ChatId, bool)> =
        state.inbox.visible(state.filter, &state.search).map(|c| (c.id.clone(), c.is_unread())).collect();
    let n = order.len();
    if n == 0 {
        return;
    }
    let at = state.open.as_ref().and_then(|o| order.iter().position(|(id, _)| *id == o.id));
    let next = (1..=n).find_map(|step| {
        let i = match (at, forward) {
            (Some(at), true) => (at + step) % n,
            (Some(at), false) => (at + n - step % n) % n,
            (None, true) => step - 1,
            (None, false) => n - step,
        };
        let (id, is_unread) = &order[i];
        (!unread || *is_unread).then(|| id.clone())
    });
    if let Some(chat) = next.filter(|c| state.open.as_ref().is_none_or(|o| o.id != *c)) {
        open_chat_from_elsewhere(state, chat, out);
    }
}

/// Opens a chat from outside the inbox list (a notification was clicked), as clicking its row would.
pub fn open_chat_from_elsewhere(state: &mut State, chat: pingcraft_core::ChatId, out: &mut Out) {
    state.tab = Tab::Inbox;
    if state.open.as_ref().is_some_and(|o| o.id == chat) {
        return;
    }
    out.extend(state.leaving());
    state.open_chat(chat.clone());
    out.push(Command::OpenChat(chat));
}

/// Forwarding messages from the open chat: search, pick a chat, FORWARD.
fn forward_sheet(ctx: &egui::Context, state: &mut State, out: &mut Out) {
    let Some(open) = state.open.as_mut() else { return };
    let Some(forwarding) = open.forwarding.as_mut() else { return };
    let from = open.id.clone();
    let count = forwarding.messages.len();
    let title = match count {
        1 => tl!("Forward a message").to_owned(),
        n => fmt(tl!("Forward {n} messages"), &[("n", &n.to_string())]),
    };
    // Archived chats too: forwarding to one is no reason to look in the archive first.
    let chats: Vec<Chat> = state
        .inbox
        .visible(Filter::All, &forwarding.search)
        .chain(state.inbox.visible(Filter::Archived, &forwarding.search))
        .filter(|c| c.id != from)
        .take(50)
        .cloned()
        .collect();
    let (mut close, mut send) = (false, false);
    let chosen = forwarding.to.is_some();
    let dismissed = crate::widgets::sheet(
        ctx,
        "forward",
        600.0,
        (&title, tl!("To one of your chats")),
        |ui| {
            let search = ui.add(egui::TextEdit::singleline(&mut forwarding.search).hint_text(tl!("Search chats")).desired_width(f32::INFINITY));
            search.widget_info(|| egui::WidgetInfo::labeled(egui::Role::TextInput, true, tl!("Search chats")));
            ScrollArea::vertical().max_height(260.0).show(ui, |ui| {
                for chat in &chats {
                    let on = forwarding.to.as_ref() == Some(&chat.id);
                    let label = fmt(tl!("{chat}, on {network}"), &[("chat", &chat.name), ("network", &network_name(&chat.network))]);
                    let response = ui.add(egui::RadioButton::new(on, &chat.name));
                    response.widget_info(|| egui::WidgetInfo::selected(egui::Role::RadioButton, true, on, &label));
                    if response.clicked() {
                        forwarding.to = Some(chat.id.clone());
                    }
                }
            });
            note(
                ui,
                tl!("They are sent as new messages from you, on that chat's network. They don't say “forwarded”: the bridges don't carry that yet."),
            );
        },
        |ui| {
            close = button(ui, tl!("Cancel"), Kind::Secondary, true).clicked();
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                send = button(ui, tl!("Forward"), Kind::Primary, chosen).clicked();
            });
        },
    );
    close |= dismissed;
    if send && let Some(to) = forwarding.to.clone() {
        out.push(Command::Forward { from, messages: forwarding.messages.clone(), to });
        open.selected = None;
    }
    if send || close {
        open.forwarding = None;
    }
}

fn inbox_list(ui: &mut Ui, state: &mut State, out: &mut Out) {
    let t = Tokens::get(ui.ctx());
    egui::Frame::new().inner_margin(Margin { left: 16, right: 16, top: 16, bottom: 8 }).show(ui, |ui| {
        ui.horizontal(|ui| {
            // craft-ui's segmented control takes words only: the counts are on the line under it and on each row.
            let entries =
                [Entry::new(Filter::All, tl!("All")), Entry::new(Filter::Unread, tl!("Unread")), Entry::new(Filter::Archived, tl!("Archived"))];
            Segmented::new(tl!("Show"), Bind::bound(&mut state.filter), &entries).show(ui);
        });
        ui.add_space(8.0);
        ui.horizontal(|ui| {
            let search = egui::TextEdit::singleline(&mut state.search)
                .hint_text(tl!("Search chats"))
                .align(egui::Align2::LEFT_CENTER)
                .desired_width(f32::INFINITY);
            let search = ui.add(search);
            search.widget_info(|| egui::WidgetInfo::labeled(egui::Role::TextInput, true, tl!("Search chats")));
            if std::mem::take(&mut state.focus_search) {
                search.request_focus();
            }
        });
        ui.add_space(8.0);
        let line = match state.filter {
            Filter::Archived => format!("{} · {}", tl!("Archive"), trn(state.inbox.archived() as u64, "{n} chat", "{n} chats")),
            Filter::All | Filter::Unread => format!(
                "{} · {} · {}",
                tl!("Inbox"),
                trn(state.inbox.in_inbox() as u64, "{n} chat", "{n} chats"),
                trn(state.inbox.unread_chats() as u64, "{n} unread", "{n} unread")
            ),
        };
        hud(ui, &line, Shade::Muted);
        if state.recovery == RecoveryStatus::NeedsKey {
            needs_key(ui, state, out);
        }
    });
    ui.painter().hline(ui.max_rect().x_range(), ui.min_rect().bottom(), t.hairline());

    let visible: Vec<Chat> = state.inbox.visible(state.filter, &state.search).cloned().collect();
    ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
        ui.spacing_mut().item_spacing.y = 0.0;
        if visible.is_empty() {
            egui::Frame::new().inner_margin(Margin::same(16)).show(ui, |ui| {
                let text = if !state.inbox_loaded {
                    tl!("Loading your chats…")
                } else if state.filter == Filter::Archived && state.search.trim().is_empty() {
                    tl!("No archived chats. An archived chat comes back to the inbox when a new message arrives, unless it is muted.")
                } else if state.inbox.is_empty() {
                    tl!("No chats yet. Chats from the networks you connect, and your Matrix chats, show up here.")
                } else {
                    tl!("No chat matches.")
                };
                note(ui, text);
            });
        }
        for chat in &visible {
            let selected = state.open.as_ref().is_some_and(|o| o.id == chat.id);
            let accent = state.alerts(chat).accent;
            let (row, more) = chat_row(ui, chat, accent, selected);
            if row.clicked() && !selected {
                out.extend(state.leaving());
                state.open_chat(chat.id.clone());
                out.push(Command::OpenChat(chat.id.clone()));
            }
            let mut rows = Vec::new();
            row_menu(ui, chat, &row, more.as_ref(), &mut rows);
            row_keys(ui, chat, &row, &mut rows);
            for action in rows {
                // Marking the open chat unread, or archiving it, leaves it, as its own menu does.
                if selected && matches!(action, Command::MarkUnread(_) | Command::Archive { archive: true, .. }) {
                    out.extend(state.leaving());
                    out.push(Command::CloseChat);
                    state.open = None;
                }
                out.push(action);
            }
        }
    });
}

/// The notice for a device that cannot read the account's encrypted history yet.
fn needs_key(ui: &mut Ui, state: &mut State, out: &mut Out) {
    let t = Tokens::get(ui.ctx());
    ui.add_space(8.0);
    egui::Frame::new().corner_radius(t.radius_surface).fill(t.sunken).stroke(t.hairline()).inner_margin(Margin::same(12)).show(ui, |ui| {
        ui.label(RichText::new(tl!("This device can't read your earlier encrypted messages yet.")).size(t.body));
        note(ui, tl!("Type your recovery key, or verify this device from another one where you're signed in."));
        ui.horizontal(|ui| {
            if button(ui, tl!("Enter recovery key"), Kind::Secondary, true).clicked() {
                state.recovery_forms.entering = true;
                state.recovery_forms.wrong = false;
            }
            if button(ui, tl!("Verify this device"), Kind::Secondary, state.verification.is_none()).clicked() {
                out.push(Command::VerifyThisDevice);
            }
        });
    });
}

/// What a message shows as in one line.
pub(crate) fn preview_text(body: &MessageBody) -> String {
    match body {
        MessageBody::Text(text) => text.lines().next().unwrap_or_default().to_owned(),
        MessageBody::WaitingForKey => tl!("Waiting for the key to this message").to_owned(),
        MessageBody::Deleted => unsupported("deleted"),
        MessageBody::Loading => String::new(),
        MessageBody::Unsupported(kind) => unsupported(kind),
    }
}

pub(crate) fn unsupported(kind: &str) -> String {
    match kind {
        "image" => tl!("An image").to_owned(),
        "file" => tl!("A file").to_owned(),
        "audio" => tl!("A voice or audio message").to_owned(),
        "video" => tl!("A video").to_owned(),
        "location" => tl!("A location").to_owned(),
        "sticker" => tl!("A sticker").to_owned(),
        "poll" => tl!("A poll").to_owned(),
        "deleted" => tl!("This message was deleted").to_owned(),
        _ => tl!("A message PingCraft can't show yet").to_owned(),
    }
}

/// One chat in the list. Its accessible name says the chat, its network, the unread count and the last message.
/// The commands of a chat row's menu and keys, by what they do (Jonas, 2026-12-06): pin, mark read or unread,
/// archive, mute or unmute.
fn row_command(chat: &Chat, what: RowAction) -> Command {
    let id = chat.id.clone();
    match what {
        RowAction::Pin => Command::PinChat { chat: id, pin: !chat.pinned },
        RowAction::ReadOrUnread if chat.unread > 0 || chat.marked_unread => Command::MarkRead(id),
        RowAction::ReadOrUnread => Command::MarkUnread(id),
        RowAction::Archive => Command::Archive { chat: id, archive: !chat.is_archived() },
        RowAction::MuteOrUnmute if chat.muted.is_some() => Command::Mute { chat: id, mute: None },
        RowAction::MuteOrUnmute => Command::Mute { chat: id, mute: Some(pingcraft_core::Mute::UntilUnmuted) },
        RowAction::MuteFor(hours) => Command::Mute { chat: id, mute: Some(pingcraft_core::Mute::Until(crate::time::hours_from_now(hours))) },
    }
}

#[derive(Clone, Copy)]
enum RowAction {
    Pin,
    ReadOrUnread,
    Archive,
    MuteOrUnmute,
    MuteFor(i64),
}

/// A chat row's menu, craft-ui's `Menu`: from a right-click or the Menu key on the row, or its "…" button while it
/// is hovered. Each row's `&` letter is also the key the row takes (`row_keys`).
fn row_menu(ui: &mut Ui, chat: &Chat, row: &egui::Response, more: Option<&egui::Response>, out: &mut Vec<Command>) {
    use craft_ui::contract::{ShowContainer as _, Trigger};
    use craft_ui::menu::{Menu, MenuItem};
    let menu_id = egui::Id::unique("pingcraft-chat-row-menu").with(&chat.id.0);
    let mut menu = Menu::new(fmt(tl!("Chat actions: {chat}"), &[("chat", &chat.name)])).opened_by(row, Trigger::Context);
    if let Some(more) = more {
        menu = menu.opened_by(more, Trigger::Click);
    }
    ui.data_mut(|d| d.insert_temp(menu_id, false));
    menu.show(ui, |ui, _| {
        ui.data_mut(|d| d.insert_temp(menu_id, true));
        let item = |ui: &mut Ui, label: &str| MenuItem::new(label.to_owned()).shortcut(mnemonic(label)).show(ui).ran;
        if item(ui, if chat.pinned { tl!("Un&pin from the top of the inbox") } else { tl!("&Pin to the top of the inbox") }) {
            out.push(row_command(chat, RowAction::Pin));
        }
        let read = if chat.unread > 0 || chat.marked_unread { tl!("Mark as read (&U)") } else { tl!("Mark as &unread") };
        if item(ui, read) {
            out.push(row_command(chat, RowAction::ReadOrUnread));
        }
        if item(ui, if chat.is_archived() { tl!("Move back to the inbox (&A)") } else { tl!("&Archive") }) {
            out.push(row_command(chat, RowAction::Archive));
        }
        if chat.muted.is_some() {
            if item(ui, tl!("Turn notifications back on (&M)")) {
                out.push(row_command(chat, RowAction::MuteOrUnmute));
            }
        } else {
            for (label, hours) in [(tl!("Mute for an hour"), 1), (tl!("Mute for a day"), 24), (tl!("Mute for a week"), 24 * 7)] {
                if MenuItem::new(label.to_owned()).show(ui).ran {
                    out.push(row_command(chat, RowAction::MuteFor(hours)));
                }
            }
            if item(ui, tl!("&Mute until you turn it back on")) {
                out.push(row_command(chat, RowAction::MuteOrUnmute));
            }
        }
    });
}

/// The letter a `&` marks in a menu label, in capitals, for the row's shortcut column.
fn mnemonic(label: &str) -> String {
    label.split('&').nth(1).and_then(|rest| rest.chars().next()).map(|c| c.to_uppercase().to_string()).unwrap_or_default()
}

/// A chat row's keys: on the row with the keyboard, or on the hovered row while nothing has the keyboard. P pins or
/// unpins it, U marks it read or unread, A archives it or moves it back, M mutes it until turned back on or unmutes
/// it. Enter opens it and the Menu key its menu (craft-ui's own).
fn row_keys(ui: &mut Ui, chat: &Chat, row: &egui::Response, out: &mut Vec<Command>) {
    let menu_open = ui.data(|d| d.get_temp::<bool>(egui::Id::unique("pingcraft-chat-row-menu").with(&chat.id.0)).unwrap_or(false));
    let nothing_focused = ui.ctx().memory(|m| m.focused()).is_none();
    if menu_open || !(row.has_focus() || (row.contains_pointer() && nothing_focused)) {
        return;
    }
    let key = |key: egui::Key| ui.input_mut(|i| i.consume_key(egui::Modifiers::NONE, key));
    for (k, what) in [
        (egui::Key::P, RowAction::Pin),
        (egui::Key::U, RowAction::ReadOrUnread),
        (egui::Key::A, RowAction::Archive),
        (egui::Key::M, RowAction::MuteOrUnmute),
    ] {
        if key(k) {
            out.push(row_command(chat, what));
        }
    }
}

/// One chat in the inbox, and its "…" button while the row is hovered (in place of the time).
fn chat_row(ui: &mut Ui, chat: &Chat, accent: Option<pingcraft_core::Accent>, selected: bool) -> (egui::Response, Option<egui::Response>) {
    let t = Tokens::get(ui.ctx());
    let width = ui.available_width();
    let (rect, response) = ui.allocate_exact_size(Vec2::new(width, 64.0), Sense::click());
    // The "…" button shows while the row is hovered, and stays while its menu is open.
    let menu_open = ui.data(|d| d.get_temp::<bool>(egui::Id::unique("pingcraft-chat-row-menu").with(&chat.id.0)).unwrap_or(false));
    let hovered = response.contains_pointer() || menu_open;
    let mut more = None;
    let draft = chat.draft.as_deref().filter(|d| !selected && !d.is_empty());
    let preview = match draft {
        Some(d) => Some(fmt(tl!("Draft: {text}"), &[("text", d.lines().next().unwrap_or_default())])),
        None => chat.last_message.as_ref().map(|m| {
            let who = if m.own { tl!("You").to_owned() } else { m.sender.clone() };
            format!("{who}: {}", preview_text(&m.body))
        }),
    };
    let mut name = fmt(tl!("{chat}, on {network}"), &[("chat", &chat.name), ("network", &network_name(&chat.network))]);
    if chat.pinned {
        name.push_str(", ");
        name.push_str(tl!("pinned"));
    }
    if chat.muted.is_some() {
        name.push_str(", ");
        name.push_str(tl!("muted"));
    }
    if chat.unread > 0 {
        name.push_str(", ");
        name.push_str(&trn(u64::from(chat.unread), "{n} unread", "{n} unread"));
    } else if chat.marked_unread {
        name.push_str(", ");
        name.push_str(tl!("marked unread"));
    }
    if let Some(p) = &preview {
        name.push_str(". ");
        name.push_str(p);
    }
    response.widget_info(|| {
        let mut info = egui::WidgetInfo::labeled(egui::Role::Button, true, &name);
        info.selected = Some(selected);
        info
    });
    if selected {
        ui.painter().rect_filled(rect, 0.0, t.sunken);
        ui.painter().vline(rect.left() + 1.0, rect.y_range(), Stroke::new(2.0, t.accent_ink));
    } else if response.hovered() {
        // An edge-to-edge row with a rule under it: square, as a list's rows are (the corner rule).
        ui.painter().rect_filled(rect, 0.0, t.sunken);
    }
    ui.painter().hline(rect.x_range(), rect.bottom() - 0.5, t.hairline());
    let mut child = ui.new_child(egui::UiBuilder::new().max_rect(rect.shrink2(Vec2::new(16.0, 10.0))).layout(Layout::left_to_right(Align::Center)));
    // The theme's tall interact height is for buttons and fields; here each line is only as tall as its text.
    child.spacing_mut().interact_size.y = 0.0;
    child.spacing_mut().item_spacing.y = 4.0;
    // The row's text is not selectable, so a click anywhere on the row opens the chat.
    child.style_mut().interaction.selectable_labels = false;
    avatar(&mut child, &chat.name, 36.0);
    child.add_space(4.0);
    let two_lines = preview.is_some() || chat.is_unread();
    child.vertical(|ui| {
        let strong = chat.is_unread();
        // One or two lines of equal height, each centred: the network tag and the unread badge are craft-ui badges,
        // taller than a line of text, so each line is given its height rather than taking the text's.
        ui.spacing_mut().item_spacing.y = 0.0;
        let line = if two_lines { ui.available_height() / 2.0 } else { ui.available_height() };
        let line_size = Vec2::new(ui.available_width(), line);
        // Time and network tag first, from the right, so a long name truncates instead of pushing them down.
        ui.allocate_ui_with_layout(line_size, Layout::left_to_right(Align::Center), |ui| {
            // A nested row (the network tag's) starts as tall as this and centres in it.
            ui.spacing_mut().interact_size.y = line;
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                let when = chat.last_message.as_ref().map(|m| short_time(m.at)).unwrap_or_default();
                // The time has a column of its own, as wide as its widest form, so the tags line up whether a chat
                // shows a time or not.
                let font = egui::FontId::proportional(t.label);
                let column = ui.fonts_mut(|f| f.layout_no_wrap("00 Mmm".to_owned(), font, t.ink).size().x);
                ui.allocate_ui_with_layout(Vec2::new(column, line), Layout::right_to_left(Align::Center), |ui| {
                    ui.set_min_width(column);
                    if hovered {
                        let label = fmt(tl!("Chat actions: {chat}"), &[("chat", &chat.name)]);
                        more = Some(crate::widgets::menu_button(ui, crate::widgets::icon::MORE, &label).response);
                    } else {
                        ui.label(RichText::new(when).size(t.label).color(if strong { t.ink } else { t.muted }));
                    }
                });
                crate::widgets::network_tag_in(ui, &chat.network, accent);
                if chat.muted.is_some() {
                    crate::widgets::mark_icon(ui, crate::widgets::icon::MUTED, tl!("Muted"));
                }
                if chat.pinned {
                    crate::widgets::mark_icon(ui, crate::widgets::icon::PINNED, tl!("Pinned"));
                }
                ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
                    ui.add(
                        egui::Label::new(crate::emoji::text(
                            &chat.name,
                            t.body,
                            if strong { t.ink_strong } else { t.ink },
                            chat.network.emoji_presentation(),
                        ))
                        .truncate(),
                    );
                });
            });
        });
        if !two_lines {
            return;
        }
        ui.allocate_ui_with_layout(line_size, Layout::left_to_right(Align::Center), |ui| {
            // A nested row (the network tag's) starts as tall as this and centres in it.
            ui.spacing_mut().interact_size.y = line;
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if chat.unread > 0 {
                    unread(ui, chat.unread, chat.muted.is_some());
                } else if chat.marked_unread {
                    crate::widgets::marked_unread(ui);
                }
                ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
                    let text = preview.clone().unwrap_or_default();
                    ui.add(
                        egui::Label::new(crate::emoji::text(&text, t.label, if strong { t.ink } else { t.muted }, chat.network.emoji_presentation()))
                            .truncate(),
                    );
                });
            });
        });
    });
    (response, more)
}

fn empty_chat(ui: &mut Ui, state: &mut State, out: &mut Out) {
    let t = Tokens::get(ui.ctx());
    ui.add_space(ui.available_height() / 3.0);
    ui.vertical_centered(|ui| {
        if state.inbox_loaded && state.inbox.is_empty() {
            ui.label(RichText::new(tl!("Your chats, one inbox.")).size(t.heading).strong().color(t.ink_strong));
            ui.add_space(8.0);
            note(ui, tl!("Networks are connected through bridges, small programs on your server. Connect one, and its chats show up here."));
            ui.add_space(8.0);
            if button(ui, tl!("Connect a network"), Kind::Primary, true).clicked() {
                open_accounts(state, out);
            }
        } else {
            note(ui, tl!("Choose a chat on the left."));
        }
    });
}

// -----------------------------------------------------------------------------------------------------------------
// Encryption sheets

/// The new recovery key, shown once after the first sign-in.
pub fn recovery_key(ctx: &egui::Context, state: &mut State, out: &mut Out) {
    let Some(key) = state.recovery_forms.new_key.clone() else { return };
    let user = state.user.clone().unwrap_or_default();
    let first = if state.recovery_forms.replacing { tl!("New recovery key") } else { tl!("First sign-in") };
    let caption = format!("{first} · {user}");
    let ticked = std::cell::Cell::new(state.recovery_forms.saved_ticked);
    let copied = std::cell::Cell::new(state.recovery_forms.copied);
    let mut done = false;
    crate::widgets::sheet(
        ctx,
        "recovery-key",
        640.0,
        (tl!("Save your recovery key"), &caption),
        |ui| {
            let t = Tokens::get(ui.ctx());
            ui.label(RichText::new(tl!("Your messages are encrypted. This key unlocks them on a new device: PingCraft keeps a backup of your message keys on your server, locked with it.")).size(t.body));
            egui::Frame::new().corner_radius(t.radius_surface).fill(t.sunken).stroke(t.hairline()).inner_margin(Margin::symmetric(20, 14)).show(
                ui,
                |ui| {
                    ui.set_width(ui.available_width());
                    for row in key.groups().chunks(6) {
                        ui.label(RichText::new(row.join(" ")).size(t.heading).color(t.ink_strong));
                    }
                },
            );
            let label = if copied.get() { tl!("Copied") } else { tl!("Copy") };
            if button(ui, label, Kind::Secondary, true).clicked() {
                ui.ctx().copy_text(key.expose().to_owned());
                copied.set(true);
            }
            egui::Frame::new().corner_radius(t.radius_surface).stroke(t.hairline()).inner_margin(Margin::same(14)).show(ui, |ui| {
                ui.set_width(ui.available_width());
                hud(ui, tl!("If you lose it"), Shade::Muted);
                ui.label(RichText::new(tl!("If you lose every device you're signed in on and this key, your encrypted message history is gone for good. Nobody can get it back for you, not even your server's admin.")).size(t.body));
            });
            let mut on = ticked.get();
            Checkbox::new(Bind::bound(&mut on)).label(tl!("I've saved my recovery key somewhere safe, away from this computer.")).show(ui);
            ticked.set(on);
        },
        |ui| {
            note(ui, tl!("Keep it like a password: never send it in a chat."));
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                done = button(ui, tl!("Continue"), Kind::Primary, ticked.get()).clicked();
            });
        },
    );
    state.recovery_forms.saved_ticked = ticked.get();
    state.recovery_forms.copied = copied.get();
    if done {
        state.recovery_forms.new_key = None;
        state.recovery_forms.saved_ticked = false;
        state.recovery_forms.copied = false;
        state.recovery_forms.replacing = false;
        out.push(Command::RecoveryKeySaved);
    }
}

/// Typing the account's recovery key on this device.
pub fn enter_recovery_key(ctx: &egui::Context, state: &mut State, out: &mut Out) {
    if !state.recovery_forms.entering {
        return;
    }
    let forms = &mut state.recovery_forms;
    let mut cancel = false;
    let mut submit = false;
    let ready = !forms.typed.trim().is_empty();
    let dismissed = crate::widgets::sheet(
        ctx,
        "enter-recovery-key",
        560.0,
        (tl!("Enter your recovery key"), tl!("This device")),
        |ui| {
            note(
                ui,
                tl!(
                    "The key you saved when you first signed in: 48 letters and digits in groups of four. It lets this device read your earlier encrypted messages."
                ),
            );
            field(ui, tl!("Recovery key"), &mut forms.typed, false, "EsTc 8Jq2 …");
            if forms.wrong {
                problem(ui, tl!("That key doesn't open your key backup. Check it and try again."));
            }
        },
        |ui| {
            cancel = button(ui, tl!("Cancel"), Kind::Secondary, true).clicked();
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                submit = button(ui, tl!("Use this key"), Kind::Primary, ready).clicked();
            });
        },
    );
    cancel |= dismissed;
    if cancel {
        forms.entering = false;
        forms.typed = Zeroizing::default();
    } else if submit && ready {
        forms.wrong = false;
        out.push(Command::Recover(RecoveryKey::new(forms.typed.trim())));
    }
}

/// Verifying this device with another of the user's, by comparing symbols.
pub fn verification(ctx: &egui::Context, state: &State, out: &mut Out) {
    let Some(v) = &state.verification else { return };
    let title = tl!("Verify your other device");
    let caption = match v {
        Verification::Incoming { device } => device.clone(),
        _ => tl!("Your devices").to_owned(),
    };
    let dismissed = crate::widgets::sheet(
        ctx,
        "verify",
        720.0,
        (title, &caption),
        |ui| match v {
            Verification::Incoming { device } => {
                ui.label(fmt(
                    tl!("Your device {device} asks to be verified. Start only if you asked for it yourself, on that device."),
                    &[("device", device)],
                ));
            }
            Verification::Waiting => {
                ui.label(tl!("Waiting for your other device. Open PingCraft (or another Matrix app) there and accept."));
            }
            Verification::Compare(symbols) => {
                ui.label(tl!("Your other device is showing 7 symbols. Check that they are the same here, in the same order. If they are, the device is really yours and can read your encrypted messages."));
                symbol_tiles(ui, symbols);
                note(
                    ui,
                    tl!(
                        "If they don't match, someone may be trying to get into your account. Choose \"They don't match\": nothing is shared, and you can try again."
                    ),
                );
            }
            Verification::Confirmed => {
                ui.label(tl!("Waiting for your other device to confirm too."));
            }
            Verification::Done => {
                ui.label(tl!("Verified. Your devices trust each other, and this one can read your encrypted messages."));
            }
            Verification::Cancelled(reason) => {
                ui.label(match reason {
                    CancelReason::Mismatch => tl!("Stopped: the symbols didn't match. Nothing was shared."),
                    CancelReason::Cancelled => tl!("Stopped on one of the devices. Nothing was shared."),
                    CancelReason::TimedOut => tl!("Your other device didn't answer in time. Nothing was shared."),
                    CancelReason::Other(_) => tl!("The verification stopped. Nothing was shared."),
                });
            }
        },
        |ui| {
            let (secondary, primary) = match v {
                Verification::Incoming { .. } => {
                    (Some((tl!("Not now"), Command::CancelVerification)), Some((tl!("Start"), Command::AcceptVerification)))
                }
                Verification::Compare(_) => {
                    (Some((tl!("They don't match"), Command::SymbolsDiffer)), Some((tl!("They match"), Command::SymbolsMatch)))
                }
                Verification::Waiting | Verification::Confirmed => (Some((tl!("Cancel"), Command::CancelVerification)), None),
                Verification::Done | Verification::Cancelled(_) => (None, Some((tl!("Close"), Command::CancelVerification))),
            };
            if let Some((label, command)) = secondary
                && button(ui, label, Kind::Secondary, true).clicked()
            {
                out.push(command);
            }
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if let Some((label, command)) = primary
                    && button(ui, label, Kind::Primary, true).clicked()
                {
                    out.push(command);
                }
            });
        },
    );
    // Escape or the close action stops the verification, as Not now, Cancel and Close do.
    if dismissed {
        out.push(Command::CancelVerification);
    }
}

fn symbol_tiles(ui: &mut Ui, symbols: &[SasSymbol]) {
    let t = Tokens::get(ui.ctx());
    ui.horizontal(|ui| {
        for s in symbols {
            egui::Frame::new().corner_radius(t.radius_surface).fill(t.sunken).stroke(t.hairline()).inner_margin(Margin::symmetric(4, 10)).show(
                ui,
                |ui| {
                    ui.set_width(80.0);
                    ui.vertical_centered(|ui| {
                        ui.label(crate::emoji::symbol(&s.symbol, 34.0, egui::Color32::PLACEHOLDER));
                        // The spec's English name; translated through the catalog like any other text.
                        ui.label(RichText::new(tl!(&s.name)).size(t.label).color(t.muted));
                    });
                },
            );
        }
    });
}

/// A problem the user should know about, with a way to close it.
pub fn problem_bar(ui: &mut Ui, state: &mut State) {
    let Some(p) = state.problem.clone() else { return };
    let t = Tokens::get(ui.ctx());
    egui::Frame::new().fill(t.sunken).inner_margin(Margin::symmetric(16, 6)).show(ui, |ui| {
        ui.horizontal(|ui| {
            ui.label(RichText::new(fmt(tl!("Something went wrong: {problem}"), &[("problem", &p)])).size(t.body).color(t.bad));
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if button(ui, tl!("Close"), Kind::Secondary, true).clicked() {
                    state.problem = None;
                }
            });
        });
    });
}
