import { indentWithTab } from "@codemirror/commands";
import { defaultHighlightStyle, indentUnit, LanguageDescription, syntaxHighlighting } from "@codemirror/language";
import { languages } from "@codemirror/language-data";
import { Compartment, EditorState, type Text } from "@codemirror/state";
import { oneDarkHighlightStyle } from "@codemirror/theme-one-dark";
import { EditorView, keymap } from "@codemirror/view";
import { basicSetup } from "codemirror";

/** How the text was stored, so that saving changes only what the user changed. */
interface Format { bom: boolean; newline: string }
export interface Decoded extends Format { text: string; editable: boolean }

/** `null`: the content is not text. */
export function decode(bytes: Uint8Array): Decoded | null {
  const utf16 = bytes[0] === 0xff && bytes[1] === 0xfe ? "utf-16le" : bytes[0] === 0xfe && bytes[1] === 0xff ? "utf-16be" : null;
  if (!utf16 && bytes.subarray(0, 8192).includes(0)) return null;
  let text: string;
  let editable = !utf16;
  try {
    text = new TextDecoder(utf16 ?? "utf-8", { fatal: true, ignoreBOM: true }).decode(bytes);
  } catch {
    text = new TextDecoder("windows-1254").decode(bytes);
    editable = false;
  }
  const bom = text.startsWith("\uFEFF");
  if (bom) text = text.slice(1);
  // Windows line ends are used for new lines only if the whole file has them. In a mixed file the
  // extra characters stay visible and unchanged.
  const windows = text.includes("\r\n") && !/\r(?!\n)|(?<!\r)\n/.test(text);
  return { text, bom, newline: windows ? "\r\n" : "\n", editable };
}

/** What one level of indentation looks like in this file. */
function indentOf(text: string): string {
  const [, found] = /^(\t| {2,8})\S/m.exec(text.slice(0, 100_000)) ?? [];
  return found ?? "  ";
}

const theme = EditorView.theme({
  "&": { height: "100%", backgroundColor: "var(--bg)", color: "var(--ink)", fontSize: "13px" },
  "&.cm-focused": { outline: "none" },
  ".cm-scroller": { fontFamily: "var(--mono)", lineHeight: "1.5" },
  ".cm-content": { caretColor: "var(--ink)" },
  ".cm-cursor, .cm-dropCursor": { borderLeftColor: "var(--ink)" },
  "&.cm-focused > .cm-scroller > .cm-selectionLayer .cm-selectionBackground, .cm-selectionBackground": { backgroundColor: "var(--raised)" },
  ".cm-gutters": { backgroundColor: "var(--bg)", color: "var(--dim)", border: "none" },
  ".cm-activeLine, .cm-activeLineGutter": { backgroundColor: "var(--shade)" },
  ".cm-selectionMatch": { backgroundColor: "var(--match)" },
  ".cm-panels, .cm-tooltip": { backgroundColor: "var(--bar)", color: "var(--ink)", borderColor: "var(--line)" },
  ".cm-textfield": { backgroundColor: "var(--bg)", borderColor: "var(--edge)" },
  ".cm-button": { backgroundImage: "none", backgroundColor: "var(--button)", borderColor: "transparent", color: "var(--ink)" },
});

const light = matchMedia("(prefers-color-scheme: light)");
const colors = () => (light.matches ? syntaxHighlighting(defaultHighlightStyle) : [EditorView.darkTheme.of(true), syntaxHighlighting(oneDarkHighlightStyle)]);

export class Editor {
  #view: EditorView;
  #format: Format;
  #saved: Text;
  #colors = new Compartment();
  #recolor = () => this.#view.dispatch({ effects: this.#colors.reconfigure(colors()) });

  constructor(parent: HTMLElement, name: string, content: Decoded, onChange: (dirty: boolean) => void) {
    this.#format = content;
    const language = new Compartment();
    this.#view = new EditorView({
      parent,
      state: EditorState.create({
        doc: content.text,
        extensions: [
          basicSetup, keymap.of([indentWithTab]), theme, this.#colors.of(colors()), language.of([]),
          EditorState.lineSeparator.of(content.newline), indentUnit.of(indentOf(content.text)),
          EditorState.readOnly.of(!content.editable),
          EditorView.updateListener.of((update) => { if (update.docChanged) onChange(!update.state.doc.eq(this.#saved)); }),
        ],
      }),
    });
    this.#saved = this.#view.state.doc;
    this.#view.focus();
    light.addEventListener("change", this.#recolor);
    void LanguageDescription.matchFilename(languages, name)?.load()
      .then((support) => this.#view.dispatch({ effects: language.reconfigure(support) }));
  }

  /** The content to write now. Call `saved` when that is done; it returns whether there are newer changes. */
  take() {
    const doc = this.#view.state.doc;
    const text = (this.#format.bom ? "\uFEFF" : "") + this.#view.state.sliceDoc();
    return {
      bytes: new TextEncoder().encode(text),
      saved: () => {
        this.#saved = doc;
        return !this.#view.state.doc.eq(doc);
      },
    };
  }

  focus = () => this.#view.focus();
  destroy = () => {
    light.removeEventListener("change", this.#recolor);
    this.#view.destroy();
  };
}
