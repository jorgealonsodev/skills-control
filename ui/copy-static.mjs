// Copies the static files next to the compiled scripts so `ui/dist` is a
// complete Tauri `frontendDist`.
import { copyFileSync, mkdirSync } from "node:fs";
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";

const here = dirname(fileURLToPath(import.meta.url));
const dist = join(here, "dist");
mkdirSync(dist, { recursive: true });
for (const file of ["index.html", "styles.css"]) {
  copyFileSync(join(here, file), join(dist, file));
}
