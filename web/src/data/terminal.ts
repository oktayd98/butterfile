export interface TerminalLine {
  text: string;
  /** Typed by the user after a prompt, instead of printed by the server. */
  typed?: boolean;
}

export const prompt = 'deploy@web-01:/var/www/site$ ';

export const session: TerminalLine[] = [
  { text: 'sudo nginx -t', typed: true },
  { text: 'nginx: the configuration file /etc/nginx/nginx.conf syntax is ok' },
  { text: 'nginx: configuration file /etc/nginx/nginx.conf test is successful' },
  { text: 'sudo systemctl reload nginx', typed: true },
  { text: 'ls releases', typed: true },
  { text: '2026-12-11  2026-12-21' },
  { text: '', typed: true },
];
