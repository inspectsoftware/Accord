import { render } from "solid-js/web";
import App from "./App";
import { commands } from "./bindings";
import { loadLibrary, refreshAccount, refreshApple, watchAccount, watchDesktopMedia } from "./store";
import "@fontsource-variable/inter";
import "@fontsource-variable/space-grotesk";
import "@fontsource-variable/jetbrains-mono";
import "./styles/tokens.css";
import "./styles/app.css";

render(() => <App />, document.getElementById("root")!);

refreshAccount().catch((e) => console.error("account status failed", e));
refreshApple().catch((e) => console.error("Apple Music status failed", e));
watchAccount().catch((e) => console.error("account watch failed", e));
watchDesktopMedia().catch((e) => console.error("desktop media watch failed", e));

loadLibrary()
  .catch((e) => console.error("library load failed", e))
  .finally(() =>
    requestAnimationFrame(() => {
      performance.mark("library-painted");
      commands.uiReady();
    }),
  );
