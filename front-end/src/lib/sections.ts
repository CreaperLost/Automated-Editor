import { CircleDot, House, ImageIcon, Lightbulb, Radio, Scissors, Upload, type LucideIcon } from "lucide-react";

/** The sections of the side bar (STU-2), in the order a video goes through them. */
export const SECTIONS = [
  { id: "home", label: "Home", icon: House, title: "Your videos and what each one needs next", ready: true },
  { id: "ideas", label: "Ideas", icon: Lightbulb, title: "What to make next", ready: true },
  { id: "record", label: "Record", icon: CircleDot, title: "Record, and put recordings in a video", ready: true },
  { id: "live", label: "Live", icon: Radio, title: "Plan a stream, and make videos from one", ready: false },
  { id: "edit", label: "Edit", icon: Scissors, title: "Edit the open video", ready: true },
  { id: "thumbnails", label: "Thumbnails", icon: ImageIcon, title: "Draw and choose thumbnails", ready: true },
  { id: "publish", label: "Publish", icon: Upload, title: "Send a video and its shorts to YouTube, TikTok and Instagram", ready: true },
] as const satisfies readonly { id: string; label: string; icon: LucideIcon; title: string; ready: boolean }[];

export type Section = (typeof SECTIONS)[number]["id"];

/** What the side bar shows: a section that is not finished is not there at all. */
export const shownSections = () => SECTIONS.filter((s) => s.ready);
