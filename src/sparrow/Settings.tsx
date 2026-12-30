import { Code, ExternalLink } from "lucide-react";
import type { ReactNode } from "react";
import { bridge, isDemo, previewUpdater } from "@/bridge";
import { Button } from "@/components/ui/button";
import { Tabs, TabsContent, TabsList, TabsTrigger } from "@/components/ui/tabs";
import { edition } from "@/edition";
import type { ThemeStore } from "@/lib/theme";
import { cn } from "@/lib/utils";
import { Legal, WidgetSettingsTab, openAppFolder, useSettingsTab } from "@/screens/Settings";
import { ThemeFileTools, ThemesTab } from "@/screens/Themes";
import { ChoiceRow, IconButton, SettingRow, SwitchRow, type ScreenProps } from "@/shared";
import { SparrowScreen, column, unboxed } from "@/sparrow/Screen";

function Tab({ value, children }: { value: string; children: ReactNode }) {
  return <TabsTrigger value={value} className="h-8 w-full flex-none justify-start rounded-none px-3 font-normal after:right-auto! after:left-0 data-active:font-medium"><span className="truncate">{children}</span></TabsTrigger>;
}

/** Sparrow's settings, with a list of tabs beside them. Multi Roblox is on Home and in the status bar instead. */
export function SparrowSettings({ themes, widgetId, ...props }: ScreenProps & { themes: ThemeStore; widgetId?: string }) {
  const { state, navigate, notify, patchSettings } = props;
  const { settings } = state;
  const { tab, setTab, widgets } = useSettingsTab(state, widgetId);
  return <SparrowScreen title="Settings" className={column} iconTools={tab === "themes" && <>
    <ThemeFileTools notify={notify} done={props.done} confirm={props.confirm} themes={themes} />
    <IconButton label="Custom CSS" className="text-muted-foreground" onClick={() => navigate("/settings/css")}><Code /></IconButton>
  </>}>
    <Tabs orientation="vertical" value={tab} onValueChange={setTab} className="items-start gap-8">
      <TabsList variant="line" aria-label="Settings" className="sticky top-13 w-36 shrink-0 gap-0 p-0">
        <Tab value="general">General</Tab>
        <Tab value="themes">Themes</Tab>
        <Tab value="about">About</Tab>
        {widgets.map((widget) => <Tab key={widget.id} value={`widget:${widget.id}`}>{widget.name}</Tab>)}
      </TabsList>

      <TabsContent value="general" className={cn("min-w-0 divide-y", unboxed)}>
        <SwitchRow title="Launch at startup" checked={settings.openOnLaunch} change={(value) => void patchSettings("openOnLaunch", value)} />
        <SwitchRow title="Run in background" description="Closing the window keeps the app running in the system tray or menu bar." checked={settings.runInBackground} change={(value) => void patchSettings("runInBackground", value)} />
        <SwitchRow title="Always on top" checked={settings.alwaysOnTop} change={(value) => void patchSettings("alwaysOnTop", value)} />
        <ChoiceRow title="Sidebar position" value={settings.sidebarPosition} options={[{ value: "left", label: "Left" }, { value: "right", label: "Right" }]} change={(value) => void patchSettings("sidebarPosition", value)} />
        <SwitchRow title="Show animations" checked={settings.showAnimations} change={(value) => void patchSettings("showAnimations", value)} />
        <SwitchRow title="Ignore system reduced motion" checked={settings.ignoreReducedMotion} disabled={!settings.showAnimations} change={(value) => void patchSettings("ignoreReducedMotion", value)} />
        <SwitchRow title="Reduce toasts" description="Hides messages that confirm a finished action." checked={settings.reduceToasts} change={(value) => void patchSettings("reduceToasts", value)} />
      </TabsContent>

      <TabsContent value="themes" className={cn("flex min-w-0 flex-col gap-4", unboxed)}><ThemesTab {...props} themes={themes} /></TabsContent>

      <TabsContent value="about" className={cn("min-w-0 divide-y", unboxed)}>
        <SettingRow title={`${edition.name} ${state.version}`} control={() => <Button variant="ghost" size="sm" className="-mr-2.5" onClick={() => navigate("/settings/changelog")}>Changelog</Button>} />
        <SettingRow title="Logs" control={() => <Button variant="ghost" size="sm" className="-mr-2.5" aria-label="View logs" onClick={() => navigate("/settings/log")}>View</Button>} />
        <SettingRow title="App folder" control={() => <Button variant="ghost" size="sm" className="-mr-2.5" aria-label="Open app folder" onClick={() => openAppFolder(notify)}>Open</Button>} />
        <SettingRow title="Toolblox" description={`${edition.name} has no account manager. Toolblox is the app that manages accounts.`} control={() => <Button variant="ghost" size="sm" className="-mr-2.5" aria-label="View Toolblox" onClick={() => void bridge.openExternal("https://toolblox.dev")}>View<ExternalLink /></Button>} />
        {isDemo() && <SettingRow title="Startup update previews" control={() => <>
          <Button variant="ghost" size="sm" onClick={() => previewUpdater("update")}>Update</Button>
          <Button variant="ghost" size="sm" onClick={() => previewUpdater("failure")}>Failure</Button>
        </>} />}
        <div className="space-y-2 py-4"><Legal version={state.version} /></div>
      </TabsContent>

      {widgets.map((widget) => <TabsContent key={widget.id} value={`widget:${widget.id}`} className="flex min-w-0 flex-col gap-4"><WidgetSettingsTab widget={widget} {...props} /></TabsContent>)}
    </Tabs>
  </SparrowScreen>;
}
