// The theme module: the toolbar icon in Spectra's colours. The host sends
// the icon theming rendered (and `null` once it is gone); the link opens at
// start for it, and again a while after the host went away.

import { drawSvg, iconDetails, PACKAGED } from "./icon.js";

const RETRY_MS = 60_000;

async function apply(msg) {
    const details = await iconDetails(msg, drawSvg);
    try {
        await browser.action.setIcon(details);
    } catch (e) {
        await browser.action.setIcon({ path: PACKAGED });
    }
}

export default {
    name: "theme",
    start(link) {
        link.on("theme", (m) => {
            if (m.type === "icon") apply(m);
            else if (m.type === "down") {
                apply({ svg: null });
                setTimeout(() => link.open(), RETRY_MS);
            }
        });
        link.open();
    },
};
