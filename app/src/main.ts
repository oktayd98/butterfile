import { getCurrentWebviewWindow } from "@tauri-apps/api/webviewWindow";
import { mount } from "svelte";
import "./app.css";

// Each kind of window loads only its own code.
const { default: Root } = getCurrentWebviewWindow().label.startsWith("file-")
  ? await import("./FileWindow.svelte")
  : await import("./App.svelte");

mount(Root, { target: document.getElementById("app")! });
