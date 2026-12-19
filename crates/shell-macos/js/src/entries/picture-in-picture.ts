// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

// Toggles Picture in Picture: ends it if a video of this page shows it, otherwise starts it for
// the largest playing video. Evaluates to whether there was a video to toggle.
// WebKit's presentation mode API, which web views support even when the standard API is off.
interface PresentationVideo extends HTMLVideoElement {
  webkitSupportsPresentationMode?: (mode: string) => boolean;
  webkitSetPresentationMode?: (mode: string) => void;
  webkitPresentationMode?: string;
}

const PIP = "picture-in-picture";

const playing = (video: HTMLVideoElement): boolean =>
  !video.paused && !video.ended && video.readyState > HTMLMediaElement.HAVE_CURRENT_DATA;

const area = (video: HTMLVideoElement): number => video.clientWidth * video.clientHeight;

const toggle = (): boolean => {
  const videos = [...document.querySelectorAll<PresentationVideo>("video")];
  const shown = videos.find((video) => video.webkitPresentationMode === PIP);
  if (shown?.webkitSetPresentationMode) {
    shown.webkitSetPresentationMode("inline");
    return true;
  }
  if (document.pictureInPictureElement) {
    void document.exitPictureInPicture().catch(() => undefined);
    return true;
  }
  const video = videos.filter(playing).toSorted((a, b) => area(b) - area(a))[0];
  if (!video) return false;
  if (video.webkitSupportsPresentationMode?.(PIP) && video.webkitSetPresentationMode) {
    video.webkitSetPresentationMode(PIP);
  } else {
    void video.requestPictureInPicture().catch(() => undefined);
  }
  return true;
};

export default toggle();
