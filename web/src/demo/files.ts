export interface Folder {
  kind: 'folder';
  name: string;
  modified: string;
  mode: string;
  items: Item[];
}

export interface File {
  kind: 'file';
  name: string;
  modified: string;
  mode: string;
  /** In bytes. */
  size: number;
  /** Shown in the editor and by `cat`. */
  text?: string;
  /** Files of this type open in a picture window. */
  picture?: boolean;
}

export type Item = Folder | File;

const folder = (name: string, modified: string, items: Item[] = []): Folder => ({
  kind: 'folder',
  name,
  modified,
  mode: 'rwxr-xr-x',
  items,
});

const file = (
  name: string,
  modified: string,
  content: number | string,
  mode = 'rw-r--r--',
): File =>
  typeof content === 'string'
    ? { kind: 'file', name, modified, mode, size: content.length, text: content }
    : {
        kind: 'file',
        name,
        modified,
        mode,
        size: content,
        picture: /\.(jpg|webp|png)$/.test(name),
      };

export const nginxConf = `server {
    listen 443 ssl;
    server_name shop.example.com;
    root /var/www/shop/public;

    # Images rarely change
    location /assets/ {
        expires 30d;
    }

    location / {
        try_files $uri /index.html;
    }
}
`;

const indexHtml = `<!doctype html>
<html lang="en">
  <head>
    <title>Harbor Shop</title>
    <link rel="stylesheet" href="/assets/main.css">
  </head>
  <body>
    <h1>Open every day until 6 pm</h1>
  </body>
</html>
`;

const deployScript = `#!/bin/sh
set -e

cd /var/www/shop
git pull --ff-only
npm ci
npm run build
sudo systemctl reload nginx
`;

const accessLog = `203.0.113.7 GET / 200
203.0.113.7 GET /assets/main.css 200
198.51.100.24 GET /products/lamp 200
198.51.100.24 GET /old-page 404
192.0.2.61 GET /assets/harbor.jpg 200
`;

/** A new copy each time, because the demos change it. */
export const shopServer = (): Folder =>
  folder('/', '2026-10-02 09:14', [
    folder('etc', '2026-10-02 09:14', [file('hostname', '2026-10-02 09:14', 'web-01\n')]),
    folder('var', '2026-10-02 09:14', [
      folder('www', '2026-10-02 09:20', [
        folder('shop', '2026-12-22 16:40', [
          folder('assets', '2026-12-18 11:05', [
            file('harbor.jpg', '2026-11-28 14:31', 187_392),
            file('main.css', '2026-12-18 11:05', 14_208),
            file('main.js', '2026-12-18 11:05', 48_640),
          ]),
          folder('logs', '2026-12-25 08:02', [
            file('access.log', '2026-12-25 08:02', accessLog),
            file('error.log', '2026-12-21 23:17', 9_216),
          ]),
          folder('public', '2026-12-22 16:40', [file('robots.txt', '2026-10-02 09:21', 64)]),
          file('.env', '2026-10-02 09:32', 412, 'rw-------'),
          file('deploy.sh', '2026-11-30 10:12', deployScript, 'rwxr-xr-x'),
          file('harbor.jpg', '2026-11-28 14:31', 187_392),
          file('index.html', '2026-12-11 17:26', indexHtml),
          file('nginx.conf', '2026-12-02 13:48', nginxConf),
          file('package.json', '2026-12-18 11:03', 1_126),
          file('robots.txt', '2026-10-02 09:21', 64),
        ]),
      ]),
    ]),
  ]);

export const databaseServer = (): Folder =>
  folder('/', '2026-09-18 12:00', [
    folder('home', '2026-09-18 12:00', [
      folder('deploy', '2026-12-25 03:00', [
        folder('dumps', '2026-12-25 03:00', [
          file('shop-2026-12-24.sql.gz', '2026-12-24 03:00', 41_943_040),
          file('shop-2026-12-25.sql.gz', '2026-12-25 03:00', 42_152_755),
        ]),
        file('backup.sh', '2026-10-09 15:22', deployScript, 'rwxr-xr-x'),
      ]),
    ]),
  ]);

export const stagingServer = (): Folder =>
  folder('/', '2026-10-02 09:14', [
    folder('var', '2026-10-02 09:14', [
      folder('www', '2026-10-02 09:20', [
        folder('shop', '2026-12-24 18:05', [
          folder('assets', '2026-12-24 18:05', [file('main.css', '2026-12-24 18:05', 14_592)]),
          file('index.html', '2026-12-24 18:05', indexHtml),
          file('nginx.conf', '2026-12-20 10:37', nginxConf),
          file('package.json', '2026-12-24 18:01', 1_180),
        ]),
      ]),
    ]),
  ]);

export const mediaBucket = (): Folder =>
  folder('/', '', [
    folder('banners', '', [file('winter.webp', '2026-12-01 09:40', 214_016)]),
    folder('products', '', [
      file('lamp.webp', '2026-11-14 16:08', 96_256),
      file('table.webp', '2026-11-14 16:08', 121_856),
    ]),
    file('catalog-2026.pdf', '2026-01-08 10:15', 8_493_466),
    file('harbor.jpg', '2026-11-28 14:35', 187_392),
    file('opening-hours.txt', '2026-12-19 12:44', 'Monday to Saturday, 9 am to 6 pm\n'),
  ]);

export const computer = (): Folder =>
  folder('/', '', [
    folder('Shop', '2026-12-25 10:21', [
      folder('photos', '2026-12-20 15:02', [file('window.jpg', '2026-12-20 15:02', 240_640)]),
      file('catalog-2027.pdf', '2026-12-25 10:21', 9_227_468),
      file('index.html', '2026-12-25 10:18', indexHtml + '\n'),
      file('prices.csv', '2026-12-23 09:50', 'item,price\nlamp,48\ntable,210\n'),
      file('robots.txt', '2026-10-02 09:21', 64),
    ]),
  ]);

export const isFolder = (item: Item): item is Folder => item.kind === 'folder';

/** Folders first, then by name, as in the app. */
export const sorted = (items: Item[]): Item[] =>
  [...items].sort((a, b) =>
    a.kind === b.kind ? a.name.localeCompare(b.name, 'en') : a.kind === 'folder' ? -1 : 1,
  );

export function find(root: Folder, path: string[]): Folder | null {
  let at: Folder = root;
  for (const name of path) {
    const next = at.items.find((item) => item.name === name);
    if (!next || !isFolder(next)) return null;
    at = next;
  }
  return at;
}

export function size(bytes: number): string {
  let left = bytes;
  for (const unit of ['B', 'KB', 'MB']) {
    if (left < 1024) return `${Number(left.toFixed(1))} ${unit}`;
    left /= 1024;
  }
  return `${Number(left.toFixed(1))} GB`;
}

export const today = '2026-12-25 15:30';
