// The toolbar icon from the host's `icon` message: the SVG theming rendered
// in Spectra's colours, drawn at the toolbar's sizes; the packaged icon when
// there is none or it can't be drawn. Pure but for `draw`, which is given.

export const PACKAGED = "icons/spectra.svg";
export const SIZES = [16, 32, 48];

// `draw(svg, size)` → ImageData. Returns the `action.setIcon` details.
export async function iconDetails(msg, draw) {
    const svg = typeof msg?.svg === "string" ? msg.svg : null;
    if (svg === null || !svg.trimStart().startsWith("<svg"))
        return { path: PACKAGED };
    try {
        const imageData = {};
        for (const s of SIZES) imageData[s] = await draw(svg, s);
        return { imageData };
    } catch (e) {
        return { path: PACKAGED };
    }
}

// The browser's drawing: the SVG as an image, scaled onto a canvas.
export async function drawSvg(svg, size) {
    const img = new Image(size, size);
    img.src = "data:image/svg+xml;charset=utf-8," + encodeURIComponent(svg);
    await img.decode();
    const c = new OffscreenCanvas(size, size);
    const ctx = c.getContext("2d");
    ctx.drawImage(img, 0, 0, size, size);
    return ctx.getImageData(0, 0, size, size);
}
