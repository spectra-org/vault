// The extension's background: one link to the host, every module started
// on it. A module is a folder under modules/ with a background part that
// exports `{name, start(link)}`; it is listed here, nothing switches it.

import { Link } from "./link.js";
import vault from "../modules/vault/background.js";
import theme from "../modules/theme/background.js";

const MODULES = [vault, theme];

const link = new Link();
for (const m of MODULES) m.start(link);
