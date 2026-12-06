//! What can be done with a message: reactions, replies, editing and deleting.

use egui::accesskit::{Role, Toggled};
use egui_kittest::Harness;
use egui_kittest::kittest::{NodeT, Queryable};
use pingcraft_core::app::{Command, Event};
use pingcraft_core::{Abilities, ChatId, Message, MessageBody, MessageId, Quote, Reaction, SendState};

use super::{Fake, message, signed_in, type_into};
use crate::PingCraftApp;

pub(super) const ALL: Abilities = Abilities { reply: true, react: true, edit: true, delete: true };
pub(super) const THEIRS: Abilities = Abilities { reply: true, react: true, edit: false, delete: false };

fn text(m: &str) -> MessageBody {
    MessageBody::Text(m.into())
}

/// Book club open, with a message from Lars (reacted to), one of the user's own (edited), a deleted one and a reply.
pub(super) fn book_club(fake: &Fake) -> Harness<'static, PingCraftApp> {
    let mut h = signed_in(fake);
    h.get_by_label_contains("Book club, on Telegram").click();
    h.run();
    fake.take();
    fake.tell([Event::Messages { chat: ChatId("!book".into()), messages: book_club_messages() }]);
    h.run();
    h
}

/// Book club's messages: one from Lars (reacted to), one of the user's own (edited), a deleted one and a reply.
pub(super) fn book_club_messages() -> Vec<Message> {
    let mut lars = message("1", "Lars Holm", false, text("Next meeting on Thursday?"), SendState::Sent);
    lars.can = THEIRS;
    lars.event_id = Some("$lars".into());
    lars.reactions = vec![Reaction { key: "👍".into(), by: vec!["Lars Holm".into(), "Ana".into()], mine: true }];
    let mut mine = message("2", "@Ana:example.org", true, text("Thursday works."), SendState::Sent);
    mine.can = ALL;
    mine.edited = true;
    mine.event_id = Some("$mine".into());
    let gone = message("3", "Lars Holm", false, MessageBody::Deleted, SendState::Sent);
    let mut reply = message("4", "Mei Tanaka", false, text("I'll bring bread"), SendState::Sent);
    reply.can = THEIRS;
    reply.reply_to = Some(Quote { message: Some(MessageId("1".into())), sender: "Lars Holm".into(), body: text("Next meeting on Thursday?") });
    vec![lars, mine, gone, reply]
}

fn actions(h: &mut Harness<'static, PingCraftApp>, sender: &str, text: &str) {
    h.get_by_label(&format!("Message actions: {sender}, {text}")).click();
    h.run();
}

#[test]
fn edited_deleted_reactions_and_replies_are_shown() {
    let fake = Fake::default();
    let mut h = book_club(&fake);
    h.get_by_label("edited");
    h.get_by_label("Message deleted");
    let chip = h.get_by_label("Reaction 👍 from Lars Holm, Ana");
    assert_eq!(chip.accesskit_node().toggled(), Some(Toggled::True), "the user is one of those who reacted");
    h.get_by_label("Reply to Lars Holm: Next meeting on Thursday?");
    // Clicking the chip takes the user's reaction back.
    h.get_by_label("Reaction 👍 from Lars Holm, Ana").click();
    h.run();
    let sent = fake.take();
    assert!(matches!(&sent[..], [Command::React { message, key, .. }] if message.0 == "1" && key == "👍"), "{sent:?}");
}

#[test]
fn replying_quotes_the_message_and_sends_a_reply() {
    let fake = Fake::default();
    let mut h = book_club(&fake);
    actions(&mut h, "Lars Holm", "Next meeting on Thursday?");
    h.get_by_label("Reply").click();
    h.run();
    h.get_by_label("Replying to Lars Holm");
    type_into(&mut h, "Message Book club", "Yes, at mine");
    h.get_by_label("Send").click();
    h.run();
    let sent = fake.take();
    assert!(matches!(&sent[..], [Command::Reply { to, text, .. }] if to.0 == "1" && text == "Yes, at mine"), "{sent:?}");
    assert!(h.query_by_label("Replying to Lars Holm").is_none(), "the reply bar closes once sent");
}

#[test]
fn a_quick_reaction_is_sent_from_the_menu() {
    let fake = Fake::default();
    let mut h = book_club(&fake);
    actions(&mut h, "Lars Holm", "Next meeting on Thursday?");
    h.get_by_label("React with 😂").click();
    h.run();
    let sent = fake.take();
    assert!(
        matches!(&sent[..], [Command::React { message, key, .. }, Command::EmojiUsed(used)] if message.0 == "1" && key == "😂" && used == "😂"),
        "{sent:?}"
    );
}

#[test]
fn only_your_own_messages_can_be_edited_or_deleted() {
    let fake = Fake::default();
    let mut h = book_club(&fake);
    actions(&mut h, "Lars Holm", "Next meeting on Thursday?");
    // The app menu's Edit is not the message's.
    let menu = h.get_by_role(Role::Menu);
    assert!(menu.query_by_label("Edit").is_none() && menu.query_by_label("Delete").is_none());
    h.key_press(egui::Key::Escape);
    h.run();
    actions(&mut h, "You", "Thursday works.");
    h.get_by_role(Role::Menu).get_by_label("Edit");
    h.get_by_role(Role::Menu).get_by_label("Delete");
}

#[test]
fn editing_puts_the_text_in_the_composer_and_saves_it() {
    let fake = Fake::default();
    let mut h = book_club(&fake);
    actions(&mut h, "You", "Thursday works.");
    h.get_by_role(Role::Menu).get_by_label("Edit").click();
    h.run();
    h.get_by_label("Editing your message");
    type_into(&mut h, "Message Book club", " See you!");
    h.get_by_label("Save").click();
    h.run();
    let sent = fake.take();
    assert!(matches!(&sent[..], [Command::Edit { message, text, .. }] if message.0 == "2" && text == "Thursday works. See you!"), "{sent:?}");
}

#[test]
fn deleting_asks_first() {
    let fake = Fake::default();
    let mut h = book_club(&fake);
    actions(&mut h, "You", "Thursday works.");
    h.get_by_label("Delete").click();
    h.run();
    h.get_by_role_and_label(egui::accesskit::Role::Dialog, "Delete this message?");
    h.get_by_label("Cancel").click();
    h.run();
    assert!(fake.take().is_empty(), "cancelling deletes nothing");
    actions(&mut h, "You", "Thursday works.");
    h.get_by_label("Delete").click();
    h.run();
    h.get_by_label("Delete").click();
    h.run();
    let sent = fake.take();
    assert!(matches!(&sent[..], [Command::Delete { message, .. }] if message.0 == "2"), "{sent:?}");
}

/// Every quick reaction has a glyph in the fonts the app ships (the colour emoji font, or egui's own without it). (The
/// chat rows' pinned and muted marks were emoji too; they are craft-ui icons now.)
#[test]
fn the_quick_reactions_are_drawn_by_the_shipped_fonts() {
    let ctx = super::context();
    let mut out = ctx.run_ui(egui::RawInput::default(), |_| {});
    out.textures_delta.clear();
    for key in &crate::message::QUICK_REACTIONS {
        for c in crate::message::shown_key(key).chars() {
            let has = ctx.fonts_mut(|f| f.has_glyph(&egui::FontId::proportional(14.0), c));
            assert!(has, "{key:?}: no glyph for {c:?}");
        }
    }
}

#[test]
fn a_quote_goes_to_the_original_or_loads_older_messages() {
    let fake = Fake::default();
    let mut h = book_club(&fake);
    h.get_by_label("Reply to Lars Holm: Next meeting on Thursday?").click();
    h.run();
    assert!(fake.take().is_empty(), "the original is loaded: the chat scrolls to it");
    let mut reply = message("5", "Mei Tanaka", false, text("Agreed"), SendState::Sent);
    reply.reply_to = Some(Quote { message: None, sender: "Ana".into(), body: text("Something from last year") });
    fake.tell([Event::Messages { chat: ChatId("!book".into()), messages: vec![reply] }]);
    h.run();
    h.get_by_label("Reply to Ana: Something from last year").click();
    h.run();
    let sent = fake.take();
    assert!(matches!(&sent[..], [Command::LoadOlder(chat)] if chat.0 == "!book"), "{sent:?}");
}

/// What the last frame put on the clipboard.
fn copied(h: &Harness<'static, PingCraftApp>) -> Option<String> {
    h.output().platform_output.commands.iter().find_map(|c| match c {
        egui::OutputCommand::CopyText(text) => Some(text.clone()),
        _ => None,
    })
}

#[test]
fn a_message_can_be_copied_from_its_menu() {
    let fake = Fake::default();
    let mut h = book_club(&fake);
    actions(&mut h, "Lars Holm", "Next meeting on Thursday?");
    h.get_by_label("Copy text").click();
    h.step();
    assert_eq!(copied(&h).as_deref(), Some("Next meeting on Thursday?"));
}

#[test]
fn message_details_show_when_it_was_sent_who_read_it_and_earlier_versions() {
    use pingcraft_core::MessageDetails;
    let fake = Fake::default();
    let mut h = book_club(&fake);
    actions(&mut h, "You", "Thursday works.");
    h.get_by_label("Details").click();
    h.run();
    let sent = fake.take();
    assert!(matches!(&sent[..], [Command::Details { message, .. }] if message.0 == "2"), "{sent:?}");
    h.get_by_role_and_label(egui::accesskit::Role::Dialog, "Message details");
    h.get_by_label("Loading…");
    fake.tell([Event::Details {
        chat: ChatId("!book".into()),
        message: MessageId("2".into()),
        details: MessageDetails {
            sent: pingcraft_core::Timestamp(1_795_000_000_000),
            encrypted: true,
            read_by: vec![("Mei Tanaka".into(), Some(pingcraft_core::Timestamp(1_795_000_060_000)))],
            versions: vec![
                (Some(pingcraft_core::Timestamp(1_795_000_000_000)), text("Thursday is fine.")),
                (Some(pingcraft_core::Timestamp(1_795_000_030_000)), text("Thursday works.")),
            ],
        },
    }]);
    h.run();
    h.get_by_label_contains("Mei Tanaka "); // "Mei Tanaka 14:28", the read receipt
    h.get_by_label("Thursday is fine.");
    h.get_by_label("Encrypted between your server and you; the bridge reads it to pass it on");
    super::click_in_footer(&mut h, "Close");
    h.run();
    assert!(h.state().state.open.as_ref().unwrap().details.is_none(), "closed in state");
    assert!(h.query_by_label("Message details").is_none());
}

/// Many read receipts make the details' lines long: they wrap inside the sheet, and its buttons stay under the last
/// line, not over it.
#[test]
fn long_message_details_wrap_and_stay_above_the_buttons() {
    use pingcraft_core::MessageDetails;
    let fake = Fake::default();
    let mut h = book_club(&fake);
    actions(&mut h, "You", "Thursday works.");
    h.get_by_label("Details").click();
    h.run();
    fake.take();
    let names = ["Mei Tanaka", "Lars Holm", "Ana Berg", "Jonas", "Signe Krogh", "Ole Brun", "Karin Dahl", "Per Lund"];
    fake.tell([Event::Details {
        chat: ChatId("!book".into()),
        message: MessageId("2".into()),
        details: MessageDetails {
            sent: pingcraft_core::Timestamp(1_795_000_000_000),
            encrypted: true,
            read_by: names.iter().map(|n| ((*n).to_owned(), Some(pingcraft_core::Timestamp(1_795_000_060_000)))).collect(),
            versions: vec![],
        },
    }]);
    h.run();
    let sheet = h.get_by_role_and_label(egui::accesskit::Role::Dialog, "Message details").rect();
    let read = h.get_by_label_contains("Per Lund ").rect();
    assert!(read.right() <= sheet.right(), "the read receipts stay inside the sheet: {read:?} in {sheet:?}");
    let note = h.get_by_label("Read receipts and edits show only where the network and its bridge carry them.").rect();
    let copy = h.get_by_label("Copy text").rect();
    assert!(copy.top() >= note.bottom(), "Copy text is under the note, not over it: {copy:?}, note {note:?}");
}

#[test]
fn several_messages_can_be_selected_copied_and_forwarded() {
    let fake = Fake::default();
    let mut h = book_club(&fake);
    actions(&mut h, "Lars Holm", "Next meeting on Thursday?");
    h.get_by_label("Select").click();
    h.run();
    h.get_by_label("1 selected");
    h.get_by_label("Select: You, Thursday works.").click();
    h.run();
    h.get_by_label("2 selected");
    assert!(h.get_by_label("Delete").accesskit_node().is_disabled(), "Lars's message is not the user's to delete");
    h.get_by_label("Copy").click();
    h.step();
    let text = copied(&h).unwrap_or_default();
    assert!(text.contains("Lars Holm") && text.contains("Next meeting on Thursday?") && text.contains("Thursday works."), "{text}");

    // An archived chat can be forwarded to too.
    let mut lars = super::chat("!lars", "Lars Holm", "matrix", 0, None);
    lars.archived = Some(pingcraft_core::Timestamp(1));
    fake.tell([Event::Inbox(pingcraft_core::InboxChange::Upsert(Box::new(lars)))]);
    h.run();
    h.get_by_label("Forward").click();
    h.run();
    h.get_by_role_and_label(egui::accesskit::Role::Dialog, "Forward 2 messages");
    h.get_by_role_and_label(egui::accesskit::Role::RadioButton, "Lars Holm, on Matrix").click();
    h.run();
    h.get_by_label("Forward").click();
    h.run();
    let sent = fake.take();
    assert!(
        matches!(&sent[..], [Command::Forward { from, messages, to }]
            if from.0 == "!book" && to.0 == "!lars" && messages.iter().map(|m| m.0.as_str()).collect::<Vec<_>>() == ["1", "2"]),
        "{sent:?}"
    );
    assert!(h.query_by_label("2 selected").is_none(), "forwarding ends the selection");
}

/// In a narrow chat the note on why nothing can be deleted gives way to the buttons: it is cut short (the whole
/// sentence stays its accessible name) and never drawn under them.
#[test]
fn a_narrow_selection_bar_keeps_its_note_clear_of_the_buttons() {
    let fake = Fake::default();
    let mut h = book_club(&fake);
    actions(&mut h, "Lars Holm", "Next meeting on Thursday?");
    h.get_by_label("Select").click();
    h.run();
    h.get_by_label("Select: You, Thursday works.").click();
    h.run();
    let bounds = |h: &Harness<'static, PingCraftApp>, label: &str| h.get_by_label(label).accesskit_node().raw_bounds().unwrap();
    let wide = (bounds(&h, "2 selected"), bounds(&h, "Cancel"));
    // A chat about 560 px wide, as in the report: the window narrowed by what the chat loses.
    let chat_now = wide.1.x1 - wide.0.x0;
    h.set_size(egui::vec2(1200.0 - (chat_now as f32 - 560.0), 760.0));
    h.run();
    let count = bounds(&h, "2 selected");
    let buttons: Vec<_> = ["Copy", "Forward", "Delete", "Cancel"].iter().map(|b| (*b, bounds(&h, b))).collect();
    for (name, b) in &buttons {
        assert!(count.x1 <= b.x0, "the count runs under {name}: {count:?} vs {b:?}");
    }
    let note = bounds(&h, "Only your own messages can be deleted.");
    for (name, b) in &buttons {
        assert!(note.x1 <= b.x0, "the note runs under {name}: {note:?} vs {b:?}");
    }
    h.get_by_label("Cancel").click();
    h.run();
    assert!(h.query_by_label("2 selected").is_none(), "CANCEL is still clickable");
}

#[test]
fn deleting_several_of_your_messages_asks_once() {
    let fake = Fake::default();
    let mut h = book_club(&fake);
    actions(&mut h, "You", "Thursday works.");
    h.get_by_label("Select").click();
    h.run();
    h.get_by_label("Delete").click();
    h.run();
    h.get_by_role_and_label(egui::accesskit::Role::Dialog, "Delete this message?");
    h.get_by_label("Delete").click();
    h.run();
    let sent = fake.take();
    assert!(matches!(&sent[..], [Command::Delete { message, .. }] if message.0 == "2"), "{sent:?}");
    assert!(h.query_by_label("1 selected").is_none());
}

#[test]
fn right_clicking_a_message_opens_its_menu() {
    let fake = Fake::default();
    let mut h = book_club(&fake);
    // The message's own text (the reply further down quotes it too).
    h.get_all_by_label("Next meeting on Thursday?").next().unwrap().click_secondary();
    h.run();
    h.get_by_label("Reply").click();
    h.run();
    h.get_by_label("Replying to Lars Holm");
}

/// Hovering a message shows its bar: the quick reactions, more reactions, reply and forward. The message's "more"
/// button is there before hovering too, for Tab and screen readers.
#[test]
fn hovering_a_message_shows_its_bar() {
    let fake = Fake::default();
    let mut h = book_club(&fake);
    h.get_by_role_and_label(Role::Button, "Message actions: Lars Holm, Next meeting on Thursday?");
    assert!(h.query_by_role_and_label(Role::Button, "Reply").is_none(), "no bar before hovering");
    // The message's own text (the reply further down quotes it too).
    h.get_all_by_label("Next meeting on Thursday?").next().unwrap().hover();
    h.run();
    h.get_by_role_and_label(Role::Button, "Forward");
    h.get_by_role_and_label(Role::Button, "More reactions…");
    // The user already reacted with 👍, so that quick reaction takes it away.
    h.get_by_role_and_label(Role::Button, "Remove your 👍 reaction");
    h.get_by_role_and_label(Role::Button, "React with 😂");
    assert!(h.query_by_role_and_label(Role::Button, "Details").is_none(), "Details shows only with Shift");
    h.get_by_role_and_label(Role::Button, "Reply").click();
    h.run();
    h.get_by_label("Replying to Lars Holm");
}

/// Holding Shift over a message shows every action with its key, as in Discord, and a Shift-click on delete deletes
/// without asking.
#[test]
fn holding_shift_shows_every_action_and_deletes_without_asking() {
    let fake = Fake::default();
    let mut h = book_club(&fake);
    h.get_by_label("Thursday works.").hover();
    h.run();
    h.event(egui::Event::ModifiersChanged(egui::Modifiers::SHIFT));
    h.run();
    for name in ["Edit", "Pin in this chat", "Copy text", "Select", "Details", "Delete without asking"] {
        h.get_by_role_and_label(Role::Button, name);
    }
    assert!(h.query_by_label("Del").is_none(), "no keys beside the icons");
    fake.take();
    h.get_by_role_and_label(Role::Button, "Delete without asking").click_modifiers(egui::Modifiers::SHIFT);
    h.run();
    let sent = fake.take();
    assert!(matches!(&sent[..], [Command::Delete { message, .. }] if message.0 == "2"), "{sent:?}");
    assert!(h.query_by_role_and_label(Role::Dialog, "Delete this message?").is_none(), "no confirmation");
}

/// The message's menu has the quick reactions side by side in one line, not a row each.
#[test]
fn the_menu_has_the_quick_reactions_in_one_line() {
    let fake = Fake::default();
    let mut h = book_club(&fake);
    actions(&mut h, "Lars Holm", "Next meeting on Thursday?");
    h.get_by_label("Quick reactions");
    let rows = h.query_all_by(|n| n.role() == Role::MenuItem && n.label().is_some_and(|l| l.starts_with("React with"))).count();
    assert_eq!(rows, 0, "the reactions are not rows");
    menu_row(&h, "More reactions…");
    fake.take();
    h.get_by_label("React with 😂").click();
    h.run();
    let sent = fake.take();
    assert!(sent.iter().any(|c| matches!(c, Command::React { key, .. } if key == "😂")), "{sent:?}");
}

/// R on a hovered message starts a reply; typed in the composer, it is text.
#[test]
fn a_key_on_a_hovered_message_acts_on_it_but_typing_stays_text() {
    let fake = Fake::default();
    let mut h = book_club(&fake);
    h.get_all_by_label("Next meeting on Thursday?").next().unwrap().hover();
    h.run();
    h.key_press(egui::Key::R);
    h.run();
    h.get_by_label_contains("Replying to Lars Holm");
    h.get_by_label("Cancel reply").click();
    h.run();
    type_into(&mut h, "Message Book club", "r");
    h.get_all_by_label("Next meeting on Thursday?").next().unwrap().hover();
    h.run();
    assert!(h.query_by_label_contains("Replying to").is_none(), "typing r in the composer is text");
}

/// Up and Down move between messages by their "more" buttons; E edits your own; Escape leaves the message, not the
/// chat.
#[test]
fn the_keyboard_moves_between_messages_and_acts_on_one() {
    let fake = Fake::default();
    let mut h = book_club(&fake);
    h.get_by_role_and_label(Role::Button, "Message actions: Lars Holm, Next meeting on Thursday?").focus();
    h.run();
    h.key_press(egui::Key::ArrowDown);
    h.run();
    let own = h.get_by_role_and_label(Role::Button, "Message actions: You, Thursday works.");
    assert!(own.accesskit_node().is_focused(), "Down moves to the next message");
    h.key_press(egui::Key::Escape);
    h.run();
    assert!(!h.get_by_role_and_label(Role::Button, "Message actions: You, Thursday works.").accesskit_node().is_focused(), "Escape leaves it");
    assert!(h.state().state.open.is_some(), "the chat stays open");
    h.get_by_role_and_label(Role::Button, "Message actions: You, Thursday works.").focus();
    h.run();
    h.key_press(egui::Key::E);
    h.run();
    assert!(h.state().state.open.as_ref().unwrap().editing.is_some(), "E edits your own message");
}

/// Delete on a hovered message of your own asks first; + opens the reaction picker.
#[test]
fn delete_asks_first_and_plus_opens_the_reactions() {
    let fake = Fake::default();
    let mut h = book_club(&fake);
    h.get_by_label("Thursday works.").hover();
    h.run();
    h.key_press(egui::Key::Delete);
    h.run();
    h.get_by_role_and_label(Role::Dialog, "Delete this message?");
    assert!(fake.take().iter().all(|c| !matches!(c, Command::Delete { .. })), "nothing deleted yet");
    super::click_in_footer(&mut h, "Cancel");
    h.run();
    h.get_by_label("Thursday works.").hover();
    h.run();
    h.key_press(egui::Key::Plus);
    h.run();
    assert!(h.state().state.open.as_ref().unwrap().reacting.is_some(), "+ opens the reaction picker");
}

/// In the composer: Up in an empty box edits your last message, Ctrl+Shift+R replies to the last message, and Ctrl+E opens
/// the emoji picker.
#[test]
fn the_composer_keys_edit_reply_and_open_the_emoji_picker() {
    let fake = Fake::default();
    let mut h = book_club(&fake);
    h.get_by_label("Message Book club").focus();
    h.run();
    h.key_press(egui::Key::ArrowUp);
    h.run();
    let editing = h.state().state.open.as_ref().unwrap().editing.as_ref().map(|(id, _)| id.0.clone());
    assert_eq!(editing.as_deref(), Some("2"), "Up edits your last message");
    h.get_by_label("Cancel editing").click();
    h.run();
    h.get_by_label("Message Book club").focus();
    h.run();
    h.key_press_modifiers(egui::Modifiers::COMMAND | egui::Modifiers::SHIFT, egui::Key::R);
    h.run();
    let replying = h.state().state.open.as_ref().unwrap().replying.as_ref().map(|id| id.0.clone());
    assert_eq!(replying.as_deref(), Some("4"), "Ctrl+Shift+R replies to the last message");
    h.get_by_label("Message Book club").focus();
    h.run();
    h.key_press_modifiers(egui::Modifiers::COMMAND, egui::Key::E);
    h.run();
    h.get_by_label("Search emoji");
}

/// A right-click on a reaction opens its menu: take yours away, or choose another reaction.
#[test]
fn a_reaction_has_a_menu() {
    let fake = Fake::default();
    let mut h = book_club(&fake);
    h.get_by_label("Reaction 👍 from Lars Holm, Ana").click_secondary();
    h.run();
    h.get_by_label("Another reaction…").click();
    h.run();
    assert!(h.state().state.open.as_ref().unwrap().reacting.is_some(), "the picker opens");
    let fake = Fake::default();
    let mut h = book_club(&fake);
    fake.take();
    h.get_by_label("Reaction 👍 from Lars Holm, Ana").click_secondary();
    h.run();
    h.get_by_label("Remove your 👍 reaction").click();
    h.run();
    let sent = fake.take();
    assert!(sent.iter().any(|c| matches!(c, Command::React { key, .. } if key == "👍")), "{sent:?}");
}

/// A click in the hover bar leaves no focus behind: the bar goes once the pointer leaves, and a key on another hovered
/// message acts on that one.
#[test]
fn a_click_in_the_bar_leaves_the_keys_to_the_hovered_message() {
    let fake = Fake::default();
    let mut h = book_club(&fake);
    h.get_all_by_label("Next meeting on Thursday?").next().unwrap().hover();
    h.run();
    h.get_by_role_and_label(Role::Button, "React with 😂").click();
    h.run();
    h.get_by_label("Thursday works.").hover();
    h.run();
    h.key_press(egui::Key::R);
    h.run();
    let replying = h.state().state.open.as_ref().unwrap().replying.as_ref().map(|id| id.0.clone());
    assert_eq!(replying.as_deref(), Some("2"), "R replies to the hovered message, not the one clicked before");
}

/// Alt with a message's key acts on the hovered message, though the menu bar takes Alt with a letter elsewhere (Alt+F
/// is File); Shift+Alt+Delete deletes without asking.
#[test]
fn alt_with_a_key_acts_on_the_hovered_message() {
    let fake = Fake::default();
    let mut h = book_club(&fake);
    h.get_by_label("Thursday works.").hover();
    h.run();
    h.key_press_modifiers(egui::Modifiers::ALT, egui::Key::F);
    h.run();
    assert!(h.state().state.open.as_ref().unwrap().forwarding.is_some(), "Alt+F forwards the hovered message");
    let fake = Fake::default();
    let mut h = book_club(&fake);
    fake.take();
    h.get_by_label("Thursday works.").hover();
    h.run();
    h.key_press_modifiers(egui::Modifiers::ALT | egui::Modifiers::SHIFT, egui::Key::Delete);
    h.run();
    let sent = fake.take();
    assert!(matches!(&sent[..], [Command::Delete { message, .. }] if message.0 == "2"), "{sent:?}");
    assert!(h.query_by_role_and_label(Role::Dialog, "Delete this message?").is_none(), "no confirmation");
}

/// The open menu's row named `label`. A hovered or focused message's bar has buttons with some of the same names, so
/// the menu's rows are found by their role.
fn menu_row<'a>(h: &'a Harness<'static, PingCraftApp>, label: &'a str) -> egui_kittest::Node<'a> {
    h.get_by(|node| node.role() == egui::accesskit::Role::MenuItem && node.label().as_deref() == Some(label))
}

fn has_menu_row(h: &Harness<'static, PingCraftApp>, label: &str) -> bool {
    h.query_by(|node| node.role() == egui::accesskit::Role::MenuItem && node.label().as_deref() == Some(label)).is_some()
}

/// The message's menu works by keyboard: Enter on its button opens it, the arrows move among its rows, Enter runs one,
/// and Escape closes it.
#[test]
fn the_message_menu_works_by_keyboard() {
    let fake = Fake::default();
    let mut h = book_club(&fake);
    let label = "Message actions: Lars Holm, Next meeting on Thursday?";
    h.get_by_role_and_label(Role::Button, label).focus();
    h.run();
    h.key_press(egui::Key::Enter);
    h.run();
    menu_row(&h, "Reply");
    h.key_press(egui::Key::Escape);
    h.run();
    assert!(!has_menu_row(&h, "Reply"), "Escape closes the menu");
    h.get_by_role_and_label(Role::Button, label).focus();
    h.run();
    h.key_press(egui::Key::Enter);
    h.run();
    for _ in 0..2 {
        h.key_press(egui::Key::ArrowDown);
        h.run();
    }
    h.key_press(egui::Key::Enter);
    h.run();
    assert!(!has_menu_row(&h, "Reply"), "a row ran and closed the menu");
}

/// With a message's menu open, a row's letter runs it: R starts a reply. Typed in the composer, the same letter is
/// just text.
#[test]
fn a_letter_runs_a_row_of_the_open_menu() {
    let fake = Fake::default();
    let mut h = book_club(&fake);
    h.get_by_label("Message actions: Lars Holm, Next meeting on Thursday?").focus();
    h.run();
    h.key_press(egui::Key::Enter);
    h.run();
    menu_row(&h, "Reply");
    // As a keyboard types it: the press with its text in one frame, the release in the next.
    let key =
        |pressed| egui::Event::Key { key: egui::Key::R, physical_key: Some(egui::Key::R), pressed, repeat: false, modifiers: egui::Modifiers::NONE };
    h.event(key(true));
    h.event(egui::Event::Text("r".into()));
    h.step();
    h.event(key(false));
    h.run();
    assert!(!has_menu_row(&h, "Reply"), "the menu closed");
    h.get_by_label_contains("Replying to Lars Holm");
    super::type_into(&mut h, "Message Book club", "r");
    assert!(h.query_by_label_contains("Replying to Lars Holm").is_some(), "typing r is text, not a menu key");
}
