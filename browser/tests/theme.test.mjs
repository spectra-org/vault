// The theme module's pure part (`node --test browser/tests`): which
// toolbar icon a host message gives.

import { test } from "node:test";
import assert from "node:assert/strict";

import {
    iconDetails,
    PACKAGED,
    SIZES,
} from "../extension/modules/theme/icon.js";

const draw = async (svg, size) => ({ svg, size });

test("a themed icon is drawn at every toolbar size", async () => {
    const d = await iconDetails({ type: "icon", svg: "<svg/>" }, draw);
    assert.deepEqual(Object.keys(d.imageData).map(Number), SIZES);
    assert.deepEqual(d.imageData[16], { svg: "<svg/>", size: 16 });
});

test("no icon, a strange one or a failed drawing: the packaged icon", async () => {
    for (const msg of [
        { svg: null },
        {},
        { svg: "<html>" },
        { svg: 3 },
        null,
    ]) {
        assert.deepEqual(await iconDetails(msg, draw), { path: PACKAGED });
    }
    const broken = async () => {
        throw new Error("no decode");
    };
    assert.deepEqual(await iconDetails({ svg: "<svg/>" }, broken), {
        path: PACKAGED,
    });
});
