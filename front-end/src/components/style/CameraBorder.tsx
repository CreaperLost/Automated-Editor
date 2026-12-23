import React, { useEffect, useRef } from "react";
import { RangeRow } from "../inspector/InspectorSection";
import { ColorRow, Toggle } from "../captions/CaptionsSection";
import { Field, Segmented } from "../ui";
import type { Style } from "../../lib/types";

type Camera = Style["frame"]["camera"];
type Edge = NonNullable<Camera["borderEdge"]>;

/** Thickness given to a border turned on in a style that has none. */
const START_WIDTH = 4;

/** The border round the camera: on or off, a line or torn paper, its thickness, movement and colour. */
export const CameraBorder: React.FC<{ camera: Camera; onChange: (camera: Camera) => void }> = ({ camera, onChange }) => {
  // Off is a width of 0; the last width comes back when it is turned on again.
  const width = useRef(START_WIDTH);
  useEffect(() => {
    if (camera.borderWidth > 0) width.current = camera.borderWidth;
  }, [camera.borderWidth]);
  const on = camera.borderWidth > 0;
  return (
    <>
      <Toggle label="Camera border" checked={on} onChange={(next) => onChange({ ...camera, borderWidth: next ? width.current : 0 })} />
      {on && (
        <>
          <Field label="Border edge">
            <Segmented<Edge>
              label="Camera border edge"
              size="sm"
              className="w-full"
              value={camera.borderEdge ?? "straight"}
              onChange={(borderEdge) => onChange({ ...camera, borderEdge })}
              options={[
                { value: "straight", label: "Line", title: "An even line round the camera" },
                { value: "torn", label: "Torn paper", title: "A sheet of paper behind the camera, its ragged edge moving" },
              ]}
            />
          </Field>
          <RangeRow label="Border thickness" value={camera.borderWidth} min={1} max={8} unit="" onChange={(borderWidth) => onChange({ ...camera, borderWidth })} />
          {camera.borderEdge === "torn" && (
            <RangeRow
              label="Paper movement"
              value={camera.borderSpeed ?? 1}
              min={0}
              max={4}
              step={0.25}
              unit="×"
              onChange={(borderSpeed) => onChange({ ...camera, borderSpeed })}
            />
          )}
          <ColorRow label="Border colour" value={camera.borderColor} onChange={(borderColor) => onChange({ ...camera, borderColor })} />
        </>
      )}
    </>
  );
};
