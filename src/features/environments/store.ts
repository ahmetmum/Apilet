import { useCallback } from "react";
import { create } from "zustand";
import { t, type Text } from "../../shared/i18n";
import {
  type Environment,
  type Layer,
  listEnvironments,
  previewVariables,
  setActiveEnvironment,
  type VariablePreview,
} from "../../shared/ipc";

const LAYERS: Record<Layer, Text> = {
  workspace_environment: "Workspace, seçili ortam",
  workspace: "Workspace, tüm ortamlar",
  global_environment: "Global, seçili ortam",
  global: "Global, tüm ortamlar",
};

type Previews = ReadonlyMap<string, VariablePreview>;

interface EnvironmentsState {
  workspaceId: string | null;
  environments: Environment[];
  /** Açık workspace'in seçili ortamı. */
  activeId: string | null;
  /** Seçili ortamda geçerli olan değişkenler. */
  previews: Previews;
  load: (workspaceId: string, activeId: string | null) => Promise<void>;
  select: (id: string | null) => Promise<void>;
}

export const useEnvironments = create<EnvironmentsState>()((set, get) => ({
  workspaceId: null,
  environments: [],
  activeId: null,
  previews: new Map(),
  load: async (workspaceId, activeId) => {
    const [environments, previews] = await Promise.all([listEnvironments(), previewVariables(workspaceId)]);
    set({ workspaceId, activeId, environments, previews: new Map(previews.map((item) => [item.key, item])) });
  },
  select: async (id) => {
    const { workspaceId, load } = get();
    if (workspaceId === null) return;
    await setActiveEnvironment(workspaceId, id);
    await load(workspaceId, id);
  },
}));

export interface Description {
  text: string;
  /** Değerin geldiği katman; değişken tanımsızsa boş. */
  layer: string | null;
  problem: boolean;
}

export function describe(previews: Previews, name: string): Description {
  const found = previews.get(name);
  if (!found) return { text: t("Tanımsız"), layer: null, problem: true };
  const layer = t(LAYERS[found.layer]);
  if (found.error !== null) return { text: found.error, layer, problem: true };
  return { text: found.value === "" ? t("(boş)") : found.value, layer, problem: false };
}

/** Kod düzenleyicisinin ipucunda gösterilen tek satırlık açıklama. */
export function useDescribeVariable() {
  const previews = useEnvironments((state) => state.previews);
  return useCallback(
    (name: string) => {
      const { text, layer } = describe(previews, name);
      return layer === null ? `${name}: ${text}` : `${name}: ${text} (${layer})`;
    },
    [previews],
  );
}
