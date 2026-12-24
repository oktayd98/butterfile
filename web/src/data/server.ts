export interface ServerFile {
  name: string;
  folder?: boolean;
  modified: string;
  size?: string;
  owner: string;
  permissions: string;
}

export interface ServerGroup {
  name: string;
  server: string;
  /** Saturated color, used behind white text. */
  fill: string;
  /** Light color, used for text and markers on dark. */
  line: string;
  /** Address bar background. */
  tint: string;
  path: [parent: string, current: string];
  prompt: string;
  folders: ServerFile[];
}

const folder = (name: string, modified: string, owner: string): ServerFile => ({
  name,
  folder: true,
  modified,
  owner,
  permissions: 'rwxr-xr-x',
});

export const siteFiles: ServerFile[] = [
  folder('assets', '2026-12-18 09:42', 'deploy:www-data'),
  { ...folder('config', '2026-12-02 14:10', 'deploy:deploy'), permissions: 'rwxr-x---' },
  folder('releases', '2026-12-21 16:04', 'deploy:deploy'),
  {
    name: 'deploy.sh',
    modified: '2026-12-11 17:22',
    size: '3.4 KB',
    owner: 'deploy:deploy',
    permissions: 'rwxr-x---',
  },
  {
    name: 'hero.webp',
    modified: '2026-12-23 09:55',
    size: '412 KB',
    owner: 'deploy:deploy',
    permissions: 'rw-r--r--',
  },
  {
    name: 'index.html',
    modified: '2026-12-21 16:05',
    size: '14.5 KB',
    owner: 'deploy:www-data',
    permissions: 'rw-r--r--',
  },
  {
    name: 'nginx.conf',
    modified: '2026-12-20 13:37',
    size: '4 KB',
    owner: 'root:root',
    permissions: 'rw-r--r--',
  },
  {
    name: 'package.json',
    modified: '2026-12-21 15:58',
    size: '1.8 KB',
    owner: 'deploy:deploy',
    permissions: 'rw-r--r--',
  },
  {
    name: 'README.md',
    modified: '2026-09-14 10:02',
    size: '6.2 KB',
    owner: 'deploy:deploy',
    permissions: 'rw-r--r--',
  },
  {
    name: 'docker-compose.yml',
    modified: '2026-12-11 17:20',
    size: '2.1 KB',
    owner: 'deploy:deploy',
    permissions: 'rw-r--r--',
  },
  {
    name: 'site-backup.tar.gz',
    modified: '2026-12-23 03:00',
    size: '248.6 MB',
    owner: 'root:root',
    permissions: 'rw-r-----',
  },
];

export const groups: ServerGroup[] = [
  {
    name: 'Production',
    server: 'web-01',
    fill: '#98372a',
    line: '#ff8f7c',
    tint: '#44292a',
    path: ['var › www', 'site'],
    prompt: 'deploy@web-01:/var/www/site$',
    folders: [
      folder('assets', '2026-12-18 09:42', 'deploy:www-data'),
      folder('config', '2026-12-02 14:10', 'deploy:deploy'),
      folder('public', '2026-12-21 16:05', 'deploy:www-data'),
      folder('releases', '2026-12-21 16:04', 'deploy:deploy'),
    ],
  },
  {
    name: 'Test',
    server: 'staging',
    fill: '#235a99',
    line: '#7cbcff',
    tint: '#26384c',
    path: ['var › www', 'site'],
    prompt: 'deploy@staging:/var/www/site$',
    folders: [
      folder('assets', '2026-12-22 17:31', 'deploy:www-data'),
      folder('config', '2026-12-22 17:30', 'deploy:deploy'),
      folder('public', '2026-12-22 17:31', 'deploy:www-data'),
      folder('releases', '2026-12-22 17:28', 'deploy:deploy'),
    ],
  },
  {
    name: 'Personal',
    server: 'backup-nas',
    fill: '#53641f',
    line: '#b9cf6c',
    tint: '#343a26',
    path: ['srv', 'archive'],
    prompt: 'home@backup-nas:/srv/archive$',
    folders: [
      folder('documents', '2026-12-20 21:14', 'home:users'),
      folder('photos', '2026-12-19 23:02', 'home:users'),
      folder('music', '2026-10-04 11:40', 'home:users'),
      folder('backups', '2026-12-23 03:00', 'home:users'),
    ],
  },
];
