export const repository = 'https://github.com/oktayd98/butterfile';

const latestRelease = `${repository}/releases/latest/download`;

export interface System {
  id: 'windows' | 'mac';
  name: string;
  /** Address of the installer. A system without one isn't offered on the site. */
  download: string | null;
  requirement: string;
  /** What the system does because the app is unsigned, and how to get past it. */
  warning: string;
  steps: string[];
}

const systems: System[] = [
  {
    id: 'windows',
    name: 'Windows',
    download: `${latestRelease}/Butterfile-setup-x64.exe`,
    requirement: '64-bit. No administrator rights needed.',
    warning: 'The app isn’t signed yet, so Windows shows a blue warning:',
    steps: ['Click “More info”.', 'Click “Run anyway”.'],
  },
  {
    id: 'mac',
    name: 'macOS',
    download: `${latestRelease}/Butterfile-macos.dmg`,
    requirement: 'macOS 14 or later, Apple silicon or Intel.',
    warning: 'The app isn’t signed yet, so macOS blocks it the first time:',
    steps: ['Go to System Settings, then Privacy & Security.', 'Click “Open Anyway”.'],
  },
];

export const offeredSystems = systems.filter((system) => system.download !== null);
