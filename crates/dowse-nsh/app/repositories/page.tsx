// The repositories page: the workspace's repositories, to filter, select and
// act on; an owner's GitHub repositories, to clone; the background tasks; and
// settings.
import { Icon, type PageLook, Repositories, Search, type Section } from "dowse-native";
import { computed, type JSX, Text, View } from "nsh";
import { useState } from "../search/state";
import { shortcut } from "../shortcuts";
import { Trigger } from "../ui/button";
import { Live } from "../ui/live";
import { type Choice, Note, Segmented } from "../ui/marks";
import { Dropdown, Entry } from "../ui/menu";
import { GithubSection } from "./github";
import { SettingsSection } from "./settings";
import { TasksSection } from "./tasks";
import { WorkspaceSection } from "./workspace";

const PAGE = "mx-auto w-full max-w-[1180px]";

const SECTIONS: Record<Section, () => JSX.Element> = {
  workspace: WorkspaceSection,
  gitHub: GithubSection,
  tasks: TasksSection,
  settings: SettingsSection,
};

export function RepositoriesPage() {
  const { window } = useState();
  return (
    <Live of={() => Repositories.page(window)}>
      {(look) => {
        const section = computed(() => look().section);
        const shown = (section: Section) => {
          const Shown = SECTIONS[section];
          return <Shown />;
        };
        return (
          <View class="min-h-0 flex-1">
            <Header look={look()} />
            <View class={`min-h-0 flex-1 ${PAGE}`}>{shown(section())}</View>
          </View>
        );
      }}
    </Live>
  );
}

function Header(props: { look: PageLook }) {
  const { window, run } = useState();
  const sections = (): Choice<Section>[] => [
    {
      value: "workspace",
      icon: "folderGit2",
      label: `Workspace · ${props.look.repositories}`,
    },
    { value: "gitHub", icon: "github", label: "GitHub" },
    {
      value: "tasks",
      icon: "listChecks",
      label: props.look.tasks > 0 ? `Tasks · ${props.look.tasks}` : "Tasks",
    },
    { value: "settings", icon: "settings", label: "Settings" },
  ];
  return (
    <View class="w-full flex-none border-b border-border">
      <View class={`flex-row items-center gap-4 px-6 py-3 ${PAGE}`}>
        <View class="gap-0.5">
          <Text class="text-lg font-semibold">Repositories</Text>
          <View class="flex-row items-center gap-1">
            <Icon name="layers" size={12} class="tint-muted-foreground" />
            <Note>{props.look.workspace}</Note>
          </View>
        </View>
        <Segmented
          choices={sections()}
          selected={props.look.section}
          onChoose={(section) => Search.showSection(window, section)}
        />
        <View class="flex-1" />
        <Dropdown
          width={230}
          trigger={
            <Trigger kind="primary" icon="plus" caret>
              Add
            </Trigger>
          }
        >
          <Entry
            icon="folderOpen"
            label="Add Folders…"
            shortcut={shortcut("addRepository")}
            onSelect={() => run("addRepository")}
          />
          <Entry
            icon="github"
            label="Clone from GitHub…"
            onSelect={() => Search.showSection(window, "gitHub")}
          />
        </Dropdown>
      </View>
    </View>
  );
}
