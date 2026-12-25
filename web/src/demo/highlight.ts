export type Kind = 'plain' | 'comment' | 'string' | 'word' | 'value';

const pattern =
  /(<!--.*?-->|#[^\n]*)|("[^"\n]*"|'[^'\n]*')|(<\/?!?[a-z][a-z0-9]*|\/?>)|\b(server|location|listen|server_name|root|expires|try_files|set|cd|git|npm|sudo)\b|(\$\w+|\b\d+\w*\b)/g;
const kinds: Kind[] = ['comment', 'string', 'word', 'word', 'value'];

/** Splits text into colored pieces. It knows just enough for the sample files. */
export function highlight(text: string): { kind: Kind; text: string }[] {
  const pieces: { kind: Kind; text: string }[] = [];
  let end = 0;
  for (const match of text.matchAll(pattern)) {
    if (match.index > end) pieces.push({ kind: 'plain', text: text.slice(end, match.index) });
    const group = match.slice(1).findIndex((part) => part !== undefined);
    pieces.push({ kind: kinds[group], text: match[0] });
    end = match.index + match[0].length;
  }
  pieces.push({ kind: 'plain', text: text.slice(end) });
  return pieces;
}
