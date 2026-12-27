//! The window's side of repositories: which ones it uses, their tag inputs,
//! and the search scope. The repositories themselves live in the shared
//! [`RepoHub`].

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::Arc;

use crate::state::app::SearchApp;
use crate::state::field::TextField;
use crate::state::hub::{IndexJob, RepoView};
use crate::state::work::act;
use crate::state::{hub, windows};
use dowse_core::engine::repo::{self, RepoInfo};
use dowse_core::engine::search::SearchSource;

impl SearchApp {
    // ----- membership ----------------------------------------------------------

    /// Use exactly the repositories `ids`, in that order: acquire the new ones
    /// before releasing the old, so repositories in both stay open.
    pub fn set_members(self, ids: Vec<String>) {
        let mut members: Vec<String> = Vec::new();
        for id in ids {
            if !members.contains(&id) {
                members.push(id);
            }
        }
        let old = self.members.get();
        self.members.set(members.clone());
        for id in members.iter().filter(|id| !old.contains(id)) {
            hub().acquire(id);
        }
        for id in old.iter().filter(|id| !members.contains(id)) {
            hub().release(id);
        }
        self.prefer_scope();
    }

    /// Add every repository found at `paths` (see [`repo::discover`]).
    pub fn add_repositories(self, paths: Vec<PathBuf>) {
        let ids = match hub().register(&paths, true) {
            Ok(ids) => ids,
            Err(error) => {
                self.notify_error(format!("Could not save repositories: {error:#}"));
                return;
            }
        };
        let mut members = self.members.get();
        let added: Vec<String> = ids.into_iter().filter(|id| !members.contains(id)).collect();
        if added.is_empty() {
            self.notify_info("Those repositories are already in this workspace.");
            return;
        }
        let message = match added.as_slice() {
            [one] => format!("Added {one}"),
            many => format!("Added {} repositories", many.len()),
        };
        members.extend(added);
        self.set_members(members);
        self.sync_tag_inputs();
        self.persist_members();
        self.notify_info(message);
    }

    /// Add repositories that just joined the library, such as finished
    /// clones, without a notification each.
    pub fn adopt_repositories(self, ids: Vec<String>) {
        let mut members = self.members.get();
        let added: Vec<String> = ids.into_iter().filter(|id| !members.contains(id)).collect();
        if added.is_empty() {
            return;
        }
        members.extend(added);
        self.set_members(members);
        self.sync_tag_inputs();
        self.persist_members();
        self.schedule_search(true);
    }

    pub fn prompt_for_repositories(self) {
        self.spawn(async move {
            let paths = crate::system::pick_folders("Add").await;
            if !paths.is_empty() {
                act(|| self.add_repositories(paths));
            }
        });
    }

    /// Take a repository out of this workspace. Its index and tags are kept.
    pub fn remove_repository(self, id: &str) {
        self.remove_ids(&[id.to_string()]);
    }

    /// Take the repositories at `paths` out of this workspace: each folder,
    /// and the repositories directly inside it.
    pub fn remove_folders(self, paths: &[PathBuf]) {
        let mut ids: Vec<String> = Vec::new();
        for path in paths {
            let mut folders = vec![path.clone()];
            if path.is_dir() {
                folders.extend(repo::discover(path));
            }
            ids.extend(
                folders
                    .iter()
                    .map(|folder| repo::identity(folder).to_string_lossy().into_owned()),
            );
        }
        let members = self.members.get();
        let removed = ids.iter().filter(|id| members.contains(id)).count();
        if removed == 0 {
            self.notify_info("Those repositories are not in this workspace.");
            return;
        }
        self.remove_ids(&ids);
        self.notify_info(format!(
            "Removed {}",
            dowse_core::app::format::plural(removed, "repository", "repositories")
        ));
    }

    pub fn remove_ids(self, ids: &[String]) {
        let mut members = self.members.get();
        let count = members.len();
        members.retain(|member| !ids.contains(member));
        if members.len() == count {
            return;
        }
        self.set_members(members);
        self.sync_tag_inputs();
        self.persist_members();
        self.schedule_search(false);
    }

    /// Let go of every repository, as the window closes.
    pub fn release_repositories(self) {
        for id in self.members.get() {
            hub().release(&id);
        }
        self.members.set(Vec::new());
    }

    // ----- reading -------------------------------------------------------------

    /// The window's repositories, sorted by name.
    pub fn repo_views(self) -> Vec<RepoView> {
        self.members.with(|members| hub().views(members))
    }

    /// The repositories the scope includes, sorted by name.
    pub fn views_in_scope(self) -> Vec<RepoView> {
        let mut views = self.repo_views();
        self.scope
            .with(|scope| views.retain(|view| scope.includes(&view.info)));
        views
    }

    fn in_scope_ids(self) -> Vec<String> {
        let mut ids = self.members.get();
        ids.retain(|id| self.scope_includes(id));
        ids
    }

    fn scope_includes(self, id: &str) -> bool {
        hub()
            .info(id)
            .is_some_and(|info| self.scope.with(|scope| scope.includes(&info)))
    }

    /// Whether searches in this window read the repository.
    fn is_searched(self, id: &str) -> bool {
        self.members
            .with(|members| members.iter().any(|member| member == id))
            && self.scope_includes(id)
    }

    /// What a search over the current scope reads, and whether some
    /// repository in scope is still loading.
    pub fn search_sources(self) -> (Vec<SearchSource>, bool) {
        hub().search_sources(&self.in_scope_ids())
    }

    // ----- what the hub tells every window ---------------------------------------

    /// The repository's index is about to be replaced: stop the searches
    /// reading it. One in the current tab runs again once the new index
    /// loads; tabs in the background search again when shown.
    pub fn release_corpus(self, id: &str) {
        if !self.is_searched(id) {
            return;
        }
        let active = self.tab();
        for tab in self.tabs.get() {
            if tab.search.is_taken() {
                tab.search.stop();
                tab.stale.with(|stale| *stale |= tab != active);
            }
        }
    }

    /// The repository's files changed hands: search them if this window does.
    pub fn search_again_over(self, id: &str) {
        if self.is_searched(id) {
            self.schedule_search(true);
        }
    }

    /// Tags, branches or schedules of some repositories changed.
    pub fn repositories_described(self) {
        if self.members.with(|members| !members.is_empty()) {
            self.sync_tag_inputs();
            self.prefer_scope();
            self.schedule_search(true);
        }
    }

    // ----- tags ------------------------------------------------------------------

    /// Give every repository a tag input, and show tags changed elsewhere in
    /// inputs nobody is typing in.
    pub fn sync_tag_inputs(self) {
        let infos: Vec<Arc<RepoInfo>> = self
            .members
            .with(|members| members.iter().filter_map(|id| hub().info(id)).collect());
        let mut fields = self.tag_inputs.get();
        fields.retain(|id, _| infos.iter().any(|info| &info.id == id));
        for info in infos {
            let text = info.tags.join(" ");
            match fields.get(&info.id) {
                Some(field) => {
                    let current = repo::parse_tags(&field.value());
                    if !field.is_focused() && current != info.tags {
                        field.set(text);
                    }
                }
                None => {
                    let field = self.owner.run(|| TextField::new(text));
                    fields.insert(info.id.clone(), field);
                }
            }
        }
        self.tag_inputs.set(fields);
    }

    pub fn tag_input(self, id: &str) -> Option<TextField> {
        self.tag_inputs.with(|fields| fields.get(id).copied())
    }

    /// Save the tags typed for the repository `id`.
    pub fn save_typed_tags(self, id: &str) {
        let Some(field) = self.tag_input(id) else {
            return;
        };
        let tags = repo::parse_tags(&field.value());
        field.set(tags.join(" "));
        if let Err(error) = hub().set_tags(id, tags) {
            self.notify_error(format!("Could not save repositories: {error:#}"));
        }
    }

    // ----- scope -----------------------------------------------------------------

    pub fn toggle_scope_tag(self, tag: &str) {
        self.scope.update(|scope| scope.toggle(tag));
        self.scope_changed();
    }

    pub fn clear_scope(self) {
        self.scope.update(|scope| scope.clear());
        self.scope_changed();
    }

    fn scope_changed(self) {
        windows().save();
        self.prefer_scope();
        self.schedule_search(false);
    }

    /// Have the repositories this window searches indexed first.
    pub fn prefer_scope(self) {
        hub().prefer(self.in_scope_ids());
    }

    /// Do `job` to the index of every repository in scope.
    pub fn queue_scope_indexes(self, job: IndexJob) {
        self.index_repos(&self.in_scope_ids(), job);
    }
}

/// Tag inputs by repository id.
pub type TagInputs = HashMap<String, TextField>;
