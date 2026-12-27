//! Input boxes over the text the state owns.

use nsh_base::input;
use nsh_core::prelude::*;

use super::Win;
use super::ui::*;
use crate::entity::{act, look};
use crate::state::devtools;
use crate::state::field::TextField;

/// Which of the state's texts a box shows.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PropEnum)]
pub enum FieldName {
    /// The active tab's query.
    #[default]
    Search,
    /// The active tab's path filter.
    Path,
    /// Filters the workspace's repositories.
    Repositories,
    /// Tags for the repositories selected.
    BulkTags,
    /// Tags for the repository `item`.
    Tags,
    /// Whose GitHub repositories to list.
    Owner,
    /// Filters the GitHub repositories listed.
    Remotes,
    /// Where clones go.
    Destination,
    /// Tags for the clones.
    CloneTags,
    /// Filters the log, in the developer tools.
    Log,
}

/// How large a box is.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PropEnum)]
pub enum FieldSize {
    Small,
    Medium,
}

/// The props of [`Field`].
#[derive(Debug, Clone, PartialEq, Props)]
pub struct FieldProps {
    /// The window's number; the developer tools' is 0.
    pub window: Prop<u32>,
    /// Which text it shows.
    pub of: Prop<FieldName>,
    /// The repository whose tags it takes.
    pub item: Prop<Option<SharedString>>,
    /// What to type, which is also the box's name.
    pub placeholder: Prop<SharedString>,
    /// An icon before the text.
    pub icon: Prop<Option<Icon>>,
    /// How large it is (small when left out).
    #[prop(default = FieldSize::Small)]
    pub size: Prop<FieldSize>,
    /// Show a button that empties the box while there is text.
    #[prop(default = false)]
    pub clearable: Prop<bool>,
    /// Take no text.
    #[prop(default = false)]
    pub disabled: Prop<bool>,
    /// Controls after the text.
    pub children: Prop<Children>,
}

/// The text a box shows and what it tells the state.
#[derive(Clone)]
struct Source {
    of: FieldName,
    window: u32,
    item: Option<SharedString>,
}

impl Source {
    fn text(&self) -> Option<TextField> {
        if self.of == FieldName::Log {
            return look(|cx| Some(devtools::current(cx)?.get(|tools| tools.filter.clone())));
        }
        Win::open(self.window)?.get(|app| {
            let manager = &app.manager;
            Some(match self.of {
                FieldName::Search => app.tab().search_input.clone(),
                FieldName::Path => app.tab().path_input.clone(),
                FieldName::Repositories => manager.filter.clone(),
                FieldName::BulkTags => manager.bulk_tags.clone(),
                FieldName::Tags => app.tag_inputs.get(self.item.as_deref()?)?.clone(),
                FieldName::Owner => manager.github.owner.clone(),
                FieldName::Remotes => manager.github.filter.clone(),
                FieldName::Destination => manager.github.destination.clone(),
                FieldName::CloneTags => manager.github.tags.clone(),
                FieldName::Log => return None,
            })
        })
    }

    /// After the text changed, by typing or clearing.
    fn changed(&self) {
        if self.of == FieldName::Log {
            act(|cx| {
                if let Some(tools) = devtools::current(cx) {
                    tools.update(cx, |tools, cx| tools.refilter(cx));
                }
            });
            return;
        }
        let Some(win) = Win::open(self.window) else {
            return;
        };
        match self.of {
            FieldName::Search | FieldName::Path => win.act(|app, cx| app.query_typed(cx)),
            FieldName::Remotes => win.act(|app, cx| app.refilter_github(cx)),
            _ => {}
        }
    }

    fn submitted(&self) {
        let Some(win) = Win::open(self.window) else {
            return;
        };
        match self.of {
            FieldName::Search | FieldName::Path => win.act(|app, cx| app.query_submitted(cx)),
            FieldName::BulkTags => win.act(|app, cx| app.apply_bulk_tags(cx)),
            FieldName::Owner => win.act(|app, cx| app.load_github(cx)),
            FieldName::Tags => self.save_tags(),
            _ => {}
        }
    }

    fn left(&self) {
        if self.of == FieldName::Tags {
            self.save_tags();
        }
    }

    fn save_tags(&self) {
        if let (Some(win), Some(id)) = (Win::open(self.window), &self.item) {
            win.act(|app, cx| app.save_typed_tags(id, cx));
        }
    }
}

/// An input box over one of the app's texts, with an icon before the text
/// and controls after it. Each search tab has a text of its own, so what is
/// selected in one stays out of the others.
#[component]
pub fn Field(props: FieldProps) -> impl IntoElement {
    let (glyph, children) = (props.icon.get_untracked(), props.children);
    let size = props.size.get_untracked();
    let source = Source {
        of: props.of.get_untracked(),
        window: props.window.get_untracked(),
        item: props.item.get_untracked(),
    };
    let shown = source.clone();
    let text = region(
        move || shown.text(),
        move |field| field.map(|field| editor(&props, size, source.clone(), &field)),
    );
    view()
        .flex_row()
        .items_center()
        .w_full()
        .h(px(match size {
            FieldSize::Small => 30.,
            FieldSize::Medium => 32.,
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
        .child(text)
        .child(children)
}

/// The text itself, and the button that empties it.
fn editor(props: &FieldProps, size: FieldSize, source: Source, field: &TextField) -> View {
    let box_ref = element_ref();
    {
        let field = field.clone();
        effect(move || {
            if field.take_focus_request() {
                // Once the box is on screen, which it is not yet when this
                // first runs.
                nsh_core::element::after_render(move || box_ref.focus());
            }
        });
    }
    let value = field.signal();
    let source = stored(source);
    let set = move |new: &str| {
        if value.with_untracked(|old| old == new) {
            return;
        }
        value.set(new.to_string());
        source.with(|source| source.changed());
    };
    let (entered, left) = (field.clone(), field.clone());
    let placeholder = props.placeholder;
    let editor = input()
        .element_ref(&box_ref)
        .flex_1()
        .min_w_0()
        .h_full()
        .value(move || value.get())
        .on_change(move |text: &str| set(text))
        .on_submit(move |_: &str| source.with(|source| source.submitted()))
        .on_focus(move || entered.set_focused(true))
        .on_blur(move || {
            left.set_focused(false);
            source.with(|source| source.left());
        })
        .placeholder(move || placeholder.get().to_string())
        .placeholder_color(|| color(theme::muted()))
        .label(move || placeholder.get())
        .submit_behavior(SubmitBehavior::Submit)
        .text_color(theme::foreground())
        .text_size(px(match size {
            FieldSize::Small => 13.,
            FieldSize::Medium => 14.,
        }))
        .disabled(props.disabled);
    let clear = props.clearable.get_untracked().then(|| {
        when(
            move || value.with(|value| !value.is_empty()),
            move || {
                icon_button(Icon::Close, "Clear", move || {
                    set("");
                    box_ref.focus();
                })
            },
        )
    });
    row()
        .flex_1()
        .min_w_0()
        .h_full()
        .gap(px(6.))
        .child(editor)
        .children(clear)
}
