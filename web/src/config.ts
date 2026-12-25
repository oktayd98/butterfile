export const repository = 'https://github.com/oktayd98/butterfile';

const latestRelease = `${repository}/releases/latest/download`;

export interface System {
  id: 'windows' | 'mac';
  name: string;
  /** Address of the installer. A system without one isn't offered on the site. */
  download: string | null;
  requirement: string;
  /** How to get past the warning for an unsigned app. */
  steps: string[];
}

const systems: System[] = [
  {
    id: 'windows',
    name: 'Windows',
    download: `${latestRelease}/Butterfile-setup-x64.exe`,
    requirement: 'For 64-bit Windows. Installs without administrator rights.',
    steps: [
      'Open the installer. Windows shows a blue warning, because the app isn’t signed yet.',
      'Click “More info”.',
      'Click “Run anyway”.',
    ],
  },
  {
    id: 'mac',
    name: 'macOS',
    download: `${latestRelease}/Butterfile-macos.dmg`,
    requirement: 'For macOS 14 or later, on Apple silicon or Intel.',
    steps: [
      'Open the app once. macOS blocks it, because it isn’t signed yet.',
      'Go to System Settings, then Privacy & Security.',
      'Click “Open Anyway”.',
    ],
  },
];

export const offeredSystems = systems.filter((system) => system.download !== null);
