import React, { useEffect, useRef } from 'react';
import { EditorState, Compartment } from '@codemirror/state';
import { EditorView, basicSetup } from 'codemirror';
import { cpp } from '@codemirror/lang-cpp';
import { oneDark } from '@codemirror/theme-one-dark';
import { ThemeMode } from '../types';

interface FocusLocation {
  line: number;
  col?: number;
  seq: number;
}

interface Props {
  value: string;
  theme: ThemeMode;
  readOnly: boolean;
  focusLocation?: FocusLocation | null;
  onChange: (next: string) => void;
}

const lightTheme = EditorView.theme(
  {
    '&': {
      backgroundColor: 'var(--surface-2)',
      color: 'var(--ink)',
      height: '100%',
      fontSize: '13px',
      fontFamily: 'JetBrains Mono, ui-monospace, SFMono-Regular, Menlo, monospace',
    },
    '.cm-gutters': {
      backgroundColor: 'var(--surface-1)',
      color: 'var(--ink-subtle)',
      borderRight: '1px solid var(--hairline)',
    },
    '.cm-activeLine': {
      backgroundColor: 'rgba(76, 88, 196, 0.06)',
    },
    '.cm-activeLineGutter': {
      backgroundColor: 'var(--surface-3)',
    },
  },
  { dark: false },
);

const darkCustomTheme = EditorView.theme(
  {
    '&': {
      backgroundColor: 'var(--surface-2)',
      height: '100%',
      fontSize: '13px',
      fontFamily: 'JetBrains Mono, ui-monospace, SFMono-Regular, Menlo, monospace',
    },
    '.cm-gutters': {
      backgroundColor: 'var(--surface-1)',
      borderRight: '1px solid var(--hairline)',
    },
  },
  { dark: true },
);

export const CodeEditor: React.FC<Props> = ({ value, theme, readOnly, focusLocation, onChange }) => {
  const hostRef = useRef<HTMLDivElement | null>(null);
  const viewRef = useRef<EditorView | null>(null);
  const themeComp = useRef(new Compartment());
  const readOnlyComp = useRef(new Compartment());
  const onChangeRef = useRef(onChange);
  onChangeRef.current = onChange;

  useEffect(() => {
    if (!hostRef.current) return;
    const state = EditorState.create({
      doc: value,
      extensions: [
        basicSetup,
        cpp(),
        themeComp.current.of(theme === 'dark' ? [oneDark, darkCustomTheme] : [lightTheme]),
        readOnlyComp.current.of(EditorState.readOnly.of(readOnly)),
        EditorView.updateListener.of((upd) => {
          if (upd.docChanged) {
            onChangeRef.current(upd.state.doc.toString());
          }
        }),
      ],
    });
    const view = new EditorView({ state, parent: hostRef.current });
    viewRef.current = view;
    return () => {
      view.destroy();
      viewRef.current = null;
    };
  }, []);

  useEffect(() => {
    const view = viewRef.current;
    if (!view) return;
    view.dispatch({
      effects: [
        themeComp.current.reconfigure(
          theme === 'dark' ? [oneDark, darkCustomTheme] : [lightTheme],
        ),
        readOnlyComp.current.reconfigure(EditorState.readOnly.of(readOnly)),
      ],
    });
  }, [theme, readOnly]);

  useEffect(() => {
    const view = viewRef.current;
    if (!view) return;
    const current = view.state.doc.toString();
    if (current !== value) {
      view.dispatch({
        changes: { from: 0, to: current.length, insert: value },
      });
    }
  }, [value]);

  useEffect(() => {
    const view = viewRef.current;
    if (!view || !focusLocation) return;
    const lineNo = Math.min(Math.max(1, focusLocation.line), view.state.doc.lines);
    const lineObj = view.state.doc.line(lineNo);
    const colOffset = Math.max(0, (focusLocation.col ?? 1) - 1);
    const pos = Math.min(lineObj.from + colOffset, lineObj.to);
    view.dispatch({
      selection: { anchor: pos },
      scrollIntoView: true,
    });
    view.focus();
  }, [focusLocation]);

  return <div ref={hostRef} className="codemirror-host" aria-label="Editor Kode Arduino (.ino)" />;
};
