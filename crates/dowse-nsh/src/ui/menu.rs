//! Menus that open from a button.

use std::rc::Rc;

use nsh_base::{MenuElement, menu, menu_item, menu_separator, submenu};
use nsh_core::element::StyleRefinement;
use nsh_core::prelude::*;

use super::{Icon, icon, theme};

fn popup(style: StyleRefinement) -> StyleRefinement {
    style
        .p_1()
        .rounded(theme::RADIUS_LARGE)
        .border_1()
        .border_color(theme::border())
        .bg(theme::popover())
        .shadow_lg()
}

/// A menu opened by `trigger`, `width` points wide or wider.
pub fn dropdown(trigger: impl IntoElement, width: f32, entries: Vec<AnyElement>) -> MenuElement {
    menu()
        .offset(px(4.))
        .popup_style(move |s| popup(s).min_w(px(width)))
        .trigger(trigger)
        .children(entries)
}

/// One row of a menu. It reads what it shows while the menu is open, so a
/// menu made once stays right.
pub struct Entry {
    label: Reactive<SharedString>,
    glyph: Option<Icon>,
    shortcut: Option<String>,
    checked: Option<Rc<dyn Fn() -> bool>>,
    disabled: Reactive<bool>,
    run: Box<dyn Fn()>,
}

pub fn entry(label: impl IntoReactive<SharedString>, run: impl Fn() + 'static) -> Entry {
    Entry {
        label: label.into_reactive(),
        glyph: None,
        shortcut: None,
        checked: None,
        disabled: Reactive::Static(false),
        run: Box::new(run),
    }
}

impl Entry {
    pub fn icon(mut self, glyph: Icon) -> Self {
        self.glyph = Some(glyph);
        self
    }

    pub fn shortcut(mut self, shortcut: Option<String>) -> Self {
        self.shortcut = shortcut;
        self
    }

    pub fn checked(mut self, checked: impl Fn() -> bool + 'static) -> Self {
        self.checked = Some(Rc::new(checked));
        self
    }

    pub fn disabled(mut self, disabled: impl IntoReactive<bool>) -> Self {
        self.disabled = disabled.into_reactive();
        self
    }
}

fn row<S: Styled>(row: S) -> S {
    row.flex_row()
        .items_center()
        .gap_2()
        .px_2()
        .min_h(px(28.))
        .rounded(theme::RADIUS)
}

impl IntoElement for Entry {
    fn into_element(self) -> AnyElement {
        let run = self.run;
        let item = row(menu_item())
            .hover(|s| s.bg(theme::accent()))
            .focus(|s| s.bg(theme::accent()))
            .disabled(self.disabled)
            .disabled_style(|s| s.opacity(0.45))
            .on_select(run)
            .children(
                self.glyph
                    .map(|glyph| icon(glyph, 16.).tint_color(theme::muted())),
            )
            .child(
                text(self.label)
                    .flex_1()
                    .number_of_lines(1)
                    .text_sm()
                    .text_color(theme::foreground()),
            )
            .children(self.shortcut.map(|keys| {
                text(keys)
                    .flex_none()
                    .pl_4()
                    .text_xs()
                    .text_color(theme::muted())
            }));
        match self.checked {
            Some(checked) => {
                let shown = checked.clone();
                item.checked(move || Some(checked()))
                    .child(view().w(px(16.)).flex_none().child(when(
                        move || shown(),
                        || icon(Icon::Check, 16.).tint_color(theme::foreground()),
                    )))
                    .into_element()
            }
            None => item.into_element(),
        }
    }
}

/// A menu that opens beside its row.
pub fn nested(label: &'static str, entries: Vec<AnyElement>) -> AnyElement {
    submenu()
        .trigger(
            row(view())
                .hover(|s| s.bg(theme::accent()))
                .child(
                    text(label)
                        .flex_1()
                        .text_sm()
                        .text_color(theme::foreground()),
                )
                .child(icon(Icon::ChevronRight, 14.).tint_color(theme::muted())),
        )
        .children(entries)
        .into_element()
}

pub fn separator() -> AnyElement {
    menu_separator()
        .h(px(1.))
        .my_1()
        .bg(theme::border())
        .into_element()
}

/// A title over the rows below it.
pub fn heading(label: impl IntoReactive<SharedString>) -> AnyElement {
    text(label)
        .px_2()
        .py_1()
        .text_xs()
        .font_weight(FontWeight::SEMIBOLD)
        .text_color(theme::muted())
        .into_element()
}
