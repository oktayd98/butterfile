import { find, isFolder, size, sorted, type Folder } from './files';

export interface Shell {
  root: Folder;
  host: string;
  path: string[];
}

const HELP = 'You can use ls, cd, cat, tail, pwd, uptime, whoami and clear here.';

/** `path` after following `to`, or null if there is no such folder. */
function resolve(path: string[], to: string): string[] {
  const steps = to.startsWith('/') || to.startsWith('~') ? [] : [...path];
  for (const step of to.replace(/^~/, '').split('/')) {
    if (step === '..') steps.pop();
    else if (step && step !== '.') steps.push(step);
  }
  return steps;
}

function read(shell: Shell, target: string): string | null {
  const path = resolve(shell.path, target);
  const name = path.pop();
  const file = find(shell.root, path)?.items.find((item) => item.name === name);
  return file && !isFolder(file)
    ? (file.text ?? `(${size(file.size)}, not shown in this demo)`)
    : null;
}

export const prompt = ({ host, path }: Shell) => `deploy@${host}:/${path.join('/')}$`;

/** Runs a command and returns what it prints. `cd` changes `shell.path`. */
export function run(shell: Shell, line: string): string {
  const [command, ...rest] = line.trim().split(/\s+/);
  const target = rest.filter((word, i) => !word.startsWith('-') && rest[i - 1] !== '-n').at(-1);
  switch (command) {
    case '':
      return '';
    case 'help':
      return HELP;
    case 'pwd':
      return `/${shell.path.join('/')}`;
    case 'whoami':
      return 'deploy';
    case 'uptime':
      return '15:30:04 up 84 days,  6:12,  1 user,  load average: 0.08, 0.05, 0.01';
    case 'cd': {
      const path = resolve(shell.path, target ?? '/');
      if (!find(shell.root, path)) return `cd: ${target}: No such file or directory`;
      shell.path = path;
      return '';
    }
    case 'ls': {
      const folder = find(shell.root, target ? resolve(shell.path, target) : shell.path);
      if (!folder) return `ls: cannot access '${target}': No such file or directory`;
      const all = rest.some((word) => /^-\w*a/.test(word));
      const items = sorted(folder.items).filter(({ name }) => all || !name.startsWith('.'));
      if (!rest.some((word) => /^-\w*l/.test(word))) {
        return items.map((item) => (isFolder(item) ? `${item.name}/` : item.name)).join('  ');
      }
      return items
        .map((item) => {
          const bytes = isFolder(item) ? 4096 : item.size;
          const type = isFolder(item) ? 'd' : '-';
          return `${type}${item.mode} deploy ${String(bytes).padStart(9)} ${item.modified} ${item.name}`;
        })
        .join('\n');
    }
    case 'cat':
    case 'tail': {
      if (!target) return `${command}: which file?`;
      const text = read(shell, target);
      if (text === null) return `${command}: ${target}: No such file or directory`;
      const lines = text.trimEnd().split('\n');
      const wanted = rest.includes('-n') ? Number(rest[rest.indexOf('-n') + 1]) || 10 : 10;
      return (command === 'tail' ? lines.slice(-wanted) : lines).join('\n');
    }
    default:
      return `${command}: not part of this demo. ${HELP}`;
  }
}
