// Generated from crates/shell-macos/js by `pnpm build`. Do not edit.
var noctisMain = (function() {
	// src/entries/picture-in-picture.ts
	const PIP = "picture-in-picture";
	const playing = (video) => !video.paused && !video.ended && video.readyState > HTMLMediaElement.HAVE_CURRENT_DATA;
	const area = (video) => video.clientWidth * video.clientHeight;
	const toggle = () => {
		const videos = [...document.querySelectorAll("video")];
		const shown = videos.find((video) => video.webkitPresentationMode === PIP);
		if (shown?.webkitSetPresentationMode) {
			shown.webkitSetPresentationMode("inline");
			return true;
		}
		if (document.pictureInPictureElement) {
			document.exitPictureInPicture().catch(() => void 0);
			return true;
		}
		const video = videos.filter(playing).toSorted((a, b) => area(b) - area(a))[0];
		if (!video) return false;
		if (video.webkitSupportsPresentationMode?.(PIP) && video.webkitSetPresentationMode) video.webkitSetPresentationMode(PIP);
		else video.requestPictureInPicture().catch(() => void 0);
		return true;
	};
	return toggle();
})();
