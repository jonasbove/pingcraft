//! Screenshots of the main screens, for looking at by eye: the inbox, an open chat, Accounts and each Settings page,
//! dark and light, wide and narrow. Rendered with wgpu only when `PINGCRAFT_SHOTS` names a folder to write them to;
//! otherwise it renders nothing (there is no GPU in CI). It checks nothing: the AccessKit tests do that.

use egui_kittest::Harness;
use egui_kittest::kittest::Queryable;
use pingcraft_core::app::Event;
use pingcraft_core::{ChatId, InboxChange};

use super::{Fake, chat, message};
use crate::{Appearance, PingCraftApp};

fn app(fake: &Fake, appearance: Appearance, size: egui::Vec2) -> Harness<'static, PingCraftApp> {
    let ctx = super::context();
    let mut app = PingCraftApp::new(Box::new(fake.clone()));
    app.set_prefs(crate::Prefs { look: craft_theme::AppChoice::new(None, Some(appearance.mode()), None), previews: true });
    app.prime(&ctx);
    Harness::builder().with_context(ctx).with_size(size).with_max_steps(12).wgpu().build_ui_state(super::frame, app)
}

fn chats() -> Vec<pingcraft_core::Chat> {
    let mut long =
        chat("!long", "The extremely long name of a family group chat that goes on and on", "whatsapp", 12, Some(("Mor", "Husk middag på søndag")));
    long.pinned = true;
    vec![
        chat("!book", "Book club", "telegram", 2, Some(("Lars", "The ending of chapter 8"))),
        chat("!lars", "Lars Holm", "matrix", 0, Some(("Lars", "See you at eight"))),
        long,
        chat("!work", "Work", "signal", 1, Some(("Mei", "Standup moved to 10"))),
        chat("!disc", "Gaming night", "discord", 0, None),
    ]
}

fn save(h: &mut Harness<'static, PingCraftApp>, dir: &std::path::Path, name: &str) {
    h.run();
    match h.render() {
        Ok(image) => {
            let path = dir.join(format!("{name}.png"));
            image.save(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
        }
        Err(e) => panic!("rendering {name}: {e}"),
    }
}

#[test]
fn screenshots_of_the_main_screens() {
    let Some(dir) = std::env::var_os("PINGCRAFT_SHOTS").map(std::path::PathBuf::from) else { return };
    std::fs::create_dir_all(&dir).unwrap();
    for (mode, appearance) in [("dark", Appearance::Dark), ("light", Appearance::Light)] {
        for (width, size) in [("wide", egui::vec2(1200.0, 800.0)), ("narrow", egui::vec2(800.0, 600.0))] {
            let fake = Fake::default();
            let mut h = app(&fake, appearance, size);
            fake.tell([
                Event::SignedIn { user: "@ana:example.org".into() },
                Event::Connection(pingcraft_core::ConnectionState::Online),
                Event::Recovery(pingcraft_core::encryption::RecoveryStatus::On),
                Event::Inbox(InboxChange::Reset(chats())),
            ]);
            h.run();
            let tag = format!("{mode}-{width}");
            save(&mut h, &dir, &format!("inbox-{tag}"));
            h.get_by_label_contains("Work, on Signal").click_secondary();
            h.run();
            save(&mut h, &dir, &format!("row-menu-{tag}"));
            h.key_press(egui::Key::Escape);
            h.run();
            h.get_by_label_contains("Book club, on Telegram").click();
            h.run();
            fake.tell([Event::Messages {
                chat: ChatId("!book".into()),
                messages: vec![
                    message(
                        "1",
                        "Lars",
                        false,
                        pingcraft_core::MessageBody::Text("Has everyone finished chapter 8?".into()),
                        pingcraft_core::SendState::Sent,
                    ),
                    message(
                        "2",
                        "@ana:example.org",
                        true,
                        pingcraft_core::MessageBody::Text("Yes! What an ending.".into()),
                        pingcraft_core::SendState::Sent,
                    ),
                ],
            }]);
            h.run();
            save(&mut h, &dir, &format!("chat-{tag}"));
            h.get_by_label("Accounts").click();
            h.run();
            save(&mut h, &dir, &format!("accounts-{tag}"));
            h.get_by_label("Settings").click();
            h.run();
            h.state_mut().state.shortcuts = true;
            h.run();
            save(&mut h, &dir, &format!("shortcuts-{tag}"));
            h.state_mut().state.shortcuts = false;
            h.run();
            for page in ["Appearance", "Notifications", "Emoji", "Security"] {
                h.get_by_label("Pages").get_by_label(page).click();
                h.run();
                save(&mut h, &dir, &format!("settings-{}-{tag}", page.to_lowercase()));
            }
        }
    }
}

/// The inbox, an open chat and the Appearance page in each of PingCraft's own themes, in each mode it has.
#[test]
fn screenshots_of_each_theme() {
    let Some(dir) = std::env::var_os("PINGCRAFT_SHOTS").map(|d| std::path::PathBuf::from(d).join("themes")) else { return };
    std::fs::create_dir_all(&dir).unwrap();
    for theme in crate::themes::own() {
        let modes: &[(&str, craft_theme::ModeChoice)] = match theme.variants {
            craft_theme::Variants::Both => &[("dark", craft_theme::ModeChoice::Dark), ("light", craft_theme::ModeChoice::Light)],
            craft_theme::Variants::DarkOnly => &[("dark", craft_theme::ModeChoice::Dark)],
            craft_theme::Variants::LightOnly => &[("light", craft_theme::ModeChoice::Light)],
        };
        let name = theme.id.as_str().trim_start_matches(crate::themes::PREFIX);
        for (mode_name, mode) in modes {
            let fake = Fake::default();
            let ctx = super::context();
            let mut app = PingCraftApp::new(Box::new(fake.clone()));
            let pair = craft_theme::ThemePair::same(theme.id.clone());
            app.set_prefs(crate::Prefs { look: craft_theme::AppChoice::new(Some(pair), Some(*mode), None), previews: true });
            app.prime(&ctx);
            let mut h =
                Harness::builder().with_context(ctx).with_size(egui::vec2(1200.0, 800.0)).with_max_steps(12).wgpu().build_ui_state(super::frame, app);
            fake.tell([
                Event::SignedIn { user: "@ana:example.org".into() },
                Event::Connection(pingcraft_core::ConnectionState::Online),
                Event::Recovery(pingcraft_core::encryption::RecoveryStatus::On),
                Event::Inbox(InboxChange::Reset(chats())),
            ]);
            h.run();
            let tag = if modes.len() > 1 { format!("{name}-{mode_name}") } else { name.to_owned() };
            save(&mut h, &dir, &format!("{tag}-inbox"));
            h.get_by_label_contains("Book club, on Telegram").click();
            h.run();
            fake.tell([Event::Messages {
                chat: ChatId("!book".into()),
                messages: vec![
                    message(
                        "1",
                        "Lars",
                        false,
                        pingcraft_core::MessageBody::Text("Has everyone finished chapter 8?".into()),
                        pingcraft_core::SendState::Sent,
                    ),
                    message(
                        "2",
                        "@ana:example.org",
                        true,
                        pingcraft_core::MessageBody::Text("Yes! What an ending.".into()),
                        pingcraft_core::SendState::Sent,
                    ),
                ],
            }]);
            h.run();
            save(&mut h, &dir, &format!("{tag}-chat"));
            h.get_by_label("Settings").click();
            h.run();
            save(&mut h, &dir, &format!("{tag}-appearance"));
        }
    }
}

/// One imported theme of each format (base16, VS Code, Craft JSON), imported through Settings: the Appearance page
/// after the import, and the inbox with a chat open.
#[test]
fn screenshots_of_imported_themes() {
    use egui_kittest::kittest::Queryable;
    let Some(dir) = std::env::var_os("PINGCRAFT_SHOTS").map(|d| std::path::PathBuf::from(d).join("imported")) else { return };
    std::fs::create_dir_all(&dir).unwrap();
    let files = [
        ("base16", "harbour.yaml", "scheme: \"Harbour Night\"\nbase00: \"1b1d24\"\nbase01: \"23262f\"\nbase02: \"2e323d\"\nbase03: \"4b5263\"\nbase04: \"8b93a6\"\nbase05: \"d4d8e2\"\nbase08: \"e06c75\"\nbase0A: \"e5c07b\"\nbase0B: \"98c379\"\nbase0C: \"56b6c2\"\nbase0D: \"61afef\"\n".to_owned(), "Dark"),
        ("vscode", "paper.json", r##"{ "name": "Paper Morning", "type": "light", "colors": { "editor.background": "#fbf8f1", "editor.foreground": "#2b2a27", "sideBar.background": "#f3efe4", "input.background": "#ffffff", "button.background": "#2f6fbf", "errorForeground": "#b3261e" } }"##.to_owned(), "Light"),
        ("craft", "moss.json", include_str!("../../themes/gruvbox.json").replace("craft.gruvbox", "mine.moss").replace("\"Gruvbox\"", "\"Moss\""), "Dark"),
    ];
    for (format, file, text, mode) in files {
        let path = dir.join(file);
        std::fs::write(&path, text).unwrap();
        let fake = Fake::default();
        let mut h = app(&fake, Appearance::System, egui::vec2(1200.0, 800.0));
        fake.tell([
            Event::SignedIn { user: "@ana:example.org".into() },
            Event::Connection(pingcraft_core::ConnectionState::Online),
            Event::Recovery(pingcraft_core::encryption::RecoveryStatus::On),
            Event::Inbox(InboxChange::Reset(chats())),
        ]);
        h.run();
        h.get_by_label("Settings").click();
        h.run();
        h.get_by_label(mode).click();
        h.run();
        super::type_into(&mut h, "Theme file", &path.to_string_lossy());
        h.get_by_label("Import theme").click();
        h.run();
        h.run();
        save(&mut h, &dir, &format!("{format}-appearance"));
        h.get_by_label("Inbox").click();
        h.run();
        h.get_by_label_contains("Book club, on Telegram").click();
        h.run();
        fake.tell([Event::Messages {
            chat: ChatId("!book".into()),
            messages: vec![
                message(
                    "1",
                    "Lars",
                    false,
                    pingcraft_core::MessageBody::Text("Has everyone finished chapter 8?".into()),
                    pingcraft_core::SendState::Sent,
                ),
                message(
                    "2",
                    "@ana:example.org",
                    true,
                    pingcraft_core::MessageBody::Text("Yes! What an ending.".into()),
                    pingcraft_core::SendState::Sent,
                ),
            ],
        }]);
        h.run();
        save(&mut h, &dir, &format!("{format}-chat"));
    }
}

/// A message with emoji: its menu, and its details with several read receipts, dark and narrow.
#[test]
fn screenshots_of_the_message_menu_and_details() {
    let Some(dir) = std::env::var_os("PINGCRAFT_SHOTS").map(|d| std::path::PathBuf::from(d).join("details")) else { return };
    std::fs::create_dir_all(&dir).unwrap();
    for (tag, size, system) in [
        ("narrow", egui::vec2(800.0, 600.0), false),
        ("wide", egui::vec2(1200.0, 800.0), false),
        ("wide-system-fonts", egui::vec2(1200.0, 800.0), true),
    ] {
        let fake = Fake::default();
        let mut h = app(&fake, Appearance::Dark, size);
        if system {
            // As the app installs them: installed fonts asked for characters the stack lacks.
            crate::emoji::install(&h.ctx);
        }
        fake.tell([
            Event::SignedIn { user: "@ana:example.org".into() },
            Event::Connection(pingcraft_core::ConnectionState::Online),
            Event::Recovery(pingcraft_core::encryption::RecoveryStatus::On),
            Event::Inbox(InboxChange::Reset(chats())),
        ]);
        h.run();
        h.get_by_label_contains("Book club, on Telegram").click();
        h.run();
        let mut m = message(
            "1",
            "Lars",
            false,
            pingcraft_core::MessageBody::Text("Party at mine 🎉👍🏽🇩🇰 bring snacks 🍕".into()),
            pingcraft_core::SendState::Sent,
        );
        m.can = super::messages::THEIRS;
        fake.tell([Event::Messages { chat: ChatId("!book".into()), messages: vec![m] }]);
        h.run();
        h.get_by_label("Party at mine 🎉👍🏽🇩🇰 bring snacks 🍕").hover();
        h.run();
        save(&mut h, &dir, &format!("hover-{tag}"));
        h.event(egui::Event::ModifiersChanged(egui::Modifiers::SHIFT));
        h.run();
        save(&mut h, &dir, &format!("hover-shift-{tag}"));
        h.event(egui::Event::ModifiersChanged(egui::Modifiers::SHIFT | egui::Modifiers::ALT));
        h.run();
        save(&mut h, &dir, &format!("hover-shift-alt-{tag}"));
        h.event(egui::Event::ModifiersChanged(egui::Modifiers::NONE));
        h.run();
        h.get_by_role_and_label(egui::accesskit::Role::Button, "Message actions: Lars, Party at mine 🎉👍🏽🇩🇰 bring snacks 🍕").click();
        h.run();
        save(&mut h, &dir, &format!("menu-{tag}"));
        h.get_by_label("Details").click();
        h.run();
        fake.tell([Event::Details {
            chat: ChatId("!book".into()),
            message: pingcraft_core::MessageId("1".into()),
            details: pingcraft_core::MessageDetails {
                sent: pingcraft_core::Timestamp(1_795_000_000_000),
                encrypted: true,
                read_by: ["Mei Tanaka 🌸", "Lars Holm", "Ana Berg", "Jonas", "Signe Krogh", "Ole Brun"]
                    .iter()
                    .map(|n| ((*n).to_owned(), Some(pingcraft_core::Timestamp(1_795_000_060_000))))
                    .collect(),
                versions: vec![],
            },
        }]);
        h.run();
        save(&mut h, &dir, &format!("details-{tag}"));
    }
}

/// Demo screenshots for a release: a lively chat with the hover bar, a message's menu, and the shortcuts sheet, in the
/// default theme (PingCraft's gold accent), dark. Written to `PINGCRAFT_SHOTS/demo`.
#[test]
fn demo_screenshots() {
    use pingcraft_core::{MessageBody, MessageId, Quote, Reaction, SendState, Timestamp};
    let Some(dir) = std::env::var_os("PINGCRAFT_SHOTS").map(|d| std::path::PathBuf::from(d).join("demo")) else { return };
    std::fs::create_dir_all(&dir).unwrap();
    let fake = Fake::default();
    let mut h = app(&fake, Appearance::Dark, egui::vec2(1280.0, 800.0));
    fake.tell([
        Event::SignedIn { user: "@ana:example.org".into() },
        Event::Connection(pingcraft_core::ConnectionState::Online),
        Event::Recovery(pingcraft_core::encryption::RecoveryStatus::On),
        Event::Inbox(InboxChange::Reset(chats())),
    ]);
    h.run();
    h.get_by_label_contains("Book club, on Telegram").click();
    h.run();
    let at = |minute: u64| Timestamp(1_795_000_000_000 + minute * 60_000);
    let text = |t: &str| MessageBody::Text(t.into());
    let mut lars = message("1", "Lars", false, text("Has everyone finished chapter 8? 📚"), SendState::Sent);
    lars.at = at(0);
    lars.can = super::messages::THEIRS;
    lars.reactions = vec![
        Reaction { key: "👍".into(), by: vec!["Mei".into(), "Ana".into()], mine: true },
        Reaction { key: "😂".into(), by: vec!["Signe".into()], mine: false },
    ];
    let mut mei = message("2", "Mei", false, text("Yes! What an ending. I did not see that twist coming 😮"), SendState::Sent);
    mei.at = at(3);
    mei.can = super::messages::THEIRS;
    mei.reactions = vec![Reaction { key: "❤\u{fe0f}".into(), by: vec!["Lars".into(), "Ana".into(), "Signe".into()], mine: true }];
    let mut ana = message("3", "@ana:example.org", true, text("Same here. Thursday at mine? I'll make soup 🍲"), SendState::Sent);
    ana.at = at(5);
    ana.can = super::messages::ALL;
    ana.edited = true;
    let mut signe = message("4", "Signe", false, text("Thursday works. I'll bring bread 🥖"), SendState::Sent);
    signe.at = at(7);
    signe.can = super::messages::THEIRS;
    signe.reply_to =
        Some(Quote { message: Some(MessageId("3".into())), sender: "You".into(), body: text("Same here. Thursday at mine? I'll make soup 🍲") });
    fake.tell([Event::Messages { chat: pingcraft_core::ChatId("!book".into()), messages: vec![lars, mei, ana, signe] }]);
    h.run();
    h.get_by_label("Yes! What an ending. I did not see that twist coming 😮").hover();
    h.run();
    save(&mut h, &dir, "1-hover-bar");
    h.get_by_role_and_label(egui::accesskit::Role::Button, "Message actions: Mei, Yes! What an ending. I did not see that twist coming 😮").click();
    h.run();
    save(&mut h, &dir, "2-message-menu");
    h.get_by_label("React with 😂").hover();
    h.run();
    save(&mut h, &dir, "2b-message-menu-hover-emoji");
    h.key_press(egui::Key::Escape);
    h.run();
    h.state_mut().state.shortcuts = true;
    h.run();
    save(&mut h, &dir, "3-keyboard-shortcuts");
}
