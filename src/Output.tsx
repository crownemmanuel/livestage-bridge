// The projector window: nothing but the picture. Esc closes it (the operator window opens it again).

import { useEffect, useState } from "react";
import { closeOutput, getState, imageUrl, onChanged, onShowing, type Showing } from "./api";
import { Picture } from "./Picture";

export function Output() {
  const [images, setImages] = useState<Record<string, string>>({});
  const [shown, setShown] = useState<{ image: string | null; video?: Showing["video"]; fade: number; at: number }>({ image: null, fade: 0, at: 0 });

  useEffect(() => {
    let alive = true;
    const load = () => getState().then((s) => alive && setImages(s.images));
    void getState().then((s) => {
      if (!alive) return;
      setImages(s.images);
      setShown({ image: s.showing.image, video: s.showing.video, fade: 0, at: s.showing.at });
    });
    const un = [onShowing((e) => setShown({ image: e.showing.image, video: e.showing.video, fade: e.fade, at: e.showing.at })), onChanged(load)];
    const key = (e: KeyboardEvent) => {
      if (e.key === "Escape") void closeOutput();
    };
    window.addEventListener("keydown", key);
    return () => {
      alive = false;
      window.removeEventListener("keydown", key);
      un.forEach((p) => void p.then((f) => f()));
    };
  }, []);

  return <Picture className="output" src={imageUrl(images, shown.image)} fade={shown.fade} version={shown.at} video={shown.video} />;
}
