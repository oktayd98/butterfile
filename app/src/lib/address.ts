export interface Address { host: string; port?: number; user?: string; key?: string }

/**
 * Takes apart what people copy from a hosting panel or a terminal: "ssh -p 2222 me@example.com",
 * "sftp://me@example.com:2222/www" or "me@example.com". A plain address comes back unchanged.
 */
export function parseAddress(text: string): Address {
  let user: string | undefined, port: string | undefined, key: string | undefined;
  let host = text.trim();
  const command = /^(?:ssh|sftp)\s+(.*)$/i.exec(host);
  if (command) {
    const words = command[1].split(/\s+/);
    host = "";
    for (let i = 0; i < words.length; i++) {
      const option = /^-([pPil])(.*)$/.exec(words[i]);
      if (option) {
        const value = (option[2] || words[++i]) ?? "";
        if (option[1] === "i") key = value;
        else if (option[1] === "l") user = value;
        else port = value;
      } else if (!words[i].startsWith("-") && !host) host = words[i];
    }
  }
  const url = /^(?:ssh|sftp):\/\/([^/?#]*)/i.exec(host);
  if (url) host = url[1];
  const at = host.lastIndexOf("@");
  if (at > 0) {
    user = host.slice(0, at);
    host = host.slice(at + 1);
  }
  // An IPv6 address has colons of its own; with a port it is written in brackets.
  const bracket = /^\[([^\]]+)\](?::(\d+))?$/.exec(host);
  const plain = /^([^:]+):(\d+)$/.exec(host);
  const parts = bracket ?? plain;
  if (parts) [, host, port = port] = parts;
  return { host, port: port && /^\d+$/.test(port) ? Number(port) : undefined, user, key };
}
