import React, { useState } from "react";
import { api } from "../../lib/ipc";
import { DEFAULT_PREFERENCES, FRAME_RATES, RESOLUTIONS, redrawNote } from "../../lib/exportFormat";
import type { FormatView, OpenedProject } from "../../lib/types";
import { useProjectStore } from "../../stores/projectStore";
import { Button, Notice, Segmented } from "../ui";

/** Asks once, before the first graphic, whether the video is made at its recordings' resolution
 *  and frame rate (FPS-1); a change later draws every graphic again. */
export const FormatNotice: React.FC<{ project: OpenedProject; className?: string }> = ({ project, className }) => {
  const format = project.format;
  if (!format?.ask) return null;
  // A recording added meanwhile starts the choice again.
  return <Ask key={`${project.projectHandle} ${format.resolution} ${format.fps}`} project={project} format={format} className={className} />;
};

const Ask: React.FC<{ project: OpenedProject; format: FormatView; className?: string }> = ({ project, format, className }) => {
  const now = project.export ?? DEFAULT_PREFERENCES;
  const [resolution, setResolution] = useState(format.resolution);
  const [fps, setFps] = useState(format.fps);
  const [saving, setSaving] = useState(false);
  const [error, setError] = useState<string>();
  const save = async () => {
    setSaving(true);
    setError(undefined);
    try {
      const updated = await api.projectExportSet(project.projectHandle, project.revision, { ...now, resolution, fps });
      await useProjectStore.getState().applyOpenedProject(updated);
    } catch (e) {
      setError(String(e));
    } finally {
      setSaving(false);
    }
  };
  const redraw = fps !== now.fps || resolution !== now.resolution ? redrawNote(format.graphics) : undefined;
  return (
    <Notice
      tone="accent"
      className={className}
      action={
        <div className="flex flex-wrap items-center justify-end gap-2">
          <Segmented label="Resolution" value={resolution} onChange={setResolution} options={RESOLUTIONS.map((r) => ({ value: r.label, label: r.label }))} />
          <Segmented label="Frame rate" value={fps} onChange={setFps} options={FRAME_RATES.map((f) => ({ value: f, label: `${f} fps` }))} />
          <Button size="sm" variant="primary" disabled={saving} onClick={() => void save()}>
            Confirm
          </Button>
        </div>
      }
    >
      You recorded at {format.resolution}, {format.fps} fps. Make the video at:
      {(error || redraw) && <span className="block">{error ?? redraw}</span>}
    </Notice>
  );
};
