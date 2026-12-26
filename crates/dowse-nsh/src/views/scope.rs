//! Which repositories are searched: the selected tags as removable chips,
//! and a picker listing every tag.

use nsh_base::popover;
use nsh_core::Checked;
use nsh_core::prelude::*;

use super::Win;
use crate::ui::*;
use dowse::app::format;
use dowse::engine::facets::FacetKind;
use dowse::engine::repo::{self, BRANCH_GROUP};

/// How a tag reads on a chip: `owner: alice`, `branch: main`, `mirror`.
pub fn tag_label(tag: &str) -> String {
    match repo::tag_group(tag) {
        "" => tag.to_string(),
        group => format!("{group}: {}", tag_value(tag)),
    }
}

/// The part of a tag after its group key.
fn tag_value(tag: &str) -> &str {
    match repo::tag_group(tag) {
        "" => tag,
        group => &tag[group.len() + 1..],
    }
}

fn group_title(group: &str) -> String {
    match group {
        "" => "Tags".into(),
        BRANCH_GROUP => "Branch".into(),
        other => FacetKind::Tags(other.to_string()).title(),
    }
}

fn selected(win: Win) -> Vec<String> {
    win.get(|app| app.scope.tags().map(str::to_string).collect())
}

fn summary(win: Win) -> String {
    win.look(|app, cx| {
        let repos = app.repo_views(cx);
        let total = format::plural(repos.len(), "repository", "repositories");
        if app.scope.is_empty() {
            format!("Searching all {total}")
        } else {
            format!("Searching {} of {total}", app.in_scope(&repos).count())
        }
    })
}

pub fn bar(win: Win) -> impl IntoElement {
    row()
        .flex_none()
        .flex_wrap()
        .gap_2()
        .px_4()
        .min_h(px(36.))
        .py_1()
        .border_b_1()
        .border_color(theme::border())
        .child(
            text(move || summary(win))
                .text_sm()
                .text_color(theme::muted()),
        )
        .child(each(
            move || selected(win),
            |tag: &String| tag.clone(),
            move |tag, _| chip_of(win, tag.get_untracked()),
        ))
        .child(picker(win))
        .child(when(
            move || !win.get(|app| app.scope.is_empty()),
            move || link_button("Clear", move || win.act(|app, cx| app.clear_scope(cx))).text_xs(),
        ))
}

fn chip_of(win: Win, tag: String) -> impl IntoElement {
    let label = tag_label(&tag);
    row()
        .role(AccessibilityRole::Button)
        .label(format!("Remove {label} from scope"))
        .gap_1()
        .pl_2()
        .pr(px(6.))
        .py(px(2.))
        .rounded_full()
        .bg(theme::accent())
        .cursor_pointer()
        .hover(|s| s.opacity(0.8))
        .on_press(move || win.act(|app, cx| app.toggle_scope_tag(&tag, cx)))
        .tooltip(tip("Remove from scope"))
        .child(text(label).text_xs().text_color(theme::accent_foreground()))
        .child(icon(Icon::Close, 12.).tint_color(theme::accent_foreground()))
}

type Catalog = Vec<(String, Vec<(String, usize)>)>;

fn picker(win: Win) -> impl IntoElement {
    popover()
        .offset(px(4.))
        .align(Align::Start)
        .trigger(menu_trigger(
            Kind::Ghost,
            Scale::Small,
            Some(Icon::Tag),
            Some(IntoReactive::into_reactive(move || {
                if win.get(|app| app.scope.is_empty()) {
                    "Narrow by tag"
                } else {
                    "Tags"
                }
            })),
            false,
        ))
        .child(
            view()
                .w(px(300.))
                .max_h(px(440.))
                .p_2()
                .rounded(theme::RADIUS_LARGE)
                .border_1()
                .border_color(theme::border())
                .bg(theme::popover())
                .shadow_lg()
                .child(region(
                    move || {
                        win.look(|app, cx| {
                            let repos = app.repo_views(cx);
                            repo::tag_catalog(repos.iter().map(|repo| &*repo.info))
                        })
                    },
                    move |catalog| options(win, catalog),
                )),
        )
}

fn options(win: Win, catalog: Catalog) -> AnyElement {
    if catalog.is_empty() {
        return view()
            .gap_2()
            .p_1()
            .child(text("No tags yet.").text_sm())
            .child(
                text("Tag repositories on the Repositories page, e.g. mirror, dev or owner:alice.")
                    .text_sm()
                    .text_color(theme::muted()),
            )
            .into_element();
    }
    let groups = catalog.into_iter().map(|(group, tags)| {
        view()
            .gap(px(2.))
            .child(section_title(group_title(&group)).px_2().pt_1())
            .children(
                tags.into_iter()
                    .map(|(tag, count)| option(win, tag, count))
                    .collect::<Vec<_>>(),
            )
    });
    scroll()
        .max_h(px(422.))
        .child(
            view().gap_2().children(groups.collect::<Vec<_>>()).child(
                note("Tags in one group are alternatives; groups narrow each other.").px_2(),
            ),
        )
        .into_element()
}

fn option(win: Win, tag: String, count: usize) -> impl IntoElement {
    let (shown, ticked, toggled) = (tag.clone(), tag.clone(), tag);
    let checked = computed(move || win.get(|app| app.scope.contains(&ticked)));
    row()
        .role(AccessibilityRole::Checkbox)
        .label(tag_label(&shown))
        .accessibility_state(move || AccessibilityState {
            checked: Some(if checked.get() {
                Checked::True
            } else {
                Checked::False
            }),
            ..Default::default()
        })
        .gap_2()
        .px_2()
        .py_1()
        .rounded(theme::RADIUS)
        .cursor_pointer()
        .hover(|s| s.bg(theme::accent()))
        .on_press(move || win.act(|app, cx| app.toggle_scope_tag(&toggled, cx)))
        .child(view().w(px(16.)).flex_none().child(when(
            move || checked.get(),
            || icon(Icon::Check, 14.).tint_color(theme::foreground()),
        )))
        .child(line(tag_value(&shown).to_string()).flex_1().text_sm())
        .child(note(format::plural(count, "repo", "repos")).flex_none())
}

/// A small title over a group of rows.
pub fn section_title(title: String) -> Text {
    note(title.to_uppercase()).font_weight(FontWeight::SEMIBOLD)
}
