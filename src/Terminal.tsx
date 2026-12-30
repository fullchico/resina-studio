import { getCurrentWebview } from "@tauri-apps/api/webview";
import { FitAddon } from "@xterm/addon-fit";
import { Terminal as Xterm } from "@xterm/xterm";
import "@xterm/xterm/css/xterm.css";
import { useEffect, useRef } from "react";
import { term } from "./api";

export default function Terminal() {
  const host = useRef<HTMLDivElement>(null);
  useEffect(() => {
    const x = new Xterm({ fontFamily: "Menlo, Consolas, monospace", fontSize: 12.5, lineHeight: 1.15, cursorBlink: true, scrollback: 5000, theme: { background: "#171a1d", foreground: "#e6e8e8", cursor: "#e2783a", selectionBackground: "#4b5358" } });
    const fit = new FitAddon();
    x.loadAddon(fit);
    x.open(host.current!);
    fit.fit();
    x.onData(term.write);
    x.onResize(({ rows, cols }) => term.resize(rows, cols));
    term.open(x.rows, x.cols, (d) => x.write(d)).then(() => x.focus(), (e) => x.write(`\r\n${e}\r\n`));
    const size = new ResizeObserver(() => fit.fit());
    size.observe(host.current!);
    // Soltar um arquivo escreve o caminho, como em qualquer terminal.
    const drop = getCurrentWebview().onDragDropEvent((e) => {
      if (e.payload.type !== "drop") return;
      x.paste(e.payload.paths.map((p) => `'${p.replaceAll("'", "'\\''")}' `).join(""));
      x.focus();
    });
    return () => { size.disconnect(); drop.then((f) => f()); x.dispose(); };
  }, []);
  return <div className="term" ref={host} />;
}
