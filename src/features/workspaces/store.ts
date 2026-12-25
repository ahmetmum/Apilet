import { create } from "zustand";
import { getTree, listWorkspaces, openWorkspace, type Tree, type Workspace } from "../../shared/ipc";
import { useEnvironments } from "../environments/store";
import { useHistory } from "../history/store";
import { flushTabs } from "../request/persistence";
import { useTabs } from "../request/store";

export const emptyTree: Tree = { collections: [], folders: [], requests: [] };

interface LibraryState {
  workspaces: Workspace[];
  current: Workspace | null;
  tree: Tree;
  /** `null` son kullanılan workspace'i açar. */
  open: (id: string | null) => Promise<void>;
  /** Workspace adlarını yeniden okur. */
  refreshWorkspaces: () => Promise<void>;
  refreshTree: () => Promise<void>;
}

export const useLibrary = create<LibraryState>()((set, get) => ({
  workspaces: [],
  current: null,
  tree: emptyTree,
  open: async (id) => {
    await flushTabs();
    const { workspace, tree, tabs, environment_id } = await openWorkspace(id);
    set({ workspaces: await listWorkspaces(), current: workspace, tree });
    useTabs.getState().load(workspace.id, tabs);
    await useEnvironments.getState().load(workspace.id, environment_id);
    await useHistory.getState().refresh(workspace.id);
  },
  refreshWorkspaces: async () => {
    const workspaces = await listWorkspaces();
    set(({ current }) => ({
      workspaces,
      current: workspaces.find(({ id }) => id === current?.id) ?? current,
    }));
  },
  refreshTree: async () => {
    const { current } = get();
    if (!current) return;
    const tree = await getTree(current.id);
    set({ tree });
    useTabs.getState().syncTree(tree);
  },
}));
