//! One message in the open chat, and what can be done with it: reactions, replying, editing, deleting, copying,
//! forwarding, selecting and its details.

use egui::{Align, Color32, Layout, Margin, Rect, RichText, Sense, Stroke, Ui};
use pingcraft_core::app::Command;
use pingcraft_core::{ChatId, EmojiPresentation, Message, MessageBody, MessageId, Quote, Reaction, SendState};

use crate::emoji;
use crate::i18n::fmt;
use crate::theme::Tokens;
use crate::tl;
use crate::view::{Out, preview_text, unsupported};
use crate::widgets::{Kind, avatar, button, note};
use craft_ui::contract::{Props as _, Show as _, ShowContainer as _, Trigger};
use craft_ui::display::Divider;
use craft_ui::menu::{Menu, MenuIcon, MenuIconRow, MenuItem};

/// The quick reactions in a message's menu. Sent as written, with the variation selector the networks expect.
pub const QUICK_REACTIONS: [&str; 6] = ["👍", "❤\u{fe0f}", "😂", "😮", "😢", "🙏"];

/// A reaction key in words for accessible names: variation selectors dropped, and at most a few characters, since a
/// key can be any text another app sent.
pub fn shown_key(key: &str) -> String {
    let mut shown: String = key.chars().filter(|c| !matches!(c, '\u{fe00}'..='\u{fe0f}')).take(8).collect();
    if key.chars().filter(|c| !matches!(c, '\u{fe00}'..='\u{fe0f}')).count() > 8 {
        shown.push('…');
    }
    shown
}

/// A reaction key as drawn: as sent (so `❤️` and keycaps stay emoji), cut after a few grapheme clusters and a
/// bounded number of characters, since a key can be any text another app sent.
pub fn drawn_key(key: &str) -> String {
    use unicode_segmentation::UnicodeSegmentation;
    let mut drawn = String::new();
    let mut chars = 0;
    for (i, cluster) in key.graphemes(true).enumerate() {
        chars += cluster.chars().count();
        if i == 4 || chars > 32 {
            drawn.push('…');
            break;
        }
        drawn.push_str(cluster);
    }
    drawn
}

/// What a message needs to know about its chat.
pub struct Cx<'a> {
    pub chat: &'a ChatId,
    /// The chat's pinned messages.
    pub pinned: &'a [MessageId],
    /// How the chat's network's app draws symbols that are text by default ([`crate::emoji::is_emoji`]).
    pub emoji: EmojiPresentation,
}

/// What a message asked the open chat to do, beyond sending a command.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Act {
    Reply(MessageId),
    Edit(MessageId),
    Delete(MessageId),
    /// Scroll to this message (a quote was clicked).
    Jump(MessageId),
    /// The quoted message is not loaded: load older ones.
    LoadOlder,
    Forward(MessageId),
    /// Start selecting, with this message ticked.
    Select(MessageId),
    /// Tick or untick while selecting.
    Toggle(MessageId),
    Details(MessageId),
    /// Choose a reaction in the emoji picker.
    ChooseReaction(MessageId),
}

/// The most names a reaction's accessible name lists before "and N more".
const MAX_NAMES: usize = 10;

/// How the sender is called in the interface.
fn who(message: &Message) -> String {
    if message.own { tl!("You").to_owned() } else { message.sender.clone() }
}

/// A message's text in one short line, for labels.
fn snippet(body: &MessageBody) -> String {
    let line = preview_text(body);
    let mut short: String = line.chars().take(60).collect();
    if line.chars().count() > 60 {
        short.push('…');
    }
    short
}

/// One message. `ticked` is whether it is selected, while selecting. Returns its rectangle (to scroll to it) and
/// what it asked for.
pub fn message_view(ui: &mut Ui, message: &Message, cx: &Cx<'_>, ticked: Option<bool>, out: &mut Out) -> (Rect, Option<Act>) {
    let Some(on) = ticked else { return message_only(ui, message, cx, out) };
    let t = Tokens::get(ui.ctx());
    let mut act = None;
    let row = egui::Frame::new()
        .corner_radius(t.radius_control)
        .fill(if on { t.sunken } else { Color32::TRANSPARENT })
        .inner_margin(Margin::symmetric(8, 6))
        .show(ui, |ui| {
            ui.horizontal_top(|ui| {
                let mut value = on;
                let label = fmt(tl!("Select: {sender}, {text}"), &[("sender", &who(message)), ("text", &snippet(&message.body))]);
                let response = ui.add(egui::Checkbox::without_text(&mut value));
                response.widget_info(|| egui::WidgetInfo::selected(egui::Role::CheckBox, true, on, &label));
                if response.clicked() {
                    act = Some(Act::Toggle(message.id.clone()));
                }
                ui.vertical(|ui| {
                    ui.set_width(ui.available_width());
                    let (_, inner) = message_only(ui, message, cx, out);
                    act = act.take().or(inner);
                });
            });
        });
    (row.response.rect, act)
}

fn message_only(ui: &mut Ui, message: &Message, cx: &Cx<'_>, out: &mut Out) -> (Rect, Option<Act>) {
    // Right-clicking anywhere on the message opens its menu. The area is the message's place in the last frame,
    // claimed before its contents so the buttons inside stay on top of it.
    let area_id = ui.scope_id().with(("message-area", &message.id.0));
    let last: Option<Rect> = ui.ctx().data(|d| d.get_temp(area_id));
    let mut act = None;
    let area = last.map(|rect| ui.interact(rect, area_id, Sense::click()));
    ui.data_mut(|d| match area {
        Some(area) => {
            d.insert_temp(more_id(message).with("area"), area);
        }
        None => {
            d.remove::<egui::Response>(more_id(message).with("area"));
        }
    });
    let rect = if message.own { own(ui, message, cx, out, &mut act) } else { theirs(ui, message, cx, out, &mut act) };
    ui.ctx().data_mut(|d| d.insert_temp(area_id, rect));
    (rect, act)
}

fn theirs(ui: &mut Ui, message: &Message, cx: &Cx<'_>, out: &mut Out, act: &mut Option<Act>) -> Rect {
    ui.horizontal_top(|ui| {
        avatar(ui, &message.sender, 28.0);
        ui.add_space(4.0);
        ui.vertical(|ui| contents(ui, message, cx, out, act));
    })
    .response
    .rect
}

fn own(ui: &mut Ui, message: &Message, cx: &Cx<'_>, out: &mut Out, act: &mut Option<Act>) -> Rect {
    let t = Tokens::get(ui.ctx());
    ui.with_layout(Layout::right_to_left(Align::Min), |ui| {
        let rule = if matches!(message.state, SendState::Failed(_)) { t.bad } else { t.accent_ink };
        let frame = egui::Frame::new().corner_radius(t.radius_surface).fill(t.accent_tint).inner_margin(Margin::symmetric(14, 10)).show(ui, |ui| {
            ui.set_max_width(460.0);
            ui.with_layout(Layout::top_down(Align::Min), |ui| {
                contents(ui, message, cx, out, act);
                if let SendState::Failed(_) = message.state {
                    ui.horizontal(|ui| {
                        note(ui, tl!("The server didn't take it."));
                        if button(ui, tl!("Retry"), Kind::Primary, true).clicked() {
                            out.push(Command::Retry { chat: cx.chat.clone(), message: message.id.clone() });
                        }
                    });
                }
            });
        });
        let r = frame.response.rect;
        ui.painter().vline(r.right() - 1.0, r.y_range(), Stroke::new(2.0, rule));
        r
    })
    .inner
}

/// The head, the quote, the body and the reactions.
fn contents(ui: &mut Ui, message: &Message, cx: &Cx<'_>, out: &mut Out, act: &mut Option<Act>) {
    if let Some(a) = head(ui, message, cx, out) {
        *act = Some(a);
    }
    if let Some(quote) = &message.reply_to
        && let Some(a) = quote_view(ui, quote, &message.id, cx.emoji)
    {
        *act = Some(a);
    }
    // The text is selectable, so it takes right-clicks itself: it opens the same menu.
    let text = body(ui, &message.body, cx.emoji);
    // The reactions' own menus first: the first menu that asks takes a right-click, and the message's menu would take
    // one on a reaction too.
    if !message.reactions.is_empty()
        && let Some(a) = reactions(ui, message, cx, out)
    {
        *act = Some(a);
    }
    if let Some(more) = more_button(ui, message)
        && let Some(a) = menu(ui, message, cx, out, &more, &text)
    {
        *act = Some(a);
    }
}

fn head(ui: &mut Ui, message: &Message, cx: &Cx<'_>, out: &mut Out) -> Option<Act> {
    let t = Tokens::get(ui.ctx());
    ui.horizontal(|ui| {
        ui.label(emoji::text(&who(message), t.body, t.ink_strong, cx.emoji));
        ui.label(RichText::new(crate::time::clock(message.at)).size(t.label).color(t.muted));
        if message.edited {
            ui.label(RichText::new(tl!("edited")).size(t.label).color(t.muted));
        }
        if message.own {
            ui.add_space(24.0);
            let (state, color) = match &message.state {
                SendState::Sent => (tl!("Sent"), t.muted),
                SendState::Sending => (tl!("Sending…"), t.muted),
                SendState::Failed(_) => (tl!("Not sent"), t.bad),
            };
            ui.label(RichText::new(state).size(t.caption).color(color));
        }
        if message.body == MessageBody::Deleted {
            return None;
        }
        let shown = bar_shown(ui, message);
        // The "more" button is always laid out, so Tab and a screen reader reach it, but painted only while the
        // message is hovered, something in its bar has the keyboard, or its menu is open.
        let menu_open = any_menu_open(ui.ctx(), message);
        let more = ui
            .scope(|ui| {
                if !shown && !menu_open {
                    ui.set_opacity(0.0);
                }
                crate::widgets::menu_button(ui, crate::widgets::icon::MORE, &actions_label(message))
            })
            .inner;
        let more_focused = more.response.has_focus();
        let anchor = more.response.rect;
        ui.data_mut(|d| d.insert_temp(more_id(message), more.response));
        // The bar floats at the message's top-right corner, as in Discord: its right edge on the chat column's and its
        // bottom just above the message's first line, so it never covers the name, the time or the "more" button (your
        // own messages have theirs near the right edge).
        let column = ui.max_rect().x_range();
        let corner = egui::pos2(column.max, anchor.top());
        let (act, bar) = if shown && !menu_open { hover_bar(ui.ctx(), message, cx, out, corner, column) } else { (None, BarState::default()) };
        ui.data_mut(|d| d.insert_temp(more_id(message).with("bar"), BarState { focused: bar.focused || more_focused, ..bar }));
        act
    })
    .inner
}

/// Whether the message's menu or one of its reactions' menus is open (as of the last pass that drew them).
fn any_menu_open(ctx: &egui::Context, message: &Message) -> bool {
    ctx.data(|d| {
        d.get_temp::<bool>(more_id(message).with("open")).unwrap_or(false)
            || d.get_temp::<bool>(more_id(message).with("reaction-menu-open")).unwrap_or(false)
    })
}

/// The hover bar's state from the pass before: where it was, and whether something in it had the keyboard.
#[derive(Clone, Copy, Default)]
struct BarState {
    rect: Option<Rect>,
    focused: bool,
}

/// Whether the message's hover bar shows: the pointer is on the message or on the bar itself (so moving onto the bar
/// keeps it), or the keyboard is on the bar or the "more" button.
fn bar_shown(ui: &Ui, message: &Message) -> bool {
    let last: BarState = ui.data(|d| d.get_temp(more_id(message).with("bar")).unwrap_or_default());
    let on_message = ui.data(|d| d.get_temp::<egui::Response>(more_id(message).with("area"))).is_some_and(|area| area.contains_pointer());
    let on_bar = last.rect.is_some_and(|rect| ui.ctx().pointer_hover_pos().is_some_and(|p| rect.expand(2.0).contains(p)));
    on_message || on_bar || last.focused
}

/// The bar over a hovered message, at `corner` (its top-right) and kept inside the chat `column`: the quick reactions,
/// more reactions, reply and forward. With Shift held, as in Discord, every action of the menu in place of the quick
/// reactions (so it fits a narrow window); a Shift-click on delete deletes without asking. With Alt held, each icon's
/// key shows in a small label above it, drawn over the bar so the bar keeps its width (Jonas, 2026-12-06: the keys
/// beside the icons made the Shift bar too long).
fn hover_bar(
    ctx: &egui::Context,
    message: &Message,
    cx: &Cx<'_>,
    out: &mut Out,
    corner: egui::Pos2,
    column: egui::Rangef,
) -> (Option<Act>, BarState) {
    use crate::widgets::icon;
    let t = Tokens::get(ctx);
    let shift = ctx.input(|i| i.modifiers.shift);
    let alt = ctx.input(|i| i.modifiers.alt);
    // The keys, painted over everything above their icons while Alt is held.
    let hints = ctx.layer_painter(egui::LayerId::new(egui::Order::Tooltip, more_id(message).with("bar-keys")));
    let text = match &message.body {
        MessageBody::Text(text) => Some(text.clone()),
        _ => None,
    };
    let pinned = cx.pinned.contains(&message.id);
    let mut act = None;
    let mut focused = false;
    let area = egui::Area::new(more_id(message).with("bar-area"))
        .order(egui::Order::Foreground)
        .pivot(egui::Align2::RIGHT_BOTTOM)
        .fixed_pos(corner - egui::vec2(0.0, 2.0))
        .constrain_to(Rect::from_x_y_ranges(column, ctx.content_rect().y_range()))
        .show(ctx, |ui| {
            egui::Frame::new().fill(t.raised).stroke(t.hairline()).corner_radius(t.radius_control).inner_margin(Margin::symmetric(4, 2)).show(
                ui,
                |ui| {
                    ui.horizontal(|ui| {
                        // An icon button named `label`, with its key above it while Alt is held.
                        let mut button = |ui: &mut Ui, spec: craft_ui::primitives::IconSpec<'_>, label: &str, key: &str| {
                            let shown = craft_ui::buttons::IconButton::new(spec).label(label.to_owned()).show(ui);
                            if alt && !key.is_empty() {
                                let at = shown.response.rect.center_top() - egui::vec2(0.0, 6.0);
                                let galley = hints.layout_no_wrap(key.to_owned(), egui::FontId::proportional(t.caption), t.ink_strong);
                                let plate = Rect::from_center_size(at - egui::vec2(0.0, galley.size().y / 2.0), galley.size() + egui::vec2(8.0, 2.0));
                                hints.rect_filled(plate, t.radius_control, t.raised);
                                hints.rect_stroke(plate, t.radius_control, t.hairline(), egui::StrokeKind::Inside);
                                hints.galley(plate.center() - galley.size() / 2.0, galley, t.ink_strong);
                            }
                            focused |= shown.response.has_focus();
                            shown.response.clicked()
                        };
                        let svg = |name: &'static str| craft_ui::primitives::IconSpec::from(craft_behavior::IconId::new(name));
                        if message.can.react {
                            let keys = if shift { Vec::new() } else { crate::picker::quick_reactions(ui.ctx()) };
                            let glyphs: Vec<emoji::EmojiGlyph> = keys.iter().map(|k| emoji::EmojiGlyph(drawn_key(k))).collect();
                            for (key, glyph) in keys.iter().zip(&glyphs) {
                                if button(ui, craft_ui::primitives::IconSpec::glyph(glyph), &reaction_label(message, key), "") {
                                    crate::picker::remember(ui.ctx(), key);
                                    out.push(Command::React { chat: cx.chat.clone(), message: message.id.clone(), key: key.clone() });
                                }
                            }
                            if button(ui, svg(icon::ADD_REACTION), tl!("More reactions…"), "+") {
                                act = Some(Act::ChooseReaction(message.id.clone()));
                            }
                        }
                        if message.can.reply && button(ui, svg(icon::REPLY), tl!("Reply"), "R") {
                            act = Some(Act::Reply(message.id.clone()));
                        }
                        if text.is_some() && message.state == SendState::Sent && button(ui, svg(icon::FORWARD), tl!("Forward"), "F") {
                            act = Some(Act::Forward(message.id.clone()));
                        }
                        if !shift {
                            return;
                        }
                        if message.can.edit && text.is_some() && button(ui, svg(icon::EDIT), tl!("Edit"), "E") {
                            act = Some(Act::Edit(message.id.clone()));
                        }
                        if (pinned || message.can.react)
                            && button(ui, svg(icon::PIN), if pinned { tl!("Unpin") } else { tl!("Pin in this chat") }, "P")
                        {
                            out.push(Command::PinMessage { chat: cx.chat.clone(), message: message.id.clone(), pin: !pinned });
                        }
                        if let Some(text) = &text
                            && button(ui, svg(icon::COPY), tl!("Copy text"), "C")
                        {
                            ui.ctx().copy_text(text.clone());
                        }
                        if button(ui, svg(icon::SELECT), tl!("Select"), "S") {
                            act = Some(Act::Select(message.id.clone()));
                        }
                        if button(ui, svg(icon::DETAILS), tl!("Details"), "I") {
                            act = Some(Act::Details(message.id.clone()));
                        }
                        if message.can.delete && button(ui, svg(icon::DELETE), tl!("Delete without asking"), "Del") {
                            // Shift is held for this button to show, and a click with Shift skips the confirmation,
                            // as in Discord. Checked again at the click, in case Shift was let go.
                            if ui.input(|i| i.modifiers.shift) {
                                out.push(Command::Delete { chat: cx.chat.clone(), message: message.id.clone() });
                            } else {
                                act = Some(Act::Delete(message.id.clone()));
                            }
                        }
                    });
                },
            );
        });
    (act, BarState { rect: Some(area.response.rect), focused })
}

/// The accessible name of a quick reaction: whether it adds the user's reaction or takes it away.
fn reaction_label(message: &Message, key: &str) -> String {
    if message.my_reaction(key) {
        fmt(tl!("Remove your {emoji} reaction"), &[("emoji", &shown_key(key))])
    } else {
        fmt(tl!("React with {emoji}"), &[("emoji", &shown_key(key))])
    }
}

/// The keys a message takes, as in Discord, from the open chat once its messages are drawn. They act on the message
/// whose "more" button has the keyboard (reached with Tab, or with Up and Down from one message to the next), or else
/// on the hovered message while no text field has the keyboard, so typing in the composer stays text:
/// R reply, E edit, F forward, P pin or unpin, C copy text, I details, S select, + more reactions, Delete delete (it
/// asks first). On a message with the keyboard, Up and Down move to the one before or after, Enter opens its menu (the
/// button's own key) and Escape leaves it, before Escape would close the chat. A message whose menu is open leaves the
/// keys to the menu.
pub fn keys(ui: &mut Ui, messages: &[Message], cx: &Cx<'_>, out: &mut Out) -> Option<Act> {
    let ctx = ui.ctx().clone();
    // Whether a message takes Alt with its keys before the next frame (`take_arrows`): only while one is the target.
    ctx.data_mut(|d| d.insert_temp(arrows_id().with("alt-armed"), false));
    let more = |m: &Message| ctx.data(|d| d.get_temp::<egui::Response>(more_id(m)));
    let focused = messages.iter().position(|m| more(m).is_some_and(|r| r.has_focus()));
    let target = match focused {
        Some(at) => at,
        // The hovered message, while nothing has the keyboard: not a text field, and not a chat row (which takes the
        // same letters for itself).
        None if ctx.egui_wants_keyboard_input() || ctx.memory(|m| m.focused()).is_some() => return None,
        None => messages
            .iter()
            .position(|m| ctx.data(|d| d.get_temp::<egui::Response>(more_id(m).with("area"))).is_some_and(|area| area.contains_pointer()))?,
    };
    let message = &messages[target];
    let menu_open = any_menu_open(&ctx, message);
    if message.body == MessageBody::Deleted || menu_open {
        return None;
    }
    ctx.data_mut(|d| d.insert_temp(arrows_id().with("alt-armed"), true));
    // Alt with a key (Jonas, 2026-12-06: the keys the bar shows while Alt is held), taken out of the input before the
    // runtime saw them, which gives Alt with a letter to the menu bar: each is a key press here, and Shift+Alt+Delete
    // deletes without asking.
    let pending =
        std::cell::RefCell::new(ctx.data_mut(|d| d.remove_temp::<Vec<(egui::Key, bool)>>(arrows_id().with("alt-keys"))).unwrap_or_default());
    let key = |key: egui::Key| {
        ctx.input_mut(|i| i.consume_key(egui::Modifiers::NONE, key)) || {
            let mut pending = pending.borrow_mut();
            pending.iter().position(|(k, _)| *k == key).map(|at| pending.remove(at)).is_some()
        }
    };
    // craft-ui's runtime turns the arrows, Escape and Delete into intents; those no control took are the window's.
    let window = |take: &mut dyn FnMut(&mut craft_ui::runtime::keys::Intents) -> bool| {
        craft_ui::runtime::keys::with_window_intents(&ctx, false, |intents| take(intents))
    };
    // The focused message's "more" button, for `take_arrows` before the next frame.
    let focused_button = focused.and_then(|at| more(&messages[at])).map(|r| r.id);
    ctx.data_mut(|d| match focused_button {
        Some(id) => {
            d.insert_temp(arrows_id(), id);
        }
        None => {
            d.remove::<egui::Id>(arrows_id());
        }
    });
    if focused.is_some() {
        let step = ctx.data_mut(|d| d.remove_temp::<isize>(arrows_id().with("step"))).unwrap_or(0);
        if step != 0 {
            let mut at = target.cast_signed() + step;
            while let Some(next) = usize::try_from(at).ok().and_then(|i| messages.get(i)) {
                if let Some(button) = more(next).filter(|_| next.body != MessageBody::Deleted) {
                    button.request_focus();
                    ui.scroll_to_rect(button.rect, None);
                    break;
                }
                at += step;
            }
            return None;
        }
        if window(&mut |intents| intents.take(craft_ui::runtime::keys::Intent::Cancel)) {
            if let Some(button) = more(message) {
                ctx.memory_mut(|m| m.surrender_focus(button.id));
            }
            return None;
        }
    }
    let text = match &message.body {
        MessageBody::Text(text) => Some(text.clone()),
        _ => None,
    };
    let id = || message.id.clone();
    let shift_alt_delete = pending.borrow().iter().position(|(k, shift)| *k == egui::Key::Delete && *shift);
    if message.can.delete
        && let Some(at) = shift_alt_delete
    {
        pending.borrow_mut().remove(at);
        out.push(Command::Delete { chat: cx.chat.clone(), message: id() });
        return None;
    }
    if message.can.reply && key(egui::Key::R) {
        return Some(Act::Reply(id()));
    }
    if message.can.edit && text.is_some() && key(egui::Key::E) {
        return Some(Act::Edit(id()));
    }
    if text.is_some() && message.state == SendState::Sent && key(egui::Key::F) {
        return Some(Act::Forward(id()));
    }
    let pinned = cx.pinned.contains(&message.id);
    if (pinned || message.can.react) && key(egui::Key::P) {
        out.push(Command::PinMessage { chat: cx.chat.clone(), message: id(), pin: !pinned });
        return None;
    }
    if let Some(text) = text
        && key(egui::Key::C)
    {
        ctx.copy_text(text);
        return None;
    }
    if key(egui::Key::I) {
        return Some(Act::Details(id()));
    }
    if key(egui::Key::S) {
        return Some(Act::Select(id()));
    }
    // "+" as typed (Shift and = on many layouts) or on the number pad: matched by the key it gives, Shift or not.
    if message.can.react && key(egui::Key::Plus) {
        return Some(Act::ChooseReaction(id()));
    }
    let delete = craft_behavior::Intent::delete(true, craft_behavior::Granularity::Unit);
    if message.can.delete && (key(egui::Key::Delete) || (focused.is_some() && window(&mut |intents| intents.take_exact(&delete)))) {
        return Some(Act::Delete(id()));
    }
    None
}

fn arrows_id() -> egui::Id {
    egui::Id::unique("pingcraft-message-arrows")
}

/// The keys a message takes with Alt: the same as without it.
const ALT_KEYS: [egui::Key; 9] =
    [egui::Key::R, egui::Key::E, egui::Key::F, egui::Key::P, egui::Key::C, egui::Key::I, egui::Key::S, egui::Key::Plus, egui::Key::Delete];

/// Before each frame, from the window's input hook. While a message is the keys' target (hovered, or reached with
/// Tab), takes Alt with one of its keys out of the input, for [`keys`]: the runtime gives Alt with a letter to the menu
/// bar (Alt+F, File), so it would never reach the message. While a message's "more" button has the keyboard, takes Up
/// and Down (with no modifiers) too, to move to the message before or after: egui and craft-ui's runtime would take
/// them first and move the focus to whatever control lies nearest.
pub fn take_arrows(ctx: &egui::Context, raw: &mut egui::RawInput) {
    if ctx.data(|d| d.get_temp::<bool>(arrows_id().with("alt-armed")).unwrap_or(false)) {
        let mut taken: Vec<(egui::Key, bool)> = Vec::new();
        raw.events.retain(|event| match event {
            egui::Event::Key { key, pressed, modifiers, .. } if modifiers.alt && !modifiers.command && !modifiers.ctrl && ALT_KEYS.contains(key) => {
                if *pressed {
                    taken.push((*key, modifiers.shift));
                }
                false
            }
            _ => true,
        });
        if !taken.is_empty() {
            ctx.data_mut(|d| d.insert_temp(arrows_id().with("alt-keys"), taken));
        }
    }
    let Some(button) = ctx.data(|d| d.get_temp::<egui::Id>(arrows_id())) else { return };
    if ctx.memory(|m| m.focused()) != Some(button) {
        return;
    }
    let mut step = 0isize;
    raw.events.retain(|event| match event {
        egui::Event::Key { key: key @ (egui::Key::ArrowUp | egui::Key::ArrowDown), pressed, modifiers, .. } if modifiers.is_none() => {
            if *pressed {
                step += if *key == egui::Key::ArrowUp { -1 } else { 1 };
            }
            false
        }
        _ => true,
    });
    if step != 0 {
        ctx.data_mut(|d| d.insert_temp(arrows_id().with("step"), step.signum()));
    }
}

/// The accessible name of a message's menu and of the button that opens it.
fn actions_label(message: &Message) -> String {
    fmt(tl!("Message actions: {sender}, {text}"), &[("sender", &who(message)), ("text", &snippet(&message.body))])
}

fn more_id(message: &Message) -> egui::Id {
    egui::Id::unique("pingcraft-message-more").with(&message.id.0)
}

/// The message's "more" button drawn in its head this pass, which its menu hangs from.
fn more_button(ui: &Ui, message: &Message) -> Option<egui::Response> {
    (message.body != MessageBody::Deleted).then(|| ui.data(|d| d.get_temp::<egui::Response>(more_id(message)))).flatten()
}

/// The message's menu, craft-ui's `Menu`: it opens from the "more" button (click), or a right-click on the message or
/// its text. The quick reactions (recently used first) in one line, the picker, then what the user may do with it.
/// Each row's `&` marks the letter craft-ui's open menu runs it from, shown as its shortcut, the same keys a hovered
/// or focused message takes: R reply, C copy text, F forward, P pin, S select, I details, E edit, D delete; "+" is
/// shown for more reactions.
fn menu(ui: &mut Ui, message: &Message, cx: &Cx<'_>, out: &mut Out, more: &egui::Response, text_response: &egui::Response) -> Option<Act> {
    let mut act = None;
    let text = match &message.body {
        MessageBody::Text(text) => Some(text.clone()),
        _ => None,
    };
    let pinned = cx.pinned.contains(&message.id);
    let mut menu = Menu::new(actions_label(message)).opened_by(more, Trigger::Click).opened_by(text_response, Trigger::Context);
    let area = ui.data(|d| d.get_temp::<egui::Response>(more_id(message).with("area")));
    if let Some(area) = &area {
        menu = menu.opened_by(area, Trigger::Context);
    }
    // Whether the menu is open, for the hover bar: it hides while the menu shows, and the "more" button stays.
    ui.data_mut(|d| d.insert_temp(more_id(message).with("open"), false));
    menu.show(ui, |ui, _| {
        ui.data_mut(|d| d.insert_temp(more_id(message).with("open"), true));
        if message.can.react {
            // The quick reactions in one line, one stop for the keyboard (Left and Right move along it), each emoji
            // drawn by PingCraft's colour emoji face. Its name says whether it adds or takes away your reaction.
            let keys = crate::picker::quick_reactions(ui.ctx());
            let glyphs: Vec<emoji::EmojiGlyph> = keys.iter().map(|k| emoji::EmojiGlyph(drawn_key(k))).collect();
            let icons: Vec<MenuIcon<'_>> = keys
                .iter()
                .zip(&glyphs)
                .map(|(key, glyph)| MenuIcon::new(craft_ui::primitives::IconSpec::glyph(glyph), reaction_label(message, key)))
                .collect();
            if let Some(at) = MenuIconRow::new(tl!("Quick reactions"), &icons).show(ui).picked
                && let Some(key) = keys.get(at)
            {
                crate::picker::remember(ui.ctx(), key);
                out.push(Command::React { chat: cx.chat.clone(), message: message.id.clone(), key: key.clone() });
            }
            if MenuItem::new(tl!("More reactions…")).shortcut("+").show(ui).ran {
                act = Some(Act::ChooseReaction(message.id.clone()));
            }
            Divider::horizontal().show(ui);
        }
        if row(ui, tl!("&Reply"), message.can.reply) {
            act = Some(Act::Reply(message.id.clone()));
        }
        if let Some(text) = &text
            && row(ui, tl!("&Copy text"), true)
        {
            ui.ctx().copy_text(text.clone());
        }
        if row(ui, tl!("&Forward"), text.is_some() && message.state == SendState::Sent) {
            act = Some(Act::Forward(message.id.clone()));
        }
        if row(ui, if pinned { tl!("Un&pin") } else { tl!("&Pin in this chat") }, pinned || message.can.react) {
            out.push(Command::PinMessage { chat: cx.chat.clone(), message: message.id.clone(), pin: !pinned });
        }
        if row(ui, tl!("&Select"), true) {
            act = Some(Act::Select(message.id.clone()));
        }
        if row(ui, tl!("Deta&ils"), true) {
            act = Some(Act::Details(message.id.clone()));
        }
        if row(ui, tl!("&Edit"), message.can.edit && text.is_some()) {
            act = Some(Act::Edit(message.id.clone()));
        }
        if message.can.delete && row(ui, tl!("&Delete"), true) {
            act = Some(Act::Delete(message.id.clone()));
        }
    });
    act
}

/// One row of the message's menu: `label` with its `&` mnemonic, the letter it marks shown as the row's shortcut; left
/// out when the message does not allow it. Whether it ran.
fn row(ui: &mut Ui, label: &str, allowed: bool) -> bool {
    let letter = label.split('&').nth(1).and_then(|rest| rest.chars().next()).map(|c| c.to_uppercase().to_string());
    let mut item = MenuItem::new(label.to_owned());
    if let Some(letter) = letter {
        item = item.shortcut(letter);
    }
    allowed && item.show(ui).ran
}

/// The quoted original above a reply. Clicking it goes to the original.
fn quote_view(ui: &mut Ui, quote: &Quote, reply: &MessageId, presentation: EmojiPresentation) -> Option<Act> {
    let t = Tokens::get(ui.ctx());
    let text = snippet(&quote.body);
    let sender = if quote.sender.is_empty() { tl!("a message") } else { quote.sender.as_str() };
    let inner = egui::Frame::new().inner_margin(Margin { left: 10, right: 0, top: 2, bottom: 2 }).show(ui, |ui| {
        ui.set_max_width(420.0);
        ui.label(emoji::text(sender, t.label, t.accent_ink, presentation));
        ui.add(egui::Label::new(emoji::text(&text, t.label, t.muted, presentation)).truncate());
    });
    let rect = inner.response.rect;
    ui.painter().vline(rect.left() + 1.0, rect.y_range(), Stroke::new(2.0, t.line_strong));
    let response = ui.interact(rect, ui.scope_id().with(("quote", &reply.0)), Sense::click());
    let label = fmt(tl!("Reply to {sender}: {text}"), &[("sender", sender), ("text", &text)]);
    response.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, &label));
    if !response.clicked() {
        return None;
    }
    Some(match &quote.message {
        Some(id) => Act::Jump(id.clone()),
        None => Act::LoadOlder,
    })
}

/// The reactions under a message: one chip per emoji with its count, in the accent when the user is among them.
/// The reactions under a message: a click on one adds yours or takes it away; a right-click opens its menu (Jonas,
/// 2026-12-06): the same, or another reaction from the picker.
fn reactions(ui: &mut Ui, message: &Message, cx: &Cx<'_>, out: &mut Out) -> Option<Act> {
    use craft_ui::contract::Trigger;
    let mut act = None;
    // Whether a reaction's menu is open, for the hover bar (it hides) and the keys (they wait), as with the message's.
    let open_id = more_id(message).with("reaction-menu-open");
    ui.data_mut(|d| d.insert_temp(open_id, false));
    ui.horizontal_wrapped(|ui| {
        for reaction in &message.reactions {
            let shown = chip(ui, reaction, message.can.react, cx.emoji);
            if shown.clicked() {
                out.push(Command::React { chat: cx.chat.clone(), message: message.id.clone(), key: reaction.key.clone() });
            }
            if !message.can.react {
                continue;
            }
            let emoji = shown_key(&reaction.key);
            Menu::new(fmt(tl!("Reaction {emoji}"), &[("emoji", &emoji)])).opened_by(&shown, Trigger::Context).show(ui, |ui, _| {
                ui.data_mut(|d| d.insert_temp(open_id, true));
                let toggle = if reaction.mine {
                    fmt(tl!("Remove your {emoji} reaction"), &[("emoji", &emoji)])
                } else {
                    fmt(tl!("React with {emoji} too"), &[("emoji", &emoji)])
                };
                if MenuItem::new(toggle).show(ui).ran {
                    out.push(Command::React { chat: cx.chat.clone(), message: message.id.clone(), key: reaction.key.clone() });
                }
                if MenuItem::new(tl!("Another reaction…")).shortcut("+").show(ui).ran {
                    act = Some(Act::ChooseReaction(message.id.clone()));
                }
            });
        }
    });
    act
}

fn chip(ui: &mut Ui, reaction: &Reaction, enabled: bool, presentation: EmojiPresentation) -> egui::Response {
    let t = Tokens::get(ui.ctx());
    let shown = shown_key(&reaction.key);
    let count = reaction.by.len().max(1);
    let text = emoji::text(&format!("{} {count}", drawn_key(&reaction.key)), t.body, if reaction.mine { t.on_tint } else { t.ink }, presentation);
    let stroke = Stroke::new(1.0, if reaction.mine { t.accent_ink } else { t.line_strong });
    let fill = if reaction.mine { t.accent_tint } else { Color32::TRANSPARENT };
    let response = ui.add_enabled(enabled, egui::Button::new(text).fill(fill).stroke(stroke).corner_radius(t.radius_control));
    let mut names = reaction.by.iter().take(MAX_NAMES).cloned().collect::<Vec<_>>().join(", ");
    if reaction.by.len() > MAX_NAMES {
        names = fmt(tl!("{names} and {n} more"), &[("names", &names), ("n", &(reaction.by.len() - MAX_NAMES).to_string())]);
    }
    let label = fmt(tl!("Reaction {emoji} from {names}"), &[("emoji", &shown), ("names", &names)]);
    response.widget_info(|| {
        let mut info = egui::WidgetInfo::labeled(egui::Role::Button, enabled, &label);
        info.selected = Some(reaction.mine);
        info
    });
    response.on_hover_text(fmt(tl!("{names} reacted with {emoji}"), &[("names", &names), ("emoji", &shown)]))
}

fn body(ui: &mut Ui, body: &MessageBody, presentation: EmojiPresentation) -> egui::Response {
    let t = Tokens::get(ui.ctx());
    match body {
        MessageBody::Text(text) => ui.add(egui::Label::new(emoji::body(text, t.body, Color32::PLACEHOLDER, presentation)).wrap()),
        MessageBody::WaitingForKey => {
            egui::Frame::new()
                .corner_radius(t.radius_surface)
                .fill(t.sunken)
                .stroke(t.hairline())
                .inner_margin(Margin::same(14))
                .show(ui, |ui| {
                    ui.set_max_width(500.0);
                    ui.label(RichText::new(tl!("Waiting for the key to this message")).size(t.body));
                    note(ui, tl!("It was sent before this device could read it. It opens by itself once one of your other devices, or your key backup, shares the key."));
                })
                .response
        }
        MessageBody::Deleted => ui.label(RichText::new(tl!("Message deleted")).italics().size(t.body).color(t.muted)),
        MessageBody::Loading => ui.label(RichText::new("…").size(t.body).color(t.muted)),
        MessageBody::Unsupported(kind) => ui.label(RichText::new(unsupported(kind)).italics().size(t.body).color(t.muted)),
    }
}

/// Asks before deleting some of the user's messages.
pub fn delete_sheet(ctx: &egui::Context, messages: &[Message], cx: &Cx<'_>, chat_name: &str, out: &mut Out) -> bool {
    let mut close = false;
    let title = match messages {
        [_] => tl!("Delete this message?").to_owned(),
        _ => fmt(tl!("Delete {n} messages?"), &[("n", &messages.len().to_string())]),
    };
    let dismissed = crate::widgets::sheet(
        ctx,
        "delete-message",
        560.0,
        (&title, chat_name),
        |ui| {
            for message in messages.iter().take(5) {
                ui.label(emoji::text(&snippet(&message.body), Tokens::get(ui.ctx()).body, Color32::PLACEHOLDER, cx.emoji));
            }
            ui.label(
                RichText::new(tl!("They are deleted for everyone in this chat, and a “Message deleted” line stays in their place."))
                    .size(Tokens::get(ui.ctx()).body),
            );
            note(ui, tl!("PingCraft asks the network's bridge to delete them there too. Whether they disappear there depends on the network."));
        },
        |ui| {
            if button(ui, tl!("Cancel"), Kind::Secondary, true).clicked() {
                close = true;
            }
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if button(ui, tl!("Delete"), Kind::Danger, true).clicked() {
                    for message in messages {
                        out.push(Command::Delete { chat: cx.chat.clone(), message: message.id.clone() });
                    }
                    close = true;
                }
            });
        },
    );
    close |= dismissed;
    close
}

/// The selected messages as text, for the clipboard: "sender, time: text", one per line.
pub fn copy_lines(messages: &[&Message]) -> String {
    messages
        .iter()
        .map(|m| fmt(tl!("{sender}, {time}: {text}"), &[("sender", &who(m)), ("time", &crate::time::clock(m.at)), ("text", &full_text(&m.body))]))
        .collect::<Vec<_>>()
        .join("\n")
}

fn full_text(body: &MessageBody) -> String {
    match body {
        MessageBody::Text(text) => text.clone(),
        other => preview_text(other),
    }
}
