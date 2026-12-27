// What dowse is, and which.
import { Icon, Shell } from "dowse-native";
import { Text, View } from "nsh";
import { about } from "../about";
import { useState } from "../search/state";
import { Button, IconButton } from "../ui/button";

export function About() {
  const { run } = useState();
  return (
    <View class="relative items-center gap-2 px-4 py-6">
      <View class="absolute right-2 top-2">
        <IconButton icon="close" label="Close" onPress={() => run("closeDialog")} />
      </View>
      <Icon name="dowse" size={56} class="tint-foreground" />
      <Text class="pt-2 text-xl font-semibold">dowse</Text>
      <Text class="text-sm text-muted-foreground">{`Version ${about.version}, nsh edition`}</Text>
      <Text class="max-w-[300px] text-center text-sm text-muted-foreground">
        {about.description}
      </Text>
      <View class="pt-2">
        <Button icon="github" onPress={() => Shell.browse(about.repository)}>
          dowse on GitHub
        </Button>
      </View>
    </View>
  );
}
