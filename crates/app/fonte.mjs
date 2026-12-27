// Embute a fonte Inter (licença OFL) no CSS: o app não busca nada na internet.
import { readFileSync, writeFileSync } from "node:fs";

const font = readFileSync("node_modules/@fontsource-variable/inter/files/inter-latin-wght-normal.woff2");
const face = `@font-face{font-family:"Inter Variable";font-weight:100 900;src:url(data:font/woff2;base64,${font.toString("base64")}) format("woff2")}`;
writeFileSync("assets/app.css", readFileSync("assets/app.css", "utf8") + face);
