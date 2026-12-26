//! Input boxes over a [`TextField`].

use nsh_base::input;
use nsh_core::prelude::*;

use super::{Icon, Scale, icon, icon_button, theme};
use crate::state::field::TextField;

/// An input box, with an icon before the text and controls after it.
pub struct FieldBox {
    field: TextField,
    placeholder: &'static str,
    size: Scale,
    glyph: Option<Icon>,
    clearable: bool,
    disabled: Reactive<bool>,
    suffix: Vec<AnyElement>,
    on_change: Option<Box<dyn Fn()>>,
    on_submit: Option<Box<dyn Fn()>>,
    on_blur: Option<Box<dyn Fn()>>,
}

pub fn field(field: &TextField, placeholder: &'static str) -> FieldBox {
    FieldBox {
        field: field.clone(),
        placeholder,
        size: Scale::Small,
        glyph: None,
        clearable: false,
        disabled: Reactive::Static(false),
        suffix: Vec::new(),
        on_change: None,
        on_submit: None,
        on_blur: None,
    }
}

impl FieldBox {
    pub fn size(mut self, size: Scale) -> Self {
        self.size = size;
        self
    }

    pub fn icon(mut self, glyph: Icon) -> Self {
        self.glyph = Some(glyph);
        self
    }

    /// Show a button that empties the box while there is text.
    pub fn clearable(mut self) -> Self {
        self.clearable = true;
        self
    }

    pub fn disabled(mut self, disabled: impl IntoReactive<bool>) -> Self {
        self.disabled = disabled.into_reactive();
        self
    }

    pub fn suffix(mut self, control: impl IntoElement) -> Self {
        self.suffix.push(control.into_element());
        self
    }

    /// After the text changed, by typing or clearing.
    pub fn on_change(mut self, f: impl Fn() + 'static) -> Self {
        self.on_change = Some(Box::new(f));
        self
    }

    pub fn on_submit(mut self, f: impl Fn() + 'static) -> Self {
        self.on_submit = Some(Box::new(f));
        self
    }

    pub fn on_blur(mut self, f: impl Fn() + 'static) -> Self {
        self.on_blur = Some(Box::new(f));
        self
    }
}

impl IntoElement for FieldBox {
    fn into_element(self) -> AnyElement {
        let Self {
            field,
            placeholder,
            size,
            glyph,
            clearable,
            disabled,
            suffix,
            on_change,
            on_submit,
            on_blur,
        } = self;
        let box_ref = element_ref();
        {
            let field = field.clone();
            effect(move || {
                if field.take_focus_request() {
                    // Once the box is on screen, which it is not yet when
                    // this first runs.
                    nsh_core::element::after_render(move || box_ref.focus());
                }
            });
        }
        let value = field.signal();
        let changed = stored(on_change);
        let set = move |new: &str| {
            if value.with_untracked(|old| old == new) {
                return;
            }
            value.set(new.to_string());
            changed.with(|f| {
                if let Some(f) = f {
                    f()
                }
            });
        };
        let (entered, left) = (field.clone(), field.clone());
        let editor = input()
            .element_ref(&box_ref)
            .flex_1()
            .min_w_0()
            .h_full()
            .value(move || value.get())
            .on_change(move |text: &str| set(text))
            .on_submit(move |_: &str| {
                if let Some(f) = &on_submit {
                    f()
                }
            })
            .on_focus(move || entered.set_focused(true))
            .on_blur(move || {
                left.set_focused(false);
                if let Some(f) = &on_blur {
                    f()
                }
            })
            .placeholder(placeholder)
            .placeholder_color(|| color(theme::muted()))
            .label(placeholder)
            .submit_behavior(SubmitBehavior::Submit)
            .text_color(theme::foreground())
            .disabled(disabled);
        let editor = match size {
            Scale::Small => editor.text_size(px(13.)),
            Scale::Medium => editor.text_size(px(14.)),
        };
        let clear = clearable.then(|| {
            when(
                move || value.with(|value| !value.is_empty()),
                move || {
                    icon_button(Icon::Close, Scale::Small, "Clear", move || {
                        set("");
                        box_ref.focus();
                    })
                },
            )
        });
        view()
            .flex_row()
            .items_center()
            .w_full()
            .h(px(match size {
                Scale::Small => 30.,
                Scale::Medium => 32.,
            }))
            .gap(px(6.))
            .pl(px(8.))
            .pr(px(4.))
            .rounded(theme::RADIUS)
            .border_1()
            .border_color(theme::input())
            .bg(theme::background())
            .focus_within(|s| s.border_color(theme::ring()))
            .children(glyph.map(|glyph| icon(glyph, 14.).tint_color(theme::muted())))
            .child(editor)
            .children(clear)
            .children(suffix)
            .into_element()
    }
}
