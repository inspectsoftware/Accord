import { render } from "solid-js/web";
import App from "./App";
import { commands } from "./bindings";
import { loadLibrary } from "./store";
import "./styles/tokens.css";
import "./styles/app.css";

render(() => <App />, document.getElementById("root")!);

loadLibrary()
  .catch((e) => console.error("library load failed", e))
  .finally(() =>
    requestAnimationFrame(() => {
      performance.mark("library-painted");
      commands.uiReady();
    }),
  );
