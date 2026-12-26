import React from "react";
import { ImagePlus, Images, Loader2, Sparkles, UserPlus, X } from "lucide-react";
import { MOST_OF_CHARACTER, priceText, sheetsOf } from "../../lib/thumbnails";
import { useThumbnails } from "../../stores/thumbnailStore";
import { Card } from "../navigation/Page";
import { Button, IconButton, cn } from "../ui";
import { PhotoActions } from "./PhotoActions";
import { TILE, type OpenPicker } from "./RequestParts";
import { StudioPicture } from "./StudioPicture";

/** The views on a sheet, left to right, as the backend asks for them (`VIEWS`). */
const VIEWS = ["Face", "Front", "3/4", "Side", "Back"];

/** What stands on the sheet, before there is one. */
const Plan: React.FC = () => (
  <div className="flex aspect-video w-full items-end justify-center gap-[2.5%] overflow-hidden rounded-control border border-studio-800 bg-[#808080] px-[4%] pb-[4%]" aria-hidden>
    {VIEWS.map((view, n) => (
      <span key={view} className={cn("flex flex-col items-center gap-[4%]", n === 0 ? "h-[70%] w-[28%]" : "h-[84%] w-[13%]")}>
        <span className={cn("aspect-square rounded-full bg-black/20", n === 0 ? "w-[62%]" : "w-[44%]")} />
        <span className={cn("w-full flex-1 bg-black/20", n === 0 ? "rounded-t-[40%]" : "rounded-t-[30%]")} />
        <span className="text-label font-medium text-white">{view}</span>
      </span>
    ))}
  </div>
);

/** Several pictures of one character in, one gray sheet of them from every side out (PUB-3). */
export const CharacterTab: React.FC<{ priceUsd: number; canDraw: boolean; onOpen: OpenPicker }> = ({ priceUsd, canDraw, onOpen }) => {
  const { photos, character, sheet, sheeting, busy, editCharacter, addCharacterFiles, drawSheet, addToCast, pick } = useThumbnails();
  const { name, notes, pictures } = character;
  const rows = pictures.flatMap((id) => photos.find((p) => p.id === id) ?? []);
  const sheets = sheetsOf(photos);
  const shown = sheets.find((p) => p.id === sheet) ?? sheets[0];
  const room = rows.length < MOST_OF_CHARACTER.thing;
  const why = rows.length === 0 ? "Add a picture of the character first" : !name.trim() ? "Give the character a name first" : undefined;
  return (
    <div className="grid grid-cols-1 items-start gap-4 lg:grid-cols-[21rem_minmax(0,1fr)]">
      <Card label="Make a character sheet">
        <form
          className="space-y-5"
          onSubmit={(e) => {
            e.preventDefault();
            if (!why && canDraw) void drawSheet();
          }}
        >
          <section aria-label="Pictures of the character">
            <h2 className="text-body font-semibold text-studio-100">Pictures of one character</h2>
            <p className="mb-2 text-label text-studio-400">The more sides they show, the closer it gets. The first one decides the clothes and hair.</p>
            {rows.length > 0 && (
              <ul className="mb-2 grid grid-cols-3 gap-2">
                {rows.map((p, i) => (
                  <li key={p.id} className="relative">
                    <button
                      type="button"
                      title={i === 0 ? `${p.label}: the first one` : `${p.label}: press to make it the first`}
                      aria-label={i === 0 ? `${p.label}, the first one` : `Make ${p.label} the first`}
                      onClick={() => editCharacter({ pictures: [p.id, ...pictures.filter((id) => id !== p.id)] })}
                      className="block aspect-square w-full overflow-hidden rounded-control border border-studio-700 bg-studio-850 hover:border-studio-500"
                    >
                      <StudioPicture of={{ photo: p.id }} alt="" />
                    </button>
                    {i === 0 && <span className="pointer-events-none absolute bottom-1 left-1 rounded-sm bg-black/80 px-1.5 text-label font-semibold text-white">First</span>}
                    <IconButton size="sm" variant="secondary" icon={X} label={`Leave out ${p.label}`} onClick={() => pick(p.id, "character")} className="absolute right-1 top-1 h-6! w-6!" />
                  </li>
                ))}
              </ul>
            )}
            {room && (
              <>
                <button
                  type="button"
                  disabled={busy}
                  onClick={() => void addCharacterFiles()}
                  className={cn(
                    "flex w-full items-center justify-center gap-2 rounded-control border border-dashed border-studio-600 text-label text-studio-300 transition-colors hover:border-studio-400 hover:text-studio-100 disabled:opacity-45",
                    rows.length === 0 ? "h-20" : "h-10",
                  )}
                >
                  <ImagePlus className="h-4 w-4" aria-hidden /> {rows.length === 0 ? "Add pictures, several at once" : "Add more"}
                </button>
                <Button size="sm" variant="ghost" icon={Images} className="mt-1" onClick={() => onOpen("thing", "character")}>
                  Pick from the gallery
                </Button>
              </>
            )}
          </section>
          <section>
            <label htmlFor="character-name" className="text-body font-semibold text-studio-100">
              Name
            </label>
            <input id="character-name" className="ui-field mt-1 w-full" value={name} maxLength={60} onChange={(e) => editCharacter({ name: e.target.value })} placeholder="Mara" />
          </section>
          <section>
            <label htmlFor="character-notes" className="text-body font-semibold text-studio-100">
              Anything to know
            </label>
            <textarea
              id="character-notes"
              className="ui-field mt-1 h-auto! w-full resize-y py-2!"
              rows={2}
              value={notes}
              maxLength={500}
              onChange={(e) => editCharacter({ notes: e.target.value })}
              placeholder="Optional: long red coat, a sword on the back"
            />
          </section>
          <Button type="submit" variant="primary" size="lg" className="w-full" icon={sheeting ? Loader2 : Sparkles} disabled={!canDraw || sheeting || busy || !!why} title={why}>
            {sheeting ? "Making the sheet…" : `Make the sheet, ${priceText(1, priceUsd)}`}
          </Button>
        </form>
      </Card>
      <Card label="Character sheets">
        {shown ? (
          <div className="aspect-video w-full overflow-hidden rounded-control border border-studio-800 bg-studio-950">
            <StudioPicture of={{ photo: shown.id, longest: 1600 }} alt={shown.label} className="object-contain" />
          </div>
        ) : (
          <Plan />
        )}
        {shown ? (
          <>
            <div className="my-3 flex flex-wrap items-center gap-2">
              <p className="min-w-0 flex-1 basis-40 truncate text-body font-semibold text-studio-100" title={shown.label}>
                {shown.label}
              </p>
              <Button variant="ghost" icon={UserPlus} disabled={busy} title="Keeps the sheet as this character's look in Settings, Characters, where your agent casts from" onClick={() => void addToCast(shown.id)}>
                Add to the cast
              </Button>
            </div>
            <PhotoActions photo={shown} videoOpen />
          </>
        ) : (
          <p className="mt-3 text-body text-studio-400">{sheeting ? "Making it. It takes about half a minute." : "Five views of the same character on one gray picture. Use it as the subject of any thumbnail, so they look the same every time."}</p>
        )}
        {(sheets.length > 1 || (sheeting && shown)) && (
          <ul aria-label="All sheets" className="mt-5 flex flex-wrap gap-3">
            {sheeting && (
              <li className="flex aspect-video w-40 animate-pulse items-center justify-center rounded-control border border-dashed border-studio-700 bg-studio-850 text-studio-400">
                <Loader2 className="h-4 w-4 animate-spin" aria-label="Making it" />
              </li>
            )}
            {sheets.map((p) => (
              <li key={p.id} className="w-40">
                <button
                  type="button"
                  aria-pressed={p.id === shown?.id}
                  aria-label={`Look at ${p.label}`}
                  title={p.label}
                  onClick={() => useThumbnails.setState({ sheet: p.id })}
                  className={cn(TILE, "block bg-studio-850", p.id === shown?.id ? "border-accent-hover ring-2 ring-accent-hover" : "border-studio-700 hover:border-studio-500")}
                >
                  <StudioPicture of={{ photo: p.id }} alt="" />
                </button>
              </li>
            ))}
          </ul>
        )}
      </Card>
    </div>
  );
};
