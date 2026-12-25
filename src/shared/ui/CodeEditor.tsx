import { defaultKeymap, history, historyKeymap } from "@codemirror/commands";
import { json } from "@codemirror/lang-json";
import { bracketMatching, HighlightStyle, syntaxHighlighting } from "@codemirror/language";
import { EditorState } from "@codemirror/state";
import { drawSelection, EditorView, hoverTooltip, keymap, lineNumbers } from "@codemirror/view";
import { tags } from "@lezer/highlight";
import { useEffect, useRef } from "react";
import { findReferences } from "../template";

const theme = EditorView.theme({
  "&": { height: "100%", color: "var(--ink)", backgroundColor: "var(--page)" },
  "&.cm-focused": { outline: "2px solid var(--accent)", outlineOffset: "-2px" },
  ".cm-scroller": { fontFamily: '"JetBrains Mono Variable", monospace', lineHeight: "1.6" },
  ".cm-gutters": { backgroundColor: "var(--panel)", color: "var(--muted)", border: "none" },
  ".cm-cursor": { borderLeftColor: "var(--ink)" },
  "&.cm-focused > .cm-scroller > .cm-selectionLayer .cm-selectionBackground, .cm-selectionBackground": {
    backgroundColor: "var(--selected)",
  },
  ".cm-tooltip": {
    padding: "4px 8px",
    color: "var(--ink)",
    backgroundColor: "var(--panel)",
    border: "1px solid var(--line)",
    borderRadius: "6px",
    maxWidth: "32rem",
    overflowWrap: "anywhere",
  },
});

const highlight = HighlightStyle.define([
  { tag: tags.propertyName, color: "var(--accent)" },
  { tag: tags.string, color: "var(--ok)" },
  { tag: [tags.number, tags.bool, tags.null], color: "var(--warn)" },
]);

interface CodeEditorProps {
  label: string;
  value: string;
  language: "json" | "text";
  /** Verilmezse düzenleyici salt okunurdur. */
  onChange?: (value: string) => void;
  /** `{{ad}}` üzerine gelince gösterilecek metin. */
  describeVariable?: (name: string) => string;
}

export function CodeEditor({ label, value, language, onChange, describeVariable }: CodeEditorProps) {
  const host = useRef<HTMLDivElement>(null);
  const view = useRef<EditorView | null>(null);
  const latest = useRef({ value, onChange, describeVariable });
  const readOnly = onChange === undefined;

  useEffect(() => {
    latest.current = { value, onChange, describeVariable };
  });

  useEffect(() => {
    if (!host.current) return;
    // CodeMirror, shadow DOM içinde stilini `<style>` yerine adoptedStyleSheets ile ekler;
    // böylece CSP'de satır içi stile izin vermek gerekmez.
    const root = host.current.shadowRoot ?? host.current.attachShadow({ mode: "open" });
    const editor = new EditorView({
      root,
      parent: root,
      state: EditorState.create({
        doc: latest.current.value,
        extensions: [
          theme,
          syntaxHighlighting(highlight),
          lineNumbers(),
          drawSelection(),
          history(),
          bracketMatching(),
          keymap.of([...defaultKeymap, ...historyKeymap]),
          EditorView.lineWrapping,
          EditorView.contentAttributes.of({ "aria-label": label }),
          EditorState.readOnly.of(readOnly),
          EditorView.updateListener.of((update) => {
            if (update.docChanged) latest.current.onChange?.(update.state.doc.toString());
          }),
          hoverTooltip((editorView, position) => {
            const describe = latest.current.describeVariable;
            const line = editorView.state.doc.lineAt(position);
            const found = findReferences(line.text).find(
              ({ from, to }) => line.from + from <= position && position <= line.from + to,
            );
            if (!describe || !found) return null;
            return {
              pos: line.from + found.from,
              end: line.from + found.to,
              create: () => {
                const dom = document.createElement("div");
                dom.textContent = describe(found.name);
                return { dom };
              },
            };
          }),
          language === "json" ? json() : [],
        ],
      }),
    });
    view.current = editor;
    return () => {
      view.current = null;
      editor.destroy();
    };
  }, [label, language, readOnly]);

  useEffect(() => {
    const editor = view.current;
    if (!editor || editor.state.doc.toString() === value) return;
    editor.dispatch({ changes: { from: 0, to: editor.state.doc.length, insert: value } });
  }, [value]);

  return <div ref={host} className="h-full min-h-24 overflow-hidden rounded-md border border-line select-text" />;
}
