const latestRelease = 'https://github.com/oktayd98/butterfile/releases/latest/download';

export interface System {
  id: 'windows' | 'mac';
  name: string;
  /** Address of the installer. A system without one isn't offered on the site. */
  download: string | null;
  /** Shown under the button, such as how to get past the warning for an unsigned app. */
  notes: string[];
}

const systems: System[] = [
  {
    id: 'windows',
    name: 'Windows',
    download: `${latestRelease}/Butterfile-setup-x64.exe`,
    notes: [
      'The installer isn’t signed yet, so Windows may show a warning. Click “More info”, then “Run anyway”.',
    ],
  },
  {
    id: 'mac',
    name: 'macOS',
    download: `${latestRelease}/Butterfile-macos.dmg`,
    notes: [
      'For macOS 14 or later, on Apple silicon or Intel.',
      'The app isn’t signed yet, so macOS blocks it the first time you open it. Then go to System Settings, Privacy & Security, and click “Open Anyway”.',
    ],
  },
];

export const offeredSystems = systems.filter((system) => system.download !== null);
