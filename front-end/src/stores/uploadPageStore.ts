import { create } from "zustand";
import type { UploadPageTarget } from "../lib/types";

interface UploadPageStore {
  /** The page that shows everything before an upload (PUB-4); null while it is closed. */
  open: (UploadPageTarget & { projectHandle: string }) | null;
  /** Bumped when an agent wrote a package, so what is on screen reads it again. */
  changes: number;
  show: (projectHandle: string, page: UploadPageTarget) => void;
  close: () => void;
}

export const useUploadPage = create<UploadPageStore>((set) => ({
  open: null,
  changes: 0,
  show: (projectHandle, page) => set({ open: { ...page, projectHandle } }),
  close: () => set({ open: null }),
}));
