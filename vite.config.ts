import react from "@vitejs/plugin-react";
import { defineConfig, type Plugin } from "vite";

/** Além do app, gera dist/pagina.html com tudo embutido: é o molde de `resina pagina`. */
const singlePage = (): Plugin => ({
  name: "pagina",
  enforce: "post",
  generateBundle(_, bundle) {
    let js = "", css = "";
    for (const f of Object.values(bundle)) {
      if (f.type === "chunk") js += f.code;
      else if (f.fileName.endsWith(".css")) css += f.source;
    }
    const safe = js.replaceAll("</script", "<\\/script").replaceAll("<!--", "<\\!--");
    this.emitFile({ type: "asset", fileName: "pagina.html", source: `<!doctype html>
<html lang="pt-BR"><head><meta charset="utf-8"><meta name="viewport" content="width=device-width"><title>Resina Studio</title><style>${css}</style></head>
<body><div id="root"></div><!--DADOS--><script type="module">${safe}</script></body></html>` });
  },
});

export default defineConfig({
  plugins: [react(), singlePage()],
  clearScreen: false,
  server: { port: 1430, strictPort: true, watch: { ignored: ["**/src-tauri/**", "**/target/**", "**/crates/**"] } },
  build: { chunkSizeWarningLimit: 1600, modulePreload: false },
});
